use super::super::{Stage, rect, stage};
use super::{Capture, Group, Layers, boundless, finite};
use gpui::{Bounds, Pixels};
use safer_ffi::prelude::*;
use std::collections::HashMap;

const MAX_SIDE: f32 = 16_384.;
const MAX_PAGE_BYTES: usize = 32 << 20;
const SPARE_LETTERS: usize = 1 << 16;
const FAILED: u32 = 0;
const UNCHANGED: u32 = 1;
const DRAWN: u32 = 2;

struct Panel {
    crop: Option<tiny_skia::IntRect>,
    key: Vec<u32>,
    size: [u32; 2],
    pixels: Vec<u8>,
}

#[derive(Default)]
pub(super) struct Panels(HashMap<u32, Panel>);

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoomPanel {
    pub state: u32,
    pub width: u32,
    pub height: u32,
}

#[ffi_export]
pub fn loom_panel_begin(width: f32, height: f32) {
    stage(|s| {
        if s.scale == 0. {
            s.scale = 1.;
        }
        let outer = std::mem::replace(&mut s.clips, vec![rect(0., 0., width, height)]);
        s.layers.open.push(Capture { start: s.frame.items.len(), outer: Some(outer) });
        s.layers.panel_crops.push(None);
    });
}

#[ffi_export]
pub fn loom_panel_crop(left: i32, top: i32, width: u32, height: u32) {
    stage(|s| {
        if let Some(crop) = s.layers.panel_crops.last_mut() {
            *crop = tiny_skia::IntRect::from_xywh(left, top, width, height);
        }
    });
}

fn draw(s: &mut Stage, start: usize, id: u32, region: Bounds<Pixels>, resolution: f32, crop: Option<tiny_skia::IntRect>) -> Option<LoomPanel> {
    let longest = f32::from(region.size.width.max(region.size.height)) * resolution;
    if region.is_empty() || !(longest > 0. && longest <= MAX_SIDE) {
        return None;
    }
    let mut group = Group::collect(&boundless(), &s.frame.items[start..], start, &s.frame.stops, &s.layers.drawn, true, SPARE_LETTERS)?;
    group.bounds = region;
    let mut key = Vec::new();
    group.write_key(&mut key, resolution, 0., &s.layers.drawn);
    if let Some(known) = s.layers.panels.0.get(&id).filter(|known| known.crop == crop && known.key == key) {
        return Some(LoomPanel { state: UNCHANGED, width: known.size[0], height: known.size[1] });
    }
    let map = if let Some(rect) = crop && let Some((_, page)) = s.layers.region_page.as_ref().filter(|(drawing, _)| *drawing == key) {
        page.clone_rect(rect)?
    } else {
        s.layers.region_page = None;
        let page = group.draw(resolution, &s.layers.drawn, &mut s.layers.sources, &mut s.layers.glyphs, true)?;
        if let Some(rect) = crop {
            let part = page.clone_rect(rect)?;
            if page.data().len() <= MAX_PAGE_BYTES {
                s.layers.region_page = Some((key.clone(), page));
            }
            part
        } else {
            page
        }
    };
    let size = [map.width(), map.height()];
    s.layers.panels.0.insert(id, Panel { crop, key, size, pixels: map.take() });
    Some(LoomPanel { state: DRAWN, width: size[0], height: size[1] })
}

#[ffi_export]
pub fn loom_panel_end(id: u32, resolution: f32) -> LoomPanel {
    stage(|s| {
        let failed = LoomPanel { state: FAILED, width: 0, height: 0 };
        if !matches!(s.layers.open.last(), Some(Capture { outer: Some(_), .. })) {
            return failed;
        }
        let Some(Capture { start, outer: Some(outer) }) = s.layers.open.pop() else { return failed };
        let crop = s.layers.panel_crops.pop().flatten();
        let region = std::mem::replace(&mut s.clips, outer).first().copied().unwrap_or_default();
        let drawn = draw(s, start, id, region, finite(resolution), crop).unwrap_or_else(|| {
            s.layers.panels.0.remove(&id);
            failed
        });
        s.frame.items.truncate(start);
        s.layers.forget(start);
        drawn
    })
}

