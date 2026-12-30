#![forbid(unsafe_code)]

pub mod desktop_input;

use desktop_input::{Host, Screen, at, compiled, near};
use loom_glass::{
    Point as GlassPoint, Rect as GlassRect,
    lens::SegmentedLens,
    outline,
    segments::{SegmentSize, SegmentedLayout},
};
use loom_render::{
    Frame, TableRange,
    glass::{Appearance, Panel, baked_rim_stops, frost_tone},
    list::BoxShape,
    runtime::Theme,
};
use loom_runtime::{
    access::ToldRole,
    binary::DecodeProfile,
    controls::{batch::Input as Touch, widgets::SegmentSelection},
    display::{Effect, GlassStyle, GlassTints, Grid, Scene, Stage, Step},
    document::decode,
    layout::{box_model::Size, page::PageLayout, tree::Kind},
    model::{Frame as ModelFrame, Trust, Value},
    page::{AccessAction, Surface},
    session::{Input, Session},
};

fn surface(width: f64, height: f64) -> Surface {
    Surface {
        viewport: Size { width, height },
        accessibility: true,
        flat_glass: false,
        renders_frames: true,
        raises_thumbs: true,
        ..Surface::default()
    }
}

fn scene_of(source: &str, dark: bool, size: [f64; 2]) -> (Scene, PageLayout) {
    let bytes = compiled(source);
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let mut layout = PageLayout::default();
    layout.theme = Theme::standard(dark);
    let viewport = Size { width: size[0], height: size[1] };
    layout.show(&mut session, &mut Host, viewport).unwrap();
    let mut scene = Scene::default();
    layout.scene_at(Stage::at(0.), viewport, Grid::default(), &mut scene);
    (scene, layout)
}

