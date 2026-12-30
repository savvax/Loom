from pathlib import Path
import re
import shutil
import subprocess


def instrument(renderer, out, write, replace):
    fork = renderer.parents[1]
    local = out / "graphics"
    src = renderer / "src"
    dest = local / "crates" / renderer.name / "src"
    if not (local / "source").exists() or (local / "source").read_text() != str(fork):
        if local.exists():
            shutil.rmtree(local)
        local.mkdir()
    patched = ["gpui_renderer_wgpu.rs", "wgpu_context.rs", "wgpu_renderer.rs", "wgpu_renderer/custom.rs",
               "wgpu_renderer/effect.rs", "wgpu_renderer/group_targets.rs", "wgpu_atlas.rs", "wgpu_renderer/lab.rs"]
    excludes = [f"--exclude=/crates/{renderer.name}/src/{name}" for name in patched]
    subprocess.run(["rsync", "-a", "--delete", "--exclude=.git", "--exclude=target", "--exclude=/source",
                    *excludes, f"{fork}/", f"{local}/"], check=True)
    write(local / "source", str(fork))

    def edit(file, changes, tail=""):
        s = (src / file).read_text()
        for before, after in changes:
            s = replace(s, before, after)
        s = re.sub(r"(?m)^( +)pass\.draw\(", r"\1crate::lab::add(0, 1); pass.draw(", s)
        write(dest / file, s + tail)

    write(dest / "wgpu_renderer/lab.rs", Path(__file__).with_name("gpu.rs").read_text())
    edit("gpui_renderer_wgpu.rs", [], "\npub use wgpu_renderer::lab;\n")
    edit("wgpu_context.rs", [
        ("let mut required_features = wgpu::Features::empty();",
         "let mut required_features = adapter.features() & wgpu::Features::TIMESTAMP_QUERY;")
    ])
    cfg = '#[cfg(all(not(target_family = "wasm"), feature = "bench-support"))]\n'
    stage = "let _upload = crate::lab::measure(crate::lab::Part::Staging); "
    poll = "let _poll = crate::lab::measure(crate::lab::Part::Poll); "
    edit("wgpu_renderer/group_targets.rs", [
        ("            let _ = device.poll(wgpu::PollType::Poll);", "            " + poll + "let _ = device.poll(wgpu::PollType::Poll);"),
    ])
    edit("wgpu_renderer.rs", [
        ("let _ = device.poll(wgpu::PollType::Poll);", poll + "let _ = device.poll(wgpu::PollType::Poll); drop(_poll);"),
        ("self.atlas.before_frame();", stage + "self.atlas.before_frame(); drop(_upload);"),
        ("let (instance_bindings, mut pending_staging)", stage + "let (instance_bindings, mut pending_staging)"),
        ("self.ensure_depth_texture(frame_texture.size(), depth_format);", "drop(_upload); self.ensure_depth_texture(frame_texture.size(), depth_format);"),
        ("            self.encode_scene(\n", "            let _passes = lab::measure(lab::Part::Encode); self.encode_scene(\n"),
        ("if let Some(target) = copy_to {", "if let Some(target) = copy_to { " + stage),
        (".submit(std::iter::once(encoder.finish())))", ".submit(std::iter::once({ let _finish = lab::measure(lab::Part::Finish); encoder.finish() })))"),
        (cfg + "struct QueryPool", "struct QueryPool"),
        (cfg + "impl QueryPool", "impl QueryPool"),
        ("let gamma_params = GammaParams {", "lab::frame(&self.resources.device, &self.resources.queue); let gamma_params = GammaParams {"),
        ("let mut pass = encoder.begin_render_pass(", "let stamp = lab::pass(); let mut pass = encoder.begin_render_pass("),
        (".and_then(|queries| queries.timestamp_writes()),", ".and_then(|queries| queries.timestamp_writes()).or_else(|| stamp.as_ref().map(lab::render)),"),
        ("if self.gamma_dirty {", "if self.gamma_dirty { " + stage + "lab::add(2, std::mem::size_of_val(&gamma_params));"),
        ("let globals_dirty = self.last_globals != Some(globals_bytes);", "let globals_dirty = self.last_globals != Some(globals_bytes); if globals_dirty { lab::add(2, globals_bytes.len()); }"),
        ("if !data.is_empty() {\n            match &resources.instance_data", "if !data.is_empty() { lab::add(2, data.len());\n            match &resources.instance_data"),
    ], "\npub mod lab;\n")
    edit("wgpu_renderer/custom.rs", [])
    edit("wgpu_renderer/effect.rs", [
        ("fn flush_uploads_to_queue(&mut self, queue: &wgpu::Queue) {", "fn flush_uploads_to_queue(&mut self, queue: &wgpu::Queue) { " + stage),
        ("let mapped_len = total_bytes.next_multiple_of(wgpu::MAP_ALIGNMENT);", stage + "let mapped_len = total_bytes.next_multiple_of(wgpu::MAP_ALIGNMENT);"),
        ("encoder.copy_texture_to_texture(", stage + "encoder.copy_texture_to_texture("),
        ("encoder.begin_compute_pass(&Default::default())", "encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { timestamp_writes: super::lab::pass().as_ref().map(super::lab::compute), ..Default::default() })"),
        ("timestamp_writes: None,", "timestamp_writes: super::lab::pass().as_ref().map(super::lab::compute),"),
        ("encoder.begin_render_pass(&wgpu::RenderPassDescriptor {", "encoder.begin_render_pass(&wgpu::RenderPassDescriptor { timestamp_writes: super::lab::pass().as_ref().map(super::lab::render),"),
        ("queue.write_buffer(\n                &upload.buffer,", "super::lab::add(2, upload.data.len() - upload.flushed); queue.write_buffer(\n                &upload.buffer,"),
        ("let mut src_offset = 0u64;", "super::lab::add(2, total_bytes as usize); let mut src_offset = 0u64;"),
        ("queue.write_texture(\n                    texture.as_image_copy(),", stage + "super::lab::add(2, pixels.len()); queue.write_texture(\n                    texture.as_image_copy(),"),
    ], """
impl Effects {
    pub(super) fn lab_images(&self) -> (u64, u64) {
        let mut total = 0;
        let mut expired = 0;
        for image in self.images.values() {
            let bytes = super::lab::texture_bytes(&image.texture);
            total += bytes;
            if image.owner.strong_count() == 0 {
                expired += bytes;
            }
        }
        (total, expired)
    }
}
""")
    edit("wgpu_atlas.rs", [
        ("    #[cfg(test)]\n    pub(crate) fn staging_buffer_bytes", "    pub(crate) fn staging_buffer_bytes"),
        ("    pub fn memory_stats(&self)", "    pub(crate) fn spare_bytes(&self) -> usize { self.state.borrow().backend.spare_textures.total_bytes() }\n    pub fn memory_stats(&self)"),
        ("tests::record_test_write_texture();", "tests::record_test_write_texture(); " + stage + "crate::lab::add(2, data.len());")
    ])
    return local / "crates"