pub(in crate::desktop::stage) fn finish_texture(resolution: f32) -> Option<(usize, usize, Vec<u8>)> {
    let result = loom_panel_end(0, resolution);
    let panel = stage(|s| s.layers.panels.0.remove(&0))?;
    (result.state == DRAWN).then(|| {
        #[cfg(feature = "capture")]
        PANEL_DRAWS.set(PANEL_DRAWS.get().wrapping_add(1));
        (panel.size[0] as usize, panel.size[1] as usize, panel.pixels)
    })
}

#[cfg(feature = "capture")]
thread_local! {
    static PANEL_DRAWS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[ffi_export]
pub fn loom_panel_draws() -> u64 {
    #[cfg(feature = "capture")]
    { PANEL_DRAWS.get() }
    #[cfg(not(feature = "capture"))]
    { 0 }
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomPanelSpark {
    pub cell: usize,
    pub x: f64,
    pub y: f64,
    pub scale: f64,
    pub turn: f64,
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    pub alpha: f64,
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomPanelCell {
    pub end: usize,
    pub side: f64,
}

#[derive_ReprC]
#[repr(C)]
#[derive(Default)]
pub struct LoomPanelEmission {
    pub cells: usize,
    pub sparks: usize,
    pub bytes: usize,
    pub tints: u32,
    pub sprite: bool,
    pub additive: bool,
}

#[ffi_export]
pub fn loom_panel_emission(
    handle: u64,
    instance: usize,
    mut cells: c_slice::Mut<'_, LoomPanelCell>,
    mut sparks: c_slice::Mut<'_, LoomPanelSpark>,
    mut names: c_slice::Mut<'_, u8>,
) -> LoomPanelEmission {
    loom_bridge::with_painted_page(handle, |page| {
        let element = page.layout.element(instance)?;
        let scene = page.display.drawing()?;
        let (_, _, points) = scene.particles(page.layout, element)?;
        let (additive, textures) = scene.particle_textures(page.layout, element)?;
        let frame = LoomPanelEmission {
            cells: textures.len(),
            sparks: points.len(),
            bytes: textures.iter().map(|(name, _)| name.len()).sum(),
            tints: page.layout.particle_tints(element)?,
            sprite: page.layout.sprite_particles(element),
            additive,
        };
        if frame.cells <= cells.len() && frame.sparks <= sparks.len() && frame.bytes <= names.len() {
            let mut start = 0;
            for (out, (name, side)) in cells.iter_mut().zip(textures) {
                let end = start + name.len();
                names[start..end].copy_from_slice(name.as_bytes());
                *out = LoomPanelCell { end, side };
                start = end;
            }
            for (out, [cell, x, y, scale, turn, red, green, blue, alpha]) in sparks.iter_mut().zip(points) {
                *out = LoomPanelSpark { cell: cell as usize, x, y, scale, turn, red, green, blue, alpha };
            }
        }
        Some(frame)
    }).flatten().unwrap_or_default()
}

#[derive(Default)]
pub(in crate::desktop::stage) struct KeptPanel(Layers);

pub(in crate::desktop::stage) enum PanelPicture {
    Unchanged,
    Drawn(usize, usize, Vec<u8>),
}

impl KeptPanel {
    pub(in crate::desktop::stage) fn begin(&mut self, width: f32, height: f32) {
        stage(|s| {
            std::mem::swap(&mut s.layers, &mut self.0);
            s.layers.begin();
        });
        loom_panel_begin(width, height);
    }

    pub(in crate::desktop::stage) fn finish(&mut self, resolution: f32) -> Option<PanelPicture> {
        let result = loom_panel_end(0, resolution);
        stage(|s| {
            s.layers.sweep(drop);
            std::mem::swap(&mut s.layers, &mut self.0);
        });
        let panel = self.0.panels.0.get_mut(&0)?;
        let pixels = std::mem::take(&mut panel.pixels);
        Some(if result.state == DRAWN {
            PanelPicture::Drawn(panel.size[0] as usize, panel.size[1] as usize, pixels)
        } else {
            PanelPicture::Unchanged
        })
    }
}

#[ffi_export]
pub fn loom_panel_read(id: u32, mut rgba: c_slice::Mut<'_, u8>) -> bool {
    stage(|s| {
        let Some(panel) = s.layers.panels.0.get_mut(&id) else { return false };
        let pixels = std::mem::take(&mut panel.pixels);
        let fits = !pixels.is_empty() && pixels.len() == rgba.len();
        if fits {
            rgba.copy_from_slice(&pixels);
        }
        fits
    })
}

#[ffi_export]
pub fn loom_panel_close(id: u32) {
    stage(|s| s.layers.panels.0.remove(&id));
}

#[cfg(test)]
mod tests {
    use super::super::super::{STAGE, begin, end, expect_single_frame, layer::{loom_fade_begin, loom_fade_end}, loom_blend, loom_clip_pop, loom_clip_push, loom_group_begin, loom_group_end, loom_path_begin, loom_path_close, loom_path_fill, loom_path_line, loom_path_move, loom_quad, reset, soft::{loom_blur_begin, loom_blur_end, loom_turn_begin, loom_turn_end}};
    use super::*;
    use crate::desktop::{glass::set_window_effects, media::tests::exclusive};

    fn square(x: f32, y: f32, color: u32) {
        loom_quad(x, y, 10., 10., 0., 0., 0., 0., color, 0., 0);
    }

    fn panel(id: u32, resolution: f32, draw: impl FnOnce()) -> LoomPanel {
        loom_panel_begin(20., 10.);
        draw();
        loom_panel_end(id, resolution)
    }

    fn pixels(id: u32, panel: LoomPanel) -> Option<Vec<[u8; 4]>> {
        let mut bytes = vec![0; (panel.width * panel.height * 4) as usize];
        loom_panel_read(id, bytes.as_mut_slice().into()).then(|| bytes.as_chunks::<4>().0.to_vec())
    }

    #[test]
    fn a_panel_is_drawn_only_when_its_content_changes_and_leaves_the_frame_as_it_was() {
        let _guard = exclusive();
        reset();
        begin(rect(0., 0., 400., 400.), 1.);
        square(300., 300., 0xff0000ff);
        let first = panel(1, 2., || square(0., 0., 0x0000ffff));
        assert_eq!(first, LoomPanel { state: DRAWN, width: 40, height: 20 });
        let drawn = pixels(1, first).unwrap();
        assert_eq!([drawn[0], drawn[19], drawn[20], drawn[799]], [[0, 0, 255, 255], [0, 0, 255, 255], [0; 4], [0; 4]]);
        assert_eq!(pixels(1, first), None);
        assert_eq!(panel(1, 2., || square(0., 0., 0x0000ffff)).state, UNCHANGED);
        assert_eq!(panel(2, 2., || square(0., 0., 0x0000ffff)).state, DRAWN);
        assert_eq!(panel(1, 2., || square(1., 0., 0x0000ffff)).state, DRAWN);
        assert_eq!(panel(1, 1., || square(1., 0., 0x0000ffff)), LoomPanel { state: DRAWN, width: 20, height: 10 });
        STAGE.with_borrow(|s| assert_eq!((s.frame.items.len(), s.clips.len(), s.layers.open.len(), s.layers.drawn.len()), (1, 1, 0, 0)));
        loom_panel_close(1);
        assert_eq!(panel(1, 1., || square(1., 0., 0x0000ffff)).state, DRAWN);
        reset();
    }

    #[test]
    fn a_kept_panel_with_a_soft_part_is_drawn_once_until_it_changes() {
        let _guard = exclusive();
        reset();
        begin(rect(0., 0., 400., 400.), 1.);
        let mut kept = KeptPanel::default();
        let mut drawn = |x: f32| {
            kept.begin(20., 10.);
            loom_blur_begin();
            square(x, 0., 0x0000ffff);
            assert!(loom_blur_end(2.));
            match kept.finish(2.).unwrap() {
                PanelPicture::Drawn(width, height, pixels) => Some((width, height, pixels)),
                PanelPicture::Unchanged => None,
            }
        };
        let first = drawn(0.).unwrap();
        assert_eq!((first.0, first.1), (40, 20));
        assert!([drawn(0.), drawn(0.)].iter().all(Option::is_none));
        assert!(drawn(5.).is_some_and(|moved| moved != first));
        assert!(drawn(5.).is_none());
        assert!(drawn(0.) == Some(first));
        STAGE.with_borrow(|s| assert!(s.layers.held.is_empty() && s.layers.panels.0.is_empty()));
        reset();
    }

    #[test]
    fn a_crop_keeps_the_pixel_coverage_of_a_curve_crossing_its_edge() {
        let _guard = exclusive();
        reset();
        let draw = || loom_quad(25., 21., 90., 50., 16., 16., 16., 16., 0xff440080, 0., 0);
        for scale in [1., 1.25, 1.5, 2.] {
            loom_panel_begin(181., 113.);
            draw();
            let full = loom_panel_end(1, scale);
            let page = pixels(1, full).unwrap();
            for left in [0, 4] {
                loom_panel_begin(181., 113.);
                loom_panel_crop(left, 0, 86, 29);
                draw();
                let cut = loom_panel_end(1, scale);
                let part = pixels(1, cut).unwrap();
                assert_eq!([cut.width, cut.height], [86, 29]);
                for (whole, row) in page.chunks(full.width as usize).zip(part.chunks(86)) {
                    assert_eq!(row, &whole[left as usize..][..86]);
                }
            }
        }
        reset();
    }

    #[test]
    fn regions_between_frames_follow_a_row_that_hides() {
        let _guard = exclusive();
        reset();
        let capture = |id, left, visible| {
            let made = panel(id, 1., || {
                loom_panel_crop(left, 0, 5, 5);
                if visible {
                    square(0., 0., 0xff0000ff);
                }
            });
            pixels(id, made).unwrap()[0]
        };
        assert_eq!(capture(1, 0, true), [255, 0, 0, 255]);
        loom_panel_close(1);
        assert_eq!(capture(2, 5, true), [255, 0, 0, 255]);
        assert_eq!(capture(3, 5, false), [0; 4]);
        STAGE.with_borrow(|s| assert!(s.layers.region_page.is_some()));
        begin(rect(0., 0., 400., 400.), 1.);
        STAGE.with_borrow(|s| assert!(s.layers.region_page.is_none()));
        reset();
    }

    #[test]
    fn a_panel_between_frames_draws_its_own_path() {
        let _guard = exclusive();
        reset();
        set_window_effects(false);
        let draw = |x: f32| {
            square(x, 0., 0xffffffff);
            loom_path_begin();
            loom_path_move(x + 2., 2.);
            loom_path_line(x + 8., 2.);
            loom_path_line(x + 8., 8.);
            loom_path_line(x + 2., 8.);
            loom_path_close();
            loom_path_fill(0x000000ff, false);
        };
        begin(rect(0., 0., 400., 400.), 1.);
        expect_single_frame();
        draw(300.);
        let _scene = end();
        let drawn = pixels(1, panel(1, 1., || draw(0.))).unwrap();
        assert_eq!([drawn[0], drawn[105]], [[255; 4], [0, 0, 0, 255]]);
        reset();
    }

    #[test]
    fn a_panel_drawn_before_the_first_frame_keeps_its_mirrored_part() {
        let _guard = exclusive();
        reset();
        let drawn = panel(1, 1., || {
            assert!(loom_turn_begin());
            loom_clip_push(0., 0., 5., 10.);
            square(0., 0., 0xff0000ff);
            loom_clip_pop();
            assert!(loom_turn_end(-1., 0., 0., 1., 20., 0., 1.));
        });
        let drawn = pixels(1, drawn).unwrap();
        assert_eq!([drawn[2], drawn[12], drawn[17]], [[0; 4], [0; 4], [255, 0, 0, 255]]);
        reset();
    }

    #[test]
    fn a_panel_draws_more_letters_than_a_layer_holds() {
        use super::super::super::{loom_text_paint, text};
        let _guard = exclusive();
        reset();
        text::reset();
        text::tests::install_bundled();
        text::loom_text_begin();
        text::loom_text_span(c"a".into(), c"IBM Plex Sans".into(), 13., 400., 0, 0x000000ff, 0., 0.);
        text::loom_text_line(0, u32::MAX, false, 0, 0);
        let letter = text::loom_text_end();
        for (id, letters) in [(1, 4096), (2, 4097)] {
            let made = panel(id, 1., || (0..letters).for_each(|_| loom_text_paint(letter, 0, 2., 8., 1., 1., false, 0)));
            assert_eq!(made.state, DRAWN, "{letters} letters");
            assert!(pixels(id, made).unwrap().iter().any(|pixel| pixel[3] > 0));
        }
        reset();
    }

    #[test]
    fn an_empty_panel_is_clear_and_an_impossible_one_fails() {
        let _guard = exclusive();
        reset();
        let empty = panel(1, 1., || {});
        assert!(pixels(1, empty).unwrap().iter().all(|pixel| *pixel == [0; 4]));
        for resolution in [0., -1., f32::NAN, f32::INFINITY, 1e6] {
            assert_eq!(panel(1, resolution, || {}).state, FAILED);
        }
        assert_eq!(loom_panel_end(1, 1.).state, FAILED);
        reset();
    }

    #[test]
    fn a_shape_cut_out_of_a_path_leaves_the_rest_of_the_path_in_any_window() {
        let _guard = exclusive();
        for effects in [true, false] {
            for scale in [None, Some(1.), Some(1.5)] {
                reset();
                if let Some(scale) = scale {
                    begin(rect(0., 0., 400., 400.), scale);
                }
                set_window_effects(effects);
                let drawn = panel(1, 1., || {
                    square(0., 0., 0xff0000ff);
                    assert!(loom_group_begin(0., 0., 20., 10., true));
                    loom_path_begin();
                    loom_path_move(5., 0.);
                    loom_path_line(20., 0.);
                    loom_path_line(20., 10.);
                    loom_path_line(5., 10.);
                    loom_path_close();
                    loom_path_fill(0x000000ff, false);
                    assert!(loom_group_begin(15., 0., 5., 10., true));
                    square(15., 0., 0x000000ff);
                    assert!(loom_group_end(2, 1.));
                    assert!(loom_group_end(1, 1.));
                    assert!(loom_fade_begin());
                    square(18., 0., 0xff0000ff);
                    square(18., 0., 0x0000ffff);
                    assert!(loom_fade_end(0.5));
                });
                let drawn = pixels(1, drawn).unwrap();
                assert_eq!([drawn[2], drawn[12], drawn[16], drawn[19]], [[255, 0, 0, 255], [0, 0, 0, 255], [0; 4], [0, 0, 128, 128]], "{effects} {scale:?}");
            }
        }
        reset();
    }

    #[test]
    fn a_blend_mode_over_nothing_keeps_its_color_and_a_faded_view_fades() {
        let _guard = exclusive();
        reset();
        begin(rect(0., 0., 400., 400.), 1.);
        let drawn = panel(1, 1., || {
            loom_blend(1, false);
            square(0., 0., 0xff0000ff);
            loom_blend(0, false);
            assert!(loom_fade_begin());
            square(10., 0., 0xff0000ff);
            square(10., 0., 0x0000ffff);
            assert!(loom_fade_end(0.5));
        });
        let drawn = pixels(1, drawn).unwrap();
        assert_eq!([drawn[5], drawn[15]], [[255, 0, 0, 255], [0, 0, 128, 128]]);
        reset();
    }

    #[cfg(feature = "capture")]
    #[test]
    fn the_picture_of_one_element_of_a_page_comes_alone_on_clear_and_the_page_comes_whole() {
        const PAGE: &str = r##"ZStack(alignment: .topLeading) { ZStack(alignment: .topLeading) { ZStack(alignment: .topLeading) { Rect().fill("#0000ff").frame(width: 2, height: 2) }.frame(width: 4, height: 2).id("art")
            Rect().fill("#0000ff").frame(width: 1, height: 1).opacity(0.5).rotation(45).offset(x: 20, y: 20).id("faint") }.frame(width: 10, height: 6).background("#ff0000").offset(x: 3, y: 2)
            Media("body").frame(width: 4, height: 4).offset(x: 40, y: 40) }.frame(width: 80, height: 80)"##;
        const CHILD: &str = r##"ZStack(alignment: .topLeading) { Rect().fill("#00ff00").frame(width: 2, height: 2).id("leaf") }.frame(width: 4, height: 4)"##;
        const GREEN: [u8; 4] = [0, 255, 0, 255];
        const CLEAR: [u8; 4] = [0; 4];
        const BLUE: [u8; 4] = [0, 0, 255, 255];
        const RED: [u8; 4] = [255, 0, 0, 255];
        thread_local! {
            static SHOWN: Cell<[u64; 2]> = const { Cell::new([0; 2]) };
            static TAKEN: RefCell<Vec<Vec<[u8; 4]>>> = const { RefCell::new(Vec::new()) };
        }
        use crate::desktop::window::{loom_host_capture, loom_host_page_begin, loom_host_page_child, loom_host_page_element_picture, loom_host_page_place, tests::open_page};
        use crate::desktop::stage::soft::{loom_snapshot_begin, loom_snapshot_end};
        use std::cell::{Cell, RefCell};
        fn taken(size: [f32; 2], draw: impl FnOnce() -> bool) -> Vec<[u8; 4]> {
            loom_panel_begin(size[0], size[1]);
            assert!(draw());
            let panel = loom_panel_end(4184, 1.);
            let mut bytes = vec![0; (panel.width * panel.height * 4) as usize];
            assert!(loom_panel_read(4184, bytes.as_mut_slice().into()));
            loom_panel_close(4184);
            bytes.as_chunks::<4>().0.to_vec()
        }
        extern "C" fn placed(_: f32, _: f32, scale: f32, _: f64) {
            let [page, child] = SHOWN.get();
            let tick = [b"LPI0".as_slice(), &11_f64.to_le_bytes()].concat();
            assert_eq!(loom_bridge::loom_page_advance(page, tick.as_ptr(), tick.len()).state, 0);
            assert_eq!(loom_bridge::loom_page_advance(child, tick.as_ptr(), tick.len()).state, 0);
            loom_host_page_begin();
            assert!(loom_host_page_child(c"body".into(), child, 0, false));
            assert!(loom_host_page_place(page, 80., 80., scale, 0., 0., 1., 1., false, 0));
            let art = loom_bridge::with_page_snapshot(page, |s| s.layout.identity(s.layout.texture_source(u32::MAX, "art").unwrap()).0).unwrap();
            assert!(!loom_host_page_element_picture(page, art, 4., 2., scale, 0., 0.));
            let alone = taken([4., 2.], || loom_host_page_element_picture(page, art, 4., 2., scale, 0., 0.));
            let moved = taken([6., 4.], || loom_host_page_element_picture(page, art, 4., 2., scale, 1., 1.));
            let whole = taken([80., 80.], || loom_host_page_element_picture(page, 0, 80., 80., scale, 0., 0.));
            let faint = loom_bridge::with_page_snapshot(page, |s| s.layout.identity(s.layout.texture_source(u32::MAX, "faint").unwrap()).0).unwrap();
            assert_eq!(taken([1., 1.], || loom_host_page_element_picture(page, faint, 1., 1., scale, 0., 0.)), [[0, 0, 128, 128]]);
            let leaf = loom_bridge::with_page_snapshot(child, |s| s.layout.identity(s.layout.texture_source(u32::MAX, "leaf").unwrap()).0).unwrap();
            let inner = taken([3., 3.], || loom_host_page_element_picture(child, leaf, 2., 2., scale, 1., 1.));
            let image = crate::desktop::media::loom_image_create();
            loom_snapshot_begin();
            assert!(loom_host_page_element_picture(child, leaf, 2., 2., scale, 0., 0.));
            assert!(loom_snapshot_end(image, 0., 0., 2., 2.));
            let mut bgra = vec![0; 16];
            assert!(crate::desktop::media::loom_image_read(image, bgra.as_mut_slice().into()));
            let held = bgra.as_chunks::<4>().0.iter().map(|&[b, g, r, a]| [r, g, b, a]).collect();
            loom_snapshot_begin();
            assert!(loom_host_page_element_picture(page, art, 4., 2., scale, 0., 0.));
            assert!(!loom_host_page_element_picture(page, art ^ 1 << 40, 4., 2., scale, 0., 0.));
            assert!(!loom_host_page_element_picture(page, 0, 80., 80., scale, 0., 0.));
            assert!(loom_snapshot_end(image, 0., 0., 4., 2.));
            assert_eq!([crate::desktop::media::loom_image_width(image), crate::desktop::media::loom_image_height(image)], [4, 2]);
            let mut bgra = vec![0; 32];
            assert!(crate::desktop::media::loom_image_read(image, bgra.as_mut_slice().into()));
            crate::desktop::media::loom_image_close(image);
            let snapshot = bgra.as_chunks::<4>().0.iter().map(|&[b, g, r, a]| [r, g, b, a]).collect();
            TAKEN.set(vec![alone, moved, whole, snapshot, inner, held]);
        }
        extern "C" fn mouse(_: u32, _: f32, _: f32, _: u32, _: u32, _: u32) {}
        extern "C" fn scroll(_: f32, _: f32, _: f32, _: f32, _: bool) {}
        extern "C" fn key(_: u32, _: u32, _: u32) {}
        extern "C" fn stop(_: u32) -> bool { false }
        let _guard = exclusive();
        let options = loom_compiler::Options {
            trust: loom_compiler::Trust::App, prelude: None, libraries: &loom_compiler::libraries::Libraries::standard(),
            resolver: None, source_id: None, lints: false, pixels: false,
        };
        let document = loom_compiler::compile(PAGE, &options).unwrap().document.encoded().unwrap();
        let page = open_page(&document.iter().map(|byte| format!("{byte:02x}")).collect::<String>(), 1., false, false);
        let document = loom_compiler::compile(CHILD, &options).unwrap().document.encoded().unwrap();
        let child = open_page(&document.iter().map(|byte| format!("{byte:02x}")).collect::<String>(), 1., false, false);
        SHOWN.set([page, child]);
        let file = std::env::temp_dir().join(format!("loom-element-picture-{}.png", std::process::id()));
        let path = std::ffi::CString::new(file.to_str().unwrap()).unwrap();
        assert!(loom_host_capture(path.as_c_str().into(), 80., 80., 1., placed, mouse, scroll, key, stop));
        assert!(loom_bridge::loom_bridge_free(page));
        assert!(loom_bridge::loom_bridge_free(child));
        let window = image::open(&file).unwrap().to_rgba8();
        crate::desktop::glass::reset();
        std::fs::remove_file(file).unwrap();
        let [alone, moved, whole, snapshot, inner, held] = TAKEN.take().try_into().unwrap();
        assert_eq!(held, vec![GREEN; 4]);
        assert_eq!(inner, [CLEAR, CLEAR, CLEAR, CLEAR, GREEN, GREEN, CLEAR, GREEN, GREEN]);
        let art = vec![BLUE, BLUE, CLEAR, CLEAR, BLUE, BLUE, CLEAR, CLEAR];
        assert_eq!(alone, art);
        assert_eq!(snapshot, art);
        let mut shifted = vec![CLEAR; 24];
        for at in [7, 8, 13, 14] { shifted[at] = BLUE; }
        assert_eq!(moved, shifted);
        for (x, y, pixel) in window.enumerate_pixels() {
            let shown = match (x, y) {
                (3..5, 2..4) => BLUE,
                (3..13, 2..8) => RED,
                (40..42, 40..42) => GREEN,
                (22..26, 21..25) => continue,
                _ => CLEAR,
            };
            assert_eq!(whole[(y * 80 + x) as usize], shown, "{x} {y}");
            if shown != CLEAR { assert_eq!(pixel.0, shown, "{x} {y}"); }
        }
    }
}

use loom_render::{
    Frame, drawing::Fin, geometry::Affine, motion::effects::{FIN_COUNT, STEP_INTERVAL, STOPPED_ALPHA, fin_alpha},
};

#[ffi_export]
pub fn loom_panel_spin(
    x: f64, y: f64, width: f64, height: f64, time: f64, paused: bool,
    a: f64, b: f64, c: f64, d: f64, tx: f64, ty: f64, color: u32, opacity: f64,
) -> f64 {
    use super::super::{cycle, loom_path_begin, loom_path_line, loom_path_move, loom_path_stroke};
    const COUNT: usize = FIN_COUNT as usize;
    let turn = Affine { a, b, c, d, tx, ty };
    let magnitude = turn.magnitude();
    let phase = Fin::phase(time);
    let mut cycle_colors = [0; COUNT * 2];
    for index in 0..COUNT {
        let alpha = opacity * fin_alpha(index as i64, 0).max(STOPPED_ALPHA);
        cycle_colors[index] = (color & 0xffff_ff00) | u32::from((alpha * 255.).round() as u8);
    }
    cycle_colors.copy_within(0..COUNT, COUNT);
    let mut wait = 0.;
    Fin::segments(Frame { x, y, width, height }, |index, [x, y], [u, v], width| {
        let (x, y) = turn.apply(x, y);
        let (u, v) = turn.apply(u, v);
        loom_path_begin();
        loom_path_move(x as f32, y as f32);
        loom_path_line(u as f32, v as f32);
        let first = (COUNT - index) % COUNT;
        let colors = &cycle_colors[first..first + COUNT];
        if !paused && !cycle::loom_path_cycle(colors.into(), time, STEP_INTERVAL) {
            wait = Fin::wake(time);
        }
        loom_path_stroke(colors[phase], (width * magnitude) as f32, 1, 1);
    });
    wait
}

use loom_render::drawing::{Shell, Speck};

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomDustFade {
    target: f64,
    start: f64,
    from: f64,
    opacity: f64,
    fading: bool,
    ready: bool,
}

#[ffi_export]
pub fn loom_panel_fade(fade: LoomDustFade, revealed: bool, time: f64) -> LoomDustFade {
    let state = fade.ready.then_some(([fade.target, fade.start, fade.from], fade.fading));
    let (opacity, [target, start, from], fading) = Speck::media(revealed, false, None).opacity(state, time);
    LoomDustFade { target, start, from, opacity, fading, ready: true }
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomDustHole {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    tl: f64,
    tr: f64,
    br: f64,
    bl: f64,
}

impl LoomDustHole {
    fn shell(&self, x: f64, y: f64) -> Shell {
        Shell {
            frame: Frame { x: self.x - x, y: self.y - y, width: self.width, height: self.height },
            radii: [self.tl, self.tr, self.br, self.bl],
            smooth: false,
        }
    }
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomDustDot {
    x: f64,
    y: f64,
    side: f64,
    alpha: f64,
}

#[ffi_export]
pub fn loom_panel_dust(
    x: f64, y: f64, width: f64, height: f64, stationary: bool, time: f64, limit: isize,
    holes: c_slice::Ref<'_, LoomDustHole>, mut dots: c_slice::Mut<'_, LoomDustDot>,
) -> usize {
    let bounds = Frame { x, y, width, height };
    let clip = Frame { x: -f64::MAX / 2., y: -f64::MAX / 2., width: f64::MAX, height: f64::MAX };
    let dust = Speck::media(false, stationary, (limit >= 0).then_some(limit as f64));
    let holes = holes.iter().map(|hole| hole.shell(x, y)).collect::<Vec<_>>();
    let mut count = 0;
    dust.specks(bounds, time, &holes, clip, |Speck { x, y, side, alpha }| {
        if let Some(slot) = dots.get_mut(count) {
            *slot = LoomDustDot { x, y, side, alpha };
        }
        count += 1;
    });
    count
}