fn baked_fill_bytes(fields: &str) -> [u8; 4] {
    let source = if fields.is_empty() {
        r#"Spacer().frame(width: 100, height: 60).glass(look: "baked", shadow: false, border: false)"#.to_string()
    } else {
        format!(r#"Spacer().frame(width: 100, height: 60).glass(look: "baked", shadow: false, border: false, {fields})"#)
    };
    let (scene, _) = scene_of(&source, false, [100., 60.]);
    let color = scene
        .commands
        .iter()
        .find_map(|c| match c.step {
            Step::Fill { color, .. } => Some(color),
            _ => None,
        })
        .unwrap();
    color.map(|c| (c * 255.).round() as u8)
}

fn baked_radius(fields: &str, corner: f64) -> f64 {
    let mut source = "Spacer().frame(width: 100, height: 60)".to_string();
    if corner > 0. {
        source.push_str(&format!(".cornerRadius({corner})"));
    }
    if fields.is_empty() {
        source.push_str(r#".glass(look: "baked")"#);
    } else {
        source.push_str(&format!(r#".glass(look: "baked", {fields})"#));
    }
    let (scene, _) = scene_of(&source, false, [100., 60.]);
    scene
        .commands
        .iter()
        .find_map(|c| match c.step {
            Step::Fill { shell, .. } => Some(shell.radii[0]),
            _ => None,
        })
        .unwrap()
}

fn glass_style_of(source: &str, dark: bool) -> Option<GlassStyle> {
    let (scene, _) = scene_of(source, dark, [100., 100.]);
    scene.glass.first().map(|&(_, style)| style)
}

fn down(screen: &mut Screen, x: f64, y: f64) {
    let point = at(x, y);
    screen.input(&[Touch::Hover { point, leave_local: None, content_changed: false }]);
    screen.input(&[
        Touch::DragBegin { point },
        Touch::PressHandlerBegin { point, replacing: true },
        Touch::ClickPress { point, clicks: 1 },
    ]);
}

fn move_to(screen: &mut Screen, x: f64, y: f64, held: bool) {
    let point = at(x, y);
    if held {
        screen.input(&[
            Touch::DragMove { point, threshold: 3., modifiers: 0 },
            Touch::MovePress { point, threshold: 3. },
            Touch::Hover { point, leave_local: None, content_changed: false },
        ]);
    } else {
        screen.input(&[Touch::Hover { point, leave_local: None, content_changed: false }]);
    }
}

fn up(screen: &mut Screen, x: f64, y: f64) {
    let point = at(x, y);
    screen.input(&[
        Touch::DragEnd { point, threshold: 3., modifiers: 0 },
        Touch::PressHandlerEnd { point: Some(point) },
        Touch::Release { point, window_local: None, cancelled: false },
    ]);
}

fn click(screen: &mut Screen, x: f64, y: f64) {
    down(screen, x, y);
    up(screen, x, y);
}

fn segments_element(screen: &Screen) -> Option<u32> {
    let snap = screen.page.snapshot().unwrap();
    let tree = &snap.layout.layout.tree;
    (0..tree.nodes.len() as u32).find(|&e| tree.is_live(e) && tree.n(e).kind == Kind::Segments)
}

fn segments_centers(screen: &mut Screen) -> Vec<f64> {
    let area = ModelFrame {
        width: screen.surface.viewport.width,
        height: screen.surface.viewport.height,
        ..ModelFrame::default()
    };
    screen
        .page
        .told(&Host, area, &mut Host)
        .unwrap()
        .unwrap()
        .into_iter()
        .filter(|node| node.role == ToldRole::RadioButton)
        .map(|node| node.frame.x + node.frame.width / 2.)
        .collect()
}

fn segments_selected(screen: &Screen) -> Option<usize> {
    let snap = screen.page.snapshot().unwrap();
    let e = segments_element(screen)?;
    let (titles, _) = snap.layout.segment_titles(e)?;
    SegmentSelection::nearest_index(titles.value, titles.labels.len())
}

fn open_segments() -> (Screen, Vec<f64>) {
    let source = r#"
state tab = 0
state gone = ""
VStack {
    if gone != "removed" {
        Segments(titles: gone == "empty" ? [] : ["One", "Two", "Three"], binding: $tab, glassSize: "xl").onTap { emit("tap", tab) }
            .hidden(gone == "hidden").disabled(gone == "disabled").busy(gone == "busy")
    }
    Rect().frame(width: 10, height: 10).onTap { tab = 2 }
}.frame(width: 400, height: 50)
"#;
    let mut screen = Screen::open(source, surface(400., 50.));
    screen.page.set_scene_only(true);
    screen.frame();
    let centers = segments_centers(&mut screen);
    assert_eq!(centers.len(), 3);
    (screen, centers)
}

fn taps(screen: &mut Screen) -> Vec<String> {
    screen
        .take()
        .into_iter()
        .filter_map(|e| e.strip_prefix("tap ").map(str::to_owned))
        .collect()
}

#[test]
fn baked_fill_follows_tint_and_appearance() {
    assert_eq!(baked_fill_bytes(""), [255, 255, 255, 247]);
    assert_eq!(baked_fill_bytes(r#"appearance: "dark""#), [0, 0, 0, 77]);
    assert_eq!(baked_fill_bytes(r#"appearance: "dark", tintAlpha: 0.2"#), [0, 0, 0, 61]);
    assert_eq!(baked_fill_bytes(r##"tint: "#ff0000", tintAlpha: 0.5"##), [255, 128, 128, 247]);
    assert_eq!(baked_fill_bytes(r##"tint: "#ff0000", tintAlpha: 0.5, customTint: true"##), [255, 0, 0, 247]);
    assert_eq!(baked_fill_bytes(r##"tint: "#ff0000", appearance: "dark""##), [255, 0, 0, 240]);
    assert_eq!(baked_fill_bytes(r#"appearance: "dark", tintAlpha: 0.0 / 0.0"#), [0, 0, 0, 77]);
    assert_eq!(baked_fill_bytes("tint: [0.0 / 0.0, 1, 0]"), [0, 255, 0, 247]);
}

#[test]
fn baked_radius_comes_from_glass_then_view_and_fits_view() {
    assert_eq!(baked_radius("", 0.), 16.);
    assert_eq!(baked_radius("", 9.), 9.);
    assert_eq!(baked_radius("radius: 12", 9.), 12.);
    assert_eq!(baked_radius("radius: 999", 0.), 30.);
    assert_eq!(baked_radius("radius: 0.0 / 0.0", 0.), 16.);
}

#[test]
fn baked_rim_fades_downwards_and_keeps_its_middle() {
    let tall = baked_rim_stops(
        BoxShape {
            frame: Frame { x: 0., y: 0., width: 100., height: 100. },
            radii: [20.; 4],
            smooth: false,
        },
        20.,
        false,
    )
    .unwrap();
    let ats: Vec<f32> = tall.iter().map(|s| s.0).collect();
    assert_eq!(ats, [0., 0.2, 0.8, 1.]);
    assert!(near(tall[0].1[3], 0.9, 1e-9));
    assert!(near(tall[3].1[3], 0.35, 1e-9));
    assert!(near(tall[1].1[3] - tall[2].1[3], 0.55 / 41., 1e-9));

    let capsule = baked_rim_stops(
        BoxShape {
            frame: Frame { x: 0., y: 0., width: 100., height: 60. },
            radii: [30.; 4],
            smooth: false,
        },
        30.,
        true,
    )
    .unwrap();
    let ats: Vec<f32> = capsule.iter().map(|s| s.0).collect();
    assert_eq!(ats, [0., 0.5, 0.5, 1.]);
    assert_eq!([capsule[0].1[3], capsule[3].1[3]], [0.22, 0.06]);
}

#[test]
fn baked_path_inside_alpha_combines_coat_and_shadow() {
    let (scene, _) = scene_of(
        r#"Path("M0 0L60 0L30 40Z").fill("clear").frame(width: 60, height: 40).glass(appearance: "dark", look: "baked")"#,
        false,
        [100., 80.],
    );
    let fill = scene
        .commands
        .iter()
        .find_map(|c| match c.step {
            Step::Path { fill: Some(color), .. } => Some(color),
            _ => None,
        })
        .unwrap();
    let clear = 1. - 0.302_f64;
    let cover = 1. - clear * clear * (1. - 0.32 * 0.302);
    assert!(near(fill[3], cover, 1e-3), "{fill:?} vs {cover}");
}

#[test]
fn panel_custom_tint_and_radii_follow_panel_rules() {
    let day = Theme::standard(false);
    let night = Theme::standard(true);
    let program = TableRange { start: 0, count: 16 };
    let rect = BoxShape {
        frame: Frame { x: 0., y: 0., width: 40., height: 20. },
        radii: [0.; 4],
        smooth: false,
    };
    let own = BoxShape { radii: [3.; 4], ..rect };
    assert_eq!(Panel::default().resolve(&day, own, None, program).glass.panel.shape.radii, [3.; 4]);
    assert_eq!(Panel::default().resolve(&day, rect, None, program).glass.panel.shape.radii, [10.; 4]);
    assert_eq!(Panel { radius: Some(6.), ..Default::default() }.resolve(&day, own, None, program).glass.panel.shape.radii, [6.; 4]);

    let fill_of = |options: &str, dark: bool| -> [f64; 4] {
        let src = format!("Rect().frame(width: 40, height: 20).glass({options})");
        let (scene, _) = scene_of(&src, dark, [40., 20.]);
        scene
            .commands
            .iter()
            .find_map(|c| match c.step {
                Step::Fill { color, .. } => Some(color),
                _ => None,
            })
            .unwrap()
    };
    let approx = |a: [f64; 4], b: [f64; 4]| a.iter().zip(b).all(|(x, y)| near(*x, y, 1e-6));
    assert!(approx(fill_of(r##"tint: "#ff0000", tintAlpha: 0.5"##, false), [1., 0.5, 0.5, 0.97]));
    assert!(approx(fill_of(r##"tint: "#ff0000", tintAlpha: 0.5, customTint: true"##, false), [1., 0., 0., 0.97]));
    assert!(approx(fill_of("tint: [2, 0.0 / 0.0, 0]", false), [1., 0., 0., 0.97]));
    let mut night_card = night.token("card");
    night_card[3] = 0.94;
    assert!(approx(fill_of("tintAlpha: 9", true), night_card));

    assert_eq!(frost_tone(true, false).0, 30.);
    let forced = Panel { force_blur: true, tint: Some([1., 0., 0., 1.]), ..Default::default() }
        .resolve(&day, rect, None, program);
    assert_eq!(forced.frost.tint & 0xff, 0);
}

#[test]
fn panel_lens_takes_same_tint_as_panel_from_loom_document() {
    let tint_of = |options: &str| -> Option<[f64; 4]> {
        let src = format!("Rect().frame(width: 40, height: 40).glass({options})");
        glass_style_of(&src, false).and_then(|s| s.tint)
    };
    assert_eq!(tint_of("tint: [1, 0, 0, 0.82], tintAlpha: 0, customTint: true"), Some([1., 0., 0., 0.82]));
    assert_eq!(tint_of("tint: [1, 0, 0, 0.82], tintAlpha: 0"), Some([1., 0., 0., 0.]));
    assert_eq!(tint_of("tint: [1, 0, 0, 0.82], tintAlpha: 9"), Some([1., 0., 0., 1.]));
    assert_eq!(tint_of("tint: [1, 0, 0, 0.82]"), Some([1., 0., 0., 0.82]));
    assert_eq!(tint_of("tintAlpha: 0.5"), None);
}

#[test]
fn panel_null_leaves_shadow_and_border_on() {
    let with_null = glass_style_of("Rect().frame(width: 40, height: 40).glass(shadow: null, border: null)", false).unwrap();
    assert!(with_null.shadow);
    assert!(with_null.border);

    let no_border = glass_style_of("Rect().frame(width: 40, height: 40).glass(border: false)", false).unwrap();
    assert!(!no_border.border);

    let no_shadow = glass_style_of("Rect().frame(width: 40, height: 40).glass(shadow: false)", false).unwrap();
    assert!(!no_shadow.shadow);
}

#[test]
fn panel_forced_blur_and_chrome_follow_theme_rules() {
    let forced = glass_style_of("Rect().frame(width: 40, height: 40).glass(forceBlur: true)", false).unwrap();
    assert!(!forced.lens);
    assert!(forced.force_blur);

    let mut tokens = std::collections::HashMap::new();
    tokens.insert("background".to_string(), [1., 1., 1., 1.]);
    tokens.insert("card".to_string(), [0.1, 0.1, 0.1, 1.]);
    let night = Theme::new(true, tokens);
    let shape = BoxShape {
        frame: Frame { x: 0., y: 0., width: 40., height: 20. },
        radii: [0.; 4],
        smooth: false,
    };
    let program = TableRange { start: 0, count: 16 };
    let chrome = Panel { appearance: Appearance::Chrome, ..Default::default() }.resolve(&night, shape, None, program);
    let light = Panel { appearance: Appearance::Light, ..Default::default() }.resolve(&night, shape, None, program);
    let system = Panel { appearance: Appearance::System, ..Default::default() }.resolve(&night, shape, None, program);
    assert_eq!(chrome.fill, light.fill);
    assert_ne!(chrome.fill, system.fill);
}

#[test]
fn modifiers_become_the_glass_look() {
    let plain = glass_style_of("Rect().frame(width: 40, height: 40).glass()", false).unwrap();
    assert!(plain.lens);
    assert_eq!(plain.radius, Some(16.));
    assert!(!plain.dark);
    assert!(!plain.clear);
    assert_eq!(plain.tint, None);

    let full = glass_style_of(
        r#"Rect().frame(width: 40, height: 40).glass(radius: 7, style: "clear", appearance: "dark", tint: [1, 0, 0, 1], tintAlpha: 0.5, clip: true, interactive: true)"#,
        false,
    )
    .unwrap();
    assert_eq!(full.radius, Some(7.));
    assert!(full.dark && full.clear && full.clip);
    assert_eq!(full.tint, Some([1., 0., 0., 0.5]));

    assert_eq!(glass_style_of("Rect().frame(width: 40, height: 40)", false), None);
}

#[test]
fn plain_glass_takes_hosts_base_tint() {
    let tints = GlassTints {
        system: Some([0., 0., 1., 1.]),
        light: Some([1., 1., 1., 1.]),
        dark: Some([0., 0., 1., 1.]),
    };
    let tint_of = |options: &str| -> Option<[f64; 4]> {
        let style = glass_style_of(&format!("Rect().frame(width: 40, height: 40).glass({options})"), true).unwrap();
        if style.clear {
            style.tint
        } else {
            style.shown_tint(tints)
        }
    };
    assert_eq!(tint_of(""), Some([0., 0., 1., 0.3]));
    assert_eq!(tint_of("tintAlpha: 0.65"), Some([0., 0., 1., 0.65]));
    assert_eq!(tint_of(r#"appearance: "light""#), Some([1., 1., 1., 0.3]));
    assert_eq!(tint_of("tint: [1, 0, 0, 1]"), Some([1., 0., 0., 1.]));
    assert_eq!(tint_of(r#"style: "clear""#), None);

    let night = Theme::standard(true);
    let shape = BoxShape {
        frame: Frame { x: 0., y: 0., width: 40., height: 20. },
        radii: [0.; 4],
        smooth: false,
    };
    let program = TableRange { start: 0, count: 16 };
    let base_fill = Panel { tint_alpha: Some(1.0), ..Default::default() }
        .resolve(&night, shape, Some([0., 0., 1., 1.]), program)
        .fill;
    assert_eq!(base_fill, [0., 0., 1., 0.94]);
    let red_fill = Panel { tint: Some([1., 0., 0., 1.]), ..Default::default() }
        .resolve(&night, shape, Some([0., 0., 1., 1.]), program)
        .fill;
    assert_eq!(red_fill, [1., 0., 0., 0.94]);
}

#[test]
fn outline_coverage_fills_inside_of_square() {
    let square = vec![vec![
        GlassPoint::new(1., 1.),
        GlassPoint::new(3., 1.),
        GlassPoint::new(3., 3.),
        GlassPoint::new(1., 3.),
    ]];
    let cov = outline::coverage(&square, GlassRect::new(0., 0., 4., 4.), 1., 4, 4).unwrap();
    assert_eq!(cov, [0, 0, 0, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 0, 0, 0]);
}

#[test]
fn changed_effects_answer_switches_segments_lens_allowance() {
    let source = r#"VStack { Segments(titles: ["One", "Two"], selected: 0, glassSize: "xl") }.frame(width: 400, height: 50)"#;
    let mut screen = Screen::open(source, surface(400., 50.));
    screen.page.set_scene_only(true);
    screen.frame();
    assert!(screen.page.snapshot().unwrap().display.drawing().unwrap().allows_lenses());
    screen.surface.reduces_transparency = true;
    screen.frame_at(1.);
    assert!(!screen.page.snapshot().unwrap().display.drawing().unwrap().allows_lenses());
    screen.surface.reduces_transparency = false;
    screen.frame_at(2.);
    assert!(screen.page.snapshot().unwrap().display.drawing().unwrap().allows_lenses());
}

#[test]
fn only_enabled_pressed_view_swells_its_glass() {
    let glass = ".glass(interactive: true)";
    let tap = r#".onTap { emit("tap") }"#;
    let fill = "Rect().fillWidth().fillHeight()";
    let swells = |content: &str, modifiers: &str| -> bool {
        let source = format!(
            "ZStack(alignment: .topLeading) {{ ZStack {{ {content} }}.frame(width: 100, height: 50){modifiers}.offset(x: 100, y: 80) }}.frame(width: 400, height: 300)"
        );
        let mut screen = Screen::open(&source, surface(400., 300.));
        screen.page.set_scene_only(true);
        screen.frame();
        down(&mut screen, 150., 105.);
        screen.frame_at(0.1);
        let snap = screen.page.snapshot().unwrap();
        let scene = snap.display.drawing().unwrap();
        scene.commands.iter().any(|c| match c.step {
            Step::Group { effect: Effect::Transform(t), .. } => (t.a - 1.).abs() > 1e-6 || (t.d - 1.).abs() > 1e-6,
            _ => false,
        })
    };
    assert!(swells(r#"Text("Label")"#, &format!("{glass}{tap}")));
    assert!(swells(r#"Text("Label")"#, &format!(r#".glass(interactive: true, look: "baked"){tap}"#)));
    assert!(swells(&format!("{fill}{tap}"), glass));
    assert!(!swells(r#"Text("Label")"#, &format!("{glass}{tap}.disabled(true)")));
    assert!(!swells(&format!("{fill}{tap}"), &format!("{glass}.disabled(true)")));
    assert!(!swells(r#"Text("Label")"#, glass));
    assert!(!swells(r#"Text("Label").selectable()"#, &format!("{glass}{tap}")));
    assert!(!swells(r#"Segments(titles: ["One", "Two"], selected: 0).fillWidth()"#, &format!("{glass}{tap}")));
    assert!(!swells(&format!("{fill}{glass}"), tap));
}

#[test]
fn lost_release_lets_go_of_glass_segments() {
    let (mut screen, centers) = open_segments();
    for lost in 0..2 {
        down(&mut screen, centers[1], 18.);
        move_to(&mut screen, centers[2], 18., true);
        if lost == 0 {
            screen.input(&[Touch::CancelPress]);
        } else {
            screen.input(&[Touch::CancelPress]);
            down(&mut screen, 5., 45.);
        }
        up(&mut screen, centers[2], 18.);
        screen.now += 5.;
        screen.frame();
        screen.frame();
        assert!(!screen.page.snapshot().unwrap().moves_on);
    }
    assert_eq!(taps(&mut screen), Vec::<String>::new());
}

#[test]
fn another_button_does_not_release_glass_segment() {
    let (mut screen, centers) = open_segments();
    down(&mut screen, centers[1], 18.);
    screen.input(&[Touch::ContextMenu { point: at(centers[1], 18.), segments: None }]);
    assert_eq!(taps(&mut screen), Vec::<String>::new());
    up(&mut screen, centers[1], 18.);
    assert_eq!(taps(&mut screen), vec!["1"]);
}

#[test]
fn hovering_glass_segments_reaches_control_asks_frame_and_rests() {
    let layout = SegmentedLayout::new(&[21., 21., 35.], SegmentSize::ExtraLarge);
    let centers: Vec<f64> = layout.pill_frames.iter().map(|p| p.x + p.width / 2.).collect();
    let mut lens = SegmentedLens::new(layout.clone(), 0);
    let mut now = 0.;
    for &(x, asks) in &[(centers[1], true), (centers[1] + 1., false), (centers[2], true), (centers[2] + 1., false)] {
        now += 10.;
        lens.advance(now);
        assert_eq!(lens.pointer_moved(x, now), asks, "{x}");
    }
    assert!(lens.pointer_exited(now));
    assert!(!lens.pointer_exited(now));
    assert!(lens.pointer_moved(centers[0], now));
    assert!(lens.pointer_exited(now));
    now += 5.;
    assert!(!lens.state(now).animating);

    let wide = r#"Segments(titles: ["One", "Two", "Three"], selected: 0, glassSize: "xl").frame(width: 400, height: 50)"#;
    let mut wide_screen = Screen::open(wide, surface(400., 50.));
    let wide_origin = ((400. - layout.control_size.width) / 2.).round();
    assert!(wide_origin > 0.);
    let mut wide_lens = SegmentedLens::new(layout, 0);
    let hits: Vec<bool> = centers.iter().map(|&c| wide_lens.pointer_moved(c, 0.)).collect();
    assert_eq!(hits, [true, true, true]);
    assert_eq!(segments_centers(&mut wide_screen).len(), 3);
}

#[test]
fn screen_reader_press_picks_glass_segment() {
    let (mut screen, _) = open_segments();
    let area = ModelFrame { width: 400., height: 50., ..ModelFrame::default() };
    let told = screen.page.told(&Host, area, &mut Host).unwrap().unwrap();
    let third = told
        .iter()
        .find(|node| node.role == ToldRole::RadioButton && node.label == "Three")
        .unwrap();
    assert_eq!(third.part, 2);
    let nodes = screen.page.spoken_nodes(&Host).unwrap();
    let seg_row = nodes
        .iter()
        .position(|node| node.element == segments_element(&screen).unwrap())
        .unwrap();
    assert!(
        screen
            .page
            .act_on_told(nodes, seg_row, AccessAction::Segment(third.part), screen.now, &mut Host)
            .unwrap()
    );
    screen.hear();
    assert_eq!(taps(&mut screen), vec!["2"]);
}

#[test]
fn glass_segments_pick_on_release_and_follow_drag() {
    let (mut screen, centers) = open_segments();
    down(&mut screen, centers[1], 18.);
    assert_eq!(taps(&mut screen), Vec::<String>::new());
    up(&mut screen, centers[1], 18.);
    assert_eq!(taps(&mut screen), vec!["1"]);

    screen.frame_at(2.);
    down(&mut screen, centers[1], 18.);
    for step in 1..=6 {
        screen.now += 0.05;
        let x = centers[1] + (centers[2] - centers[1]) * f64::from(step) / 6.;
        move_to(&mut screen, x, 18., true);
        screen.frame();
    }
    up(&mut screen, centers[2], 18.);
    assert_eq!(taps(&mut screen), vec!["2"]);
    screen.frame_at(10.);
    screen.frame();
    assert!(!screen.page.snapshot().unwrap().moves_on);
}

#[test]
fn glass_segments_that_vanish_or_stop_during_press_pick_nothing() {
    for gone in ["", "removed", "hidden", "disabled", "busy", "empty"] {
        let (mut screen, centers) = open_segments();
        down(&mut screen, centers[0], 18.);
        move_to(&mut screen, centers[1], 18., true);
        screen.set("gone", Input::Text(gone));
        screen.frame_at(0.1);
        up(&mut screen, centers[1], 18.);
        assert_eq!(taps(&mut screen), if gone.is_empty() { vec!["1".to_string()] } else { Vec::new() }, "{gone}");
        assert_eq!(screen.value("tab"), Value::Int(if gone.is_empty() { 1 } else { 0 }), "{gone}");
        screen.set("gone", Input::Text(""));
        screen.frame_at(3.);
        screen.frame_at(6.);
        click(&mut screen, centers[2], 18.);
        assert_eq!(taps(&mut screen).last().map(String::as_str), Some("2"), "{gone}");
    }
}

#[test]
fn held_glass_segments_survive_scroll_of_lazy_list() {
    let source = r#"
state tab = 0
ScrollView { List(spacing: 0) { for row in range(200) key row {
    if row == 0 { Segments(titles: ["One", "Two", "Three"], binding: $tab, glassSize: "xl").onTap { emit("tap", tab) } } else { Rect().frame(width: 400, height: 40) }
} } }.fillWidth().fillHeight()
"#;
    let mut screen = Screen::open(source, surface(400., 50.));
    screen.page.set_scene_only(true);
    screen.frame();
    let centers = segments_centers(&mut screen);
    down(&mut screen, centers[0], 18.);
    for dy in [-4000., 4000.] {
        screen.scroll(at(centers[0], 18.), 0., dy, true);
        for _ in 0..2 {
            screen.now += 0.1;
            screen.frame();
        }
    }
    move_to(&mut screen, centers[1], 18., true);
    up(&mut screen, centers[1], 18.);
    assert_eq!(taps(&mut screen), vec!["1"]);
}

#[test]
fn binding_change_moves_glass_selection() {
    let (mut screen, _) = open_segments();
    screen.now = 1.;
    screen.surface.now = 1.;
    screen.set("tab", Input::Int(2));
    screen.frame();
    assert!(screen.page.snapshot().unwrap().moves_on);
    assert_eq!(segments_selected(&screen), Some(2));
}

#[test]
fn glass_segments_show_document_pick_or_revert_on_refusal() {
    for (action, times, expected) in [
        ("tab = newValue == 2 ? 1 : newValue", 2, 1usize),
        ("tab = newValue == 2 ? tab : newValue", 1, 0usize),
    ] {
        let source = format!(
            r#"state tab = 0
Segments(titles: ["One", "Two", "Three"], selected: tab, glassSize: "xl").onChange {{ {action} }}.frame(width: 400, height: 50)"#
        );
        let mut screen = Screen::open(&source, surface(400., 50.));
        screen.page.set_scene_only(true);
        screen.frame();
        let third = segments_centers(&mut screen)[2];
        for pick in 1..=times {
            down(&mut screen, third, 25.);
            screen.now += 1.;
            screen.frame();
            up(&mut screen, third, 25.);
            for pause in [0.01, 2.] {
                screen.now += pause;
                screen.frame();
            }
            assert_eq!(screen.value("tab"), Value::Int(expected as i64), "{action} pick {pick}");
            assert_eq!(segments_selected(&screen), Some(expected), "{action} pick {pick}");
        }
    }
}

#[test]
fn glass_segments_show_selection_made_while_pointer_down() {
    let layout = SegmentedLayout::new(&[21., 21., 35.], SegmentSize::ExtraLarge);
    let mut lens = SegmentedLens::new(layout.clone(), 0);
    let pill1 = layout.pill_frames[1];
    lens.mouse_down(pill1.x + pill1.width / 2., 18., 0.);
    lens.set_selected(2, true, 1., None);
    lens.cancel(1.);
    for moment in [1.1, 3.] {
        lens.advance(moment);
    }
    assert_eq!(lens.state(3.).rect, layout.pill_frames[2]);

    let (mut screen, centers) = open_segments();
    down(&mut screen, centers[1], 18.);
    screen.now = 1.;
    screen.surface.now = 1.;
    screen.set("tab", Input::Int(2));
    screen.frame();
    screen.input(&[Touch::CancelPress]);
    for moment in [1.1, 3.] {
        screen.frame_at(moment);
    }
    assert_eq!(segments_selected(&screen), Some(2));
    assert!(!screen.page.snapshot().unwrap().moves_on);
}

#[test]
fn held_glass_segment_does_not_lift_its_row() {
    let source = r#"
state rows = ["a", "b", "c"]
state tab = 0
VStack(spacing: 0) {
    VStack(spacing: 0) {
        for row in rows key row {
            ZStack { Segments(titles: ["One", "Two"], binding: $tab, glassSize: "xl") }.frame(width: 400, height: 50).id(row)
        }.onMove(hold: true) { emit("move", from, to) }
    }.frame(width: 400, height: 150).clip()
    Spacer()
}.frame(width: 400, height: 300)
"#;
    let mut screen = Screen::open(source, surface(400., 300.));
    let centers = segments_centers(&mut screen);
    down(&mut screen, centers[1], 25.);
    move_to(&mut screen, centers[1], 25., true);
    up(&mut screen, centers[1], 25.);
    assert_eq!(screen.take(), Vec::<String>::new());
    assert_eq!(screen.value("tab"), Value::Int(1));
}

#[test]
fn press_around_dragged_glass_toggle_ends() {
    let source = r#"
state on = false
VStack { Toggle(isOn: $on).frame(width: 44, height: 24).onChange { emit("on", newValue) } }.onPress { emit("press", pressed) }
"#;
    let mut screen = Screen::open(source, surface(44., 24.));
    down(&mut screen, 10., 12.);
    move_to(&mut screen, 30., 12., true);
    up(&mut screen, 30., 12.);
    assert_eq!(screen.take(), ["press true", "press false", "on true"]);
}

#[test]
fn only_glass_that_lenses_its_content_takes_the_content_in() {
    for (option, takes) in [(", contentLensing: 1", true), (", contentLensing: true", true), (", contentLensing: nil", false), (", contentLensing: false", false), ("", false)] {
        let source = format!("ZStack {{ Rect().fill(.accent).frame(width: 10, height: 10) }}.frame(width: 40, height: 40).glass(radius: 7{option})");
        let bytes = compiled(&source);
        let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
        let (mut layout, mut scene) = (PageLayout::default(), Scene::default());
        let viewport = Size { width: 100., height: 100. };
        layout.show(&mut session, &mut Host, viewport).unwrap();
        layout.scene_at(Stage::at(0.), viewport, Grid::default(), &mut scene);
        let (range, _) = scene.glass[0];
        let (at, end) = (range.start as usize, (range.start + range.count) as usize);
        assert_eq!(scene.glass_content(&session, &layout.layout.tree, at, end, false).is_some(), takes, "{option}");
    }
}

fn joined(content: &str) -> Vec<(String, Option<usize>)> {
    let bytes = compiled(&format!("state on = true\nZStack {{ ZStack {{\n{content}\n}}.glassGroup(spacing: 5).id(\"group\") }}"));
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let (mut layout, mut scene) = (PageLayout::default(), Scene::default());
    let viewport = Size { width: 400., height: 400. };
    layout.show(&mut session, &mut Host, viewport).unwrap();
    layout.scene_at(Stage::at(0.), viewport, Grid::default(), &mut scene);
    let name = |instance: u32| {
        let properties = session.instances()[instance as usize].properties.slice(session.properties()).unwrap();
        properties.iter().find(|property| property.key == 48).map_or(String::new(), |id| session.values().text(id.value).unwrap())
    };
    let glasses = scene.glass.iter().map(|(range, style)| {
        let at = range.start as usize;
        let group = scene.hosted_glass_group(&session, &layout, at, style);
        (name(scene.commands[at].instance), group)
    });
    glasses.collect()
}

fn members(content: &str) -> Vec<String> {
    joined(content).into_iter().filter(|(_, group)| group.is_some()).map(|(name, _)| name).collect()
}

const PANE: &str = "frame(width: 40, height: 40).glass(radius: 16)";

#[test]
fn only_unchanged_glass_merges() {
    let changes = [
        "opacity(0.9)", "scale(1.1)", "scaleX(0.5)", "scaleY(0.5)", "rotation(10)", "blur(3)", "border(\"#FF0000\", width: 1)", "shadow(4)",
        "background(\"#FF0000\")", "hoverColor(\"#FF0000\")", "pressColor(\"#FF0000\")", "rowPin(from: 0)", "scrollPath(offset: 0, at: [0])", "clip()",
        "mask(\"m\")", "rasterize()", "aboveNatives()", "belowNatives()", "blend(\"multiply\")", "hidden(true)", "keyframes(opacity: [0, 1], duration: 1)",
        "keyframes(y: [0, 1], duration: 1)", "keyframes(blur: [0, 1], duration: 1)", "keyframes(background: [\"#FF0000\", \"#00FF00\"], duration: 1)",
    ];
    assert_eq!(members(&format!("ZStack {{}}.{PANE}.id(\"plain\")")), ["plain"]);
    for change in changes {
        let shown = members(&format!("ZStack {{}}.{PANE}.id(\"plain\")\nZStack {{}}.{PANE}.{change}.id(\"changed\")"));
        assert_eq!(shown, ["plain"], "{change}");
    }
}

#[test]
fn a_view_that_clips_scrolls_or_reacts_keeps_the_glass_inside_it_out() {
    let inside = |around: &str| {
        let source = around.replace("GLASS", &format!("ZStack {{}}.{PANE}.id(\"inside\")"));
        joined(&source).into_iter().find(|(name, _)| name == "inside").map(|(_, group)| group.is_some())
    };
    for (around, joins) in [
        ("ZStack { GLASS }", Some(true)),
        ("ZStack { GLASS }.offset(x: 4)", Some(true)),
        ("ZStack { GLASS }.glass(radius: 16)", Some(true)),
        ("Rect { GLASS }", None),
        ("Circle { GLASS }", None),
        ("ScrollView { GLASS }", Some(false)),
        ("ZStack { GLASS }.glass(radius: 16, clip: true)", Some(false)),
        ("ZStack { GLASS }.glass(radius: 16, interactive: true)", Some(false)),
    ] {
        assert_eq!(inside(around), joins, "{around}");
    }
    let groups = joined(&format!("ZStack {{}}.{PANE}.id(\"own\")\nZStack {{ ZStack {{}}.{PANE}.id(\"other\") }}.glassGroup(spacing: 5)"));
    assert_eq!(groups, [("own".to_owned(), Some(0)), ("other".to_owned(), Some(1))]);
}
