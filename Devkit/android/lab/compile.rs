fn main() -> io::Result<()> {
    shared()?;
    let lab = std::path::PathBuf::from(env::var_os("LAB_SRC").unwrap());
    let out = std::path::PathBuf::from(env::var_os("OUT_DIR").unwrap());
    install(&lab, &out, &out.join("shared/desktop"))
}

fn install(lab: &Path, out: &Path, desktop: &Path) -> io::Result<()> {
    let render = lab.join("../../../rust/render").canonicalize()?;
    let renderer = render.join("gpui.rs");
    println!("cargo:rerun-if-changed={}", renderer.display());
    let mut shared = fs::read_to_string(renderer)?.replace("#[path = \"", &format!("#[path = \"{}/", render.display()));
    shared.push_str(&format!("\n#[path = {:?}]\npub(crate) mod lab;\n", lab.join("lab.rs")));
    fs::write(out.join("lab_render.rs"), shared)?;
    let stage = desktop.join("stage.rs");
    let modified = fs::read_to_string(&stage)?
        .lines()
        .map(|line| {
            if line.ends_with("rust/render/gpui.rs\"]") {
                format!("#[path = {:?}]", out.join("lab_render.rs"))
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(stage, modified)?;
    let window = desktop.join("window.rs");
    let source = fs::read_to_string(&window)?;
    let advance = "fn advance(window: &mut Window, cx: &mut App) {";
    assert_eq!(source.matches(advance).count(), 1);
    fs::write(&window, source.replace(advance, &format!("{advance}\n    if contact::flight::lab_swipe(window, cx) {{ return; }}")))?;
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        let window = desktop.join("window.rs");
        let source = fs::read_to_string(&window)?;
        let entry = "    stage_attempt(bounds, window, cx, prepared, false)";
        assert_eq!(source.matches(entry).count(), 1);
        let timed = format!(
            "    use super::stage::runtime_render::lab::android;\n    let _timing = android::measure(android::PREPARE);\n{entry}"
        );
        let mut source = source.replace(entry, &timed);
        if env::var_os("CARGO_FEATURE_PORTABLE").is_some() {
            let run = "    HOOKS.set(Some(Hooks { frame, input: Some(Input { mouse, scroll, key }) }));";
            let place = "    show_rust_page(handle, |page| page.place(handle, surface,";
            assert!(source.contains(run) && source.contains(place));
            source = source.replacen(run, &format!("    if super::runtime_render::lab::android::portable::register(frame, STEP.get()) {{ return true; }}\n{run}"),1)
              .replace(place, &format!("    use super::runtime_render::lab::android;\n    let _record = android::measure(android::RECORD);\n    let x = x + android::portable::offset();\n{place}"));
        }
        fs::write(window, source)?;
    }
    let flight = desktop.join("window/contact/flight.rs");
    let source = fs::read_to_string(&flight)?;
    fs::write(flight, format!("{source}\ninclude!({:?});\n", lab.join("flight.rs")))?;
    let desktop = desktop.join("mod.rs");
    let mut modules = fs::read_to_string(&desktop)?;
    modules.push_str("\n#[cfg(target_os = \"android\")]\npub use stage::runtime_render::lab::run_lab;\n");
    fs::write(desktop, modules)?;
    let standard = loom_compiler::libraries::Libraries::standard();
    let options = loom_compiler::Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &standard,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    println!("cargo:rerun-if-changed={}", lab.join("pages").display());
    for file in fs::read_dir(lab.join("pages"))? {
        let path = file?.path();
        if path.extension().is_none_or(|ext| ext != "loom") {
            continue;
        }
        let source = fs::read_to_string(&path)?;
        let page =
            loom_compiler::compile(&source, &options).unwrap_or_else(|err| panic!("{}: {err:?}", path.display()));
        fs::write(
            out.join(path.file_name().unwrap()).with_extension("loomb"),
            page.document.encoded().unwrap(),
        )?;
    }
    Ok(())
}
