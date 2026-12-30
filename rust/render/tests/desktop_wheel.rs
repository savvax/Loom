#![forbid(unsafe_code)]

pub mod desktop_input;

use desktop_input::{Host, Screen, at, compiled, near, square};
use loom_runtime::{
    controls::{
        Point,
        actions::Tap,
        batch::{Change, Input as Touch, TimedInput},
        keyboard::{COMMAND, CONTROL, OPTION, SHIFT},
        wheel::Phase,
    },
    display::{Affine, Effect, HostWallpaper, Op, Step},
    environment::Environment,
    host::Effect as HostEffect,
    model::Trust,
    page::{LoopPause, Page},
};

const LINE: f64 = 40.;
const IMAGE_KEY: u16 = 29;
const POINT: Point = Point { x: 25., y: 50. };
const LIST: &str = "ScrollView { Rect().frame(width: 100, height: 400) }.frame(width: 100, height: 100)";

struct WheelScreen {
    screen: Screen,
    rests: bool,
    modifiers: u32,
    emitted: Vec<(String, Vec<String>)>,
}

impl WheelScreen {
    fn open(source: &str, right_to_left: bool) -> Self {
        let mut surface = square(100.);
        surface.right_to_left = right_to_left;
        surface.renders_frames = true;
        let bytes = compiled(source);
        let page = *Page::prepare_hosted(
            &bytes,
            Trust::App,
            &[],
            None,
            &[],
            Environment::default(),
            surface,
            None,
            Vec::new(),
            (HostWallpaper::default(), 0),
            false,
            false,
            false,
            LoopPause::FollowWindow,
            &mut Host,
        )
        .unwrap();
        let screen = Screen {
            page,
            surface,
            now: 0.,
            events: Vec::new(),
            calls: Vec::new(),
            hears_wheel: source.contains(".onScroll"),
            rolls: false,
            moves: false,
            glide_from: None,
            touched: None,
        };
        let mut w = Self {
            screen,
            rests: true,
            modifiers: 0,
            emitted: Vec::new(),
        };
        w.frame(0.);
        w
    }

    fn collect(&mut self) {
        let session = self.screen.page.snapshot().unwrap().session;
        let values = session.values();
        for effect in session.effects() {
            if let HostEffect::Emit { name, args, .. } = effect {
                let name = values.string(*name).unwrap().to_owned();
                let words: Vec<String> = args.iter().map(|&v| values.text(v).unwrap()).collect();
                self.emitted.push((name, words));
            }
        }
    }

    fn input(&mut self, events: &[Touch<'_>]) -> bool {
        self.screen.surface.now = self.screen.now;
        let inputs: Vec<_> = events
            .iter()
            .map(|&event| TimedInput { time: self.screen.now, event })
            .collect();
        let tap = |_, local: Option<Point>, _| Tap { local: local.unwrap_or_default(), ..Tap::default() };
        let (_, changes) = self
            .screen
            .page
            .step_inputs(&[], &inputs, self.screen.surface, &mut Host, tap)
            .unwrap();
        let taken = changes.iter().any(|c| matches!(c, Change::Consumed | Change::Scroll { .. }));
        self.collect();
        taken
    }

    fn frame(&mut self, time: f64) {
        self.screen.now = time;
        self.screen.surface.now = time;
        self.screen.page.step(&[], &[], self.screen.surface, &mut Host).unwrap();
        self.collect();
        if self.screen.moves {
            let rests = self.rests;
            self.screen.moves = self.input(&[
                Touch::HostBounces(true),
                Touch::HostRests(rests),
                Touch::WheelFrame,
            ]);
        }
    }

    fn turn(
        &mut self,
        point: Point,
        dx: f64,
        dy: f64,
        precise: bool,
        phase: Phase,
        momentum: Phase,
        modifiers: u32,
    ) -> bool {
        let line = if precise { 1. } else { LINE };
        self.screen.moves = true;
        let rests = self.rests;
        self.input(&[
            Touch::WheelRules { rolls: false, embedded: false },
            Touch::HostRests(rests),
            Touch::HostBounces(true),
            Touch::Wheel {
                point,
                dx: dx / line,
                dy: dy / line,
                phase,
                momentum,
                precise,
                modifiers,
                inverted: false,
            },
        ])
    }

    fn scroll(&mut self, point: Point, dx: f64, dy: f64, precise: bool, modifiers: u32) -> bool {
        self.end_glide();
        self.modifiers = modifiers;
        let taken = self.turn(point, dx, dy, precise, Phase::None, Phase::None, modifiers);
        self.screen.glide_from = Some(None);
        self.screen.touched = precise.then_some(point);
        taken
    }

    fn lift(&mut self) -> bool {
        let modifiers = self.modifiers;
        self.screen.touched.take().is_some_and(|point| {
            self.turn(point, 0., 0., true, Phase::Ended, Phase::None, modifiers) || self.screen.is_pulled()
        })
    }

    fn glide(&mut self, point: Point, dx: f64, dy: f64) -> bool {
        let modifiers = self.modifiers;
        let taken = self.screen.glide_from.is_some()
            && self.turn(point, dx, dy, true, Phase::None, Phase::Changed, modifiers);
        self.screen.glide_from = taken.then_some(Some(point));
        taken
    }

    fn end_glide(&mut self) {
        let modifiers = self.modifiers;
        if let Some(Some(point)) = self.screen.glide_from.take()
            && self.screen.hears_wheel
        {
            self.turn(point, 0., 0., true, Phase::None, Phase::Ended, modifiers);
        }
    }

    fn hover(&mut self, point: Point) {
        self.input(&[Touch::Hover { point, leave_local: None, content_changed: false }]);
    }

    fn exit(&mut self) {
        self.screen.touched = None;
        self.screen.glide_from = None;
        self.input(&[Touch::Leave, Touch::CancelScroll]);
    }

    fn cancel_scroll(&mut self) {
        self.screen.touched = None;
        self.screen.glide_from = None;
        self.input(&[Touch::CancelScroll]);
    }

    fn take_full(&mut self) -> Vec<Vec<String>> {
        std::mem::take(&mut self.emitted)
            .into_iter()
            .map(|(n, args)| std::iter::once(n).chain(args).collect())
            .collect()
    }

    fn take_joined(&mut self) -> Vec<String> {
        self.take_full().into_iter().map(|parts| parts.join(" ")).collect()
    }

    fn take_args(&mut self) -> Vec<Vec<String>> {
        std::mem::take(&mut self.emitted).into_iter().map(|(_, args)| args).collect()
    }

    fn take_args_joined(&mut self) -> Vec<String> {
        self.take_args().into_iter().map(|parts| parts.join(" ")).collect()
    }

    fn scroll_offset_y(&self) -> f64 {
        let instance = self.screen.page.scroll_instance(None).unwrap();
        let snap = self.screen.page.snapshot().unwrap();
        let element = snap.layout.element(instance as usize).unwrap();
        snap.layout.layout.offset(element).y
    }

    fn leading_x(&self, id: &str) -> f64 {
        let element = self.screen.element(id);
        let snap = self.screen.page.snapshot().unwrap();
        let tree = &snap.layout.layout.tree;
        let offset = snap.layout.layout.offset(element).x;
        let max_offset = (tree.content(element).width - tree.n(element).frame.width).max(0.);
        if self.screen.surface.right_to_left {
            max_offset - offset
        } else {
            offset
        }
    }

    fn picture_top(&mut self, name: &str) -> f64 {
        self.screen.page.ensure_display().unwrap();
        let snap = self.screen.page.snapshot().unwrap();
        let scene = snap.display.drawing().unwrap();
        let instances = snap.session.instances();
        let properties = snap.session.properties();
        let values = snap.session.values();
        let mut stack: Vec<(usize, Affine)> = Vec::new();
        let mut current = Affine::moved(0., 0.);
        for (index, cmd) in scene.commands.iter().enumerate() {
            while stack.last().is_some_and(|&(end, _)| end == index) {
                current = stack.pop().unwrap().1;
            }
            match cmd.step {
                Step::Group { effect: Effect::Transform(t), end } => {
                    stack.push((end as usize, current));
                    current = current.then(t);
                }
                Step::Content(Op::Picture { frame, .. }) => {
                    let props = instances[cmd.instance as usize].properties.slice(properties).unwrap();
                    if let Some(prop) = props.iter().rev().find(|p| p.key == IMAGE_KEY && p.action.is_none())
                        && values.text(prop.value).unwrap() == name
                    {
                        return current.bounds(frame).y;
                    }
                }
                _ => {}
            }
        }
        panic!("picture {name} not drawn");
    }
}

#[test]
fn on_scroll_receives_wheel_lines_rather_than_scaled_pixels() {
    let point = at(50., 50.);
    let mut screen = WheelScreen::open(
        r#"Rect().frame(width: 100, height: 100).onScroll { emit("wheel", dy, precise) }"#,
        false,
    );
    screen.scroll(point, 0., -120., false, 0);
    screen.scroll(point, 0., -20., true, 0);
    assert_eq!(screen.take_joined(), ["wheel -3 false", "wheel -20 true"]);
}

#[test]
fn on_scroll_and_swallows_scroll_stop_the_wheel() {
    let list = r#"
    ScrollView {
        VStack(spacing: 0) {
            Rect().frame(width: 100, height: 50).onScroll { emit("wheel") }
            Rect().frame(width: 100, height: 400)
        }
    }.frame(width: 100, height: 100)
    "#;
    let wheel = |source: &str, y: f64| -> (f64, Vec<String>) {
        let mut screen = WheelScreen::open(source, false);
        screen.scroll(at(50., y), 0., -20., true, 0);
        (screen.scroll_offset_y(), screen.take_joined())
    };

    let (offset, events) = wheel(list, 25.);
    assert_eq!(offset, 0.);
    assert_eq!(events, ["wheel"]);
    let (offset, _) = wheel(list, 75.);
    assert!(offset > 0.);

    let covered = format!("ZStack {{ {list}\nRect().frame(width: 100, height: 100).swallowsScroll() }}");
    assert_eq!(wheel(&covered, 75.).0, 0.);

    let below = format!(
        r#"ZStack {{ Rect().frame(width: 100, height: 100).onScroll {{ emit("wheel") }}.yieldsToControls()
{list} }}"#
    );
    let (offset, events) = wheel(&below, 75.);
    assert!(offset > 0.);
    assert_eq!(events, Vec::<String>::new());
}

#[test]
fn a_plain_wheel_has_no_phase() {
    let mut screen = WheelScreen::open(
        r#"Rect().frame(width: 100, height: 100).onScroll { emit("wheel", phase, x, dx, dy) }"#,
        false,
    );
    screen.scroll(POINT, 3., -20., false, 0);
    assert_eq!(screen.take_full(), [vec!["wheel", "", "25", "0.075", "-0.5"]]);
    screen.scroll(POINT, 3., -20., true, 0);
    assert_eq!(screen.take_full(), [vec!["wheel", "began", "25", "3", "-20"]]);
}

#[test]
fn a_busy_view_lets_the_wheel_through() {
    for modifier in [r#"onScroll { emit("wheel") }"#, "swallowsScroll()"] {
        for busy in [true, false] {
            let source = format!(
                "ZStack {{ {LIST}\nRect().frame(width: 100, height: 100).{modifier}.busy({busy}) }}"
            );
            let mut screen = WheelScreen::open(&source, false);
            screen.scroll(POINT, 0., -20., true, 0);
            assert_eq!(
                screen.take_full().is_empty(),
                busy || modifier == "swallowsScroll()",
                "{modifier}"
            );
            assert_eq!(screen.scroll_offset_y() > 0., busy, "{modifier}");
        }
    }
}

#[test]
fn on_scroll_yields_to_a_list_above_it() {
    for (above, yields) in [
        ("List { Rect().frame(width: 100, height: 400) }", true),
        ("Rect().frame(width: 100, height: 400).onTap { }", false),
    ] {
        let source = format!(
            r#"
            ScrollView {{
                ZStack {{
                    Rect().frame(width: 100, height: 400).onScroll {{ emit("wheel") }}.yieldsToControls()
                    {above}
                }}.frame(width: 100, height: 400)
            }}.frame(width: 100, height: 100)
            "#
        );
        let mut screen = WheelScreen::open(&source, false);
        screen.scroll(POINT, 0., -20., true, 0);
        assert_eq!(screen.take_full().is_empty(), yields, "{above}");
        assert_eq!(screen.scroll_offset_y() > 0., yields, "{above}");
    }
}

#[test]
fn a_plain_wheel_moves_a_strip_towards_its_end_in_both_directions() {
    for right_to_left in [false, true] {
        let direction = if right_to_left { "right to left" } else { "left to right" };
        let mut screen = WheelScreen::open(
            r#"ScrollView(.horizontal) { Rect().frame(width: 130, height: 100) }.frame(width: 100, height: 100).id("strip")"#,
            right_to_left,
        );
        let mut turn = |dy: f64, dx: f64, precise: bool| -> f64 {
            screen.scroll(POINT, dx, dy, precise, 0);
            screen.leading_x("strip")
        };
        assert_eq!(turn(20., 0., false), 0., "up at the start, {direction}");
        assert_eq!(turn(-20., 0., false), 20., "down at the start, {direction}");
        assert_eq!(turn(-20., 0., false), 30., "down to the end, {direction}");
        assert_eq!(turn(-20., 0., false), 30., "down at the end, {direction}");
        assert_eq!(turn(20., 0., false), 10., "up at the end, {direction}");
        assert_eq!(
            turn(0., if right_to_left { -5. } else { 5. }, true),
            5.,
            "a trackpad sideways, {direction}"
        );
    }
}

#[test]
fn a_passing_strip_gives_the_plain_wheel_to_the_page_at_its_end() {
    for right_to_left in [false, true] {
        let direction = if right_to_left { "right to left" } else { "left to right" };
        let mut screen = WheelScreen::open(
            r#"
            ScrollView { VStack(spacing: 0) {
                ScrollView(.horizontal, wheel: "pass") { Rect().frame(width: 130, height: 100) }.frame(width: 100, height: 100).id("strip")
                Rect().frame(width: 100, height: 400)
            } }.frame(width: 100, height: 100).id("page")
            "#,
            right_to_left,
        );
        assert_eq!(screen.leading_x("strip"), 0., "{direction}");
        assert!(screen.scroll(POINT, 0., -20., false, 0));
        assert_eq!(screen.leading_x("strip"), 20., "{direction}");
        assert!(screen.scroll(POINT, 0., -20., false, 0));
        assert_eq!(screen.leading_x("strip"), 30., "{direction}");
        assert_eq!(screen.screen.offset("page").y, 0., "{direction}");
        assert!(screen.scroll(POINT, 0., -20., false, 0));
        assert_eq!(screen.screen.offset("page").y, 20., "{direction}");
        assert!(screen.scroll(POINT, 0., -10., true, 0));
        assert_eq!(
            [screen.leading_x("strip"), screen.screen.offset("page").y],
            [30., 30.],
            "{direction}"
        );
    }
}

#[test]
fn a_view_moved_by_on_scroll_follows_the_fingers_in_spite_of_its_animation() {
    let point = at(50., 50.);
    let mut screen = WheelScreen::open(
        r#"
        state pos = 0
        ZStack(alignment: .topLeading) {
            ZStack { Image("face").frame(width: 40, height: 40) }.frame(width: 40, height: 40)
                .offset(y: pos).animation(duration: 1, curve: "linear")
        }.frame(width: 100, height: 100).onScroll { pos = pos + dy }
        "#,
        false,
    );
    screen.scroll(point, 0., 20., true, 0);
    screen.frame(0.1);
    assert!(near(screen.picture_top("face"), 20., 0.001));
    assert!(screen.glide(point, 0., 10.));
    screen.frame(0.2);
    assert!(near(screen.picture_top("face"), 30., 0.001));
}

#[test]
fn a_trackpad_gesture_begins_and_ends_in_its_view() {
    let mut screen = WheelScreen::open(
        r#"
        VStack(spacing: 0) {
            Rect().frame(width: 100, height: 50).onScroll { emit("scroll", phase, dy, momentum) }
            ScrollView { Rect().frame(width: 100, height: 400) }.frame(width: 100, height: 50).id("list")
        }
        "#,
        false,
    );
    let view = at(50., 25.);
    let list = at(50., 75.);
    let move_points = |s: &mut WheelScreen, points: &[Point], precise: bool| {
        for &p in points {
            s.screen.now += 0.1;
            s.scroll(p, 0., -8., precise, 0);
        }
    };
    let rest = |s: &mut WheelScreen, dt: f64| {
        let next = s.screen.now + dt;
        s.frame(next);
    };

    move_points(&mut screen, &[view, list, view], true);
    let _ = screen.lift();
    assert_eq!(
        screen.take_args_joined(),
        ["began -8 false", "changed -8 false", "changed -8 false", "ended 0 false"]
    );
    assert_eq!(screen.screen.offset("list").y, 0.);

    move_points(&mut screen, &[list, view, list], true);
    let _ = screen.lift();
    assert_eq!(screen.take_args_joined(), Vec::<String>::new());
    assert_eq!(screen.screen.offset("list").y, 16.);

    screen.rests = false;
    move_points(&mut screen, &[view, view], true);
    rest(&mut screen, 0.3);
    move_points(&mut screen, &[view], true);
    let _ = screen.lift();
    assert_eq!(
        screen.take_args_joined(),
        ["began -8 false", "changed -8 false", "changed -8 false", "ended 0 false"]
    );

    move_points(&mut screen, &[view], true);
    rest(&mut screen, 0.3);
    screen.hover(view);
    assert_eq!(screen.take_args_joined(), ["began -8 false"]);

    screen.hover(at(51., 25.));
    let _ = screen.lift();
    assert_eq!(screen.take_args_joined(), ["ended 0 false"]);

    screen.rests = true;
    move_points(&mut screen, &[view], true);
    rest(&mut screen, 0.2);
    assert_eq!(screen.take_args_joined(), ["began -8 false"]);

    rest(&mut screen, 0.1);
    let _ = screen.lift();
    assert_eq!(screen.take_args_joined(), ["ended 0 false"]);

    move_points(&mut screen, &[view], true);
    screen.exit();
    assert_eq!(screen.take_args_joined(), ["began -8 false", "cancelled 0 false"]);

    move_points(&mut screen, &[view], true);
    screen.cancel_scroll();
    let _ = screen.lift();
    assert_eq!(screen.take_args_joined(), ["began -8 false", "cancelled 0 false"]);

    move_points(&mut screen, &[view, view], false);
    let _ = screen.lift();
    assert_eq!(screen.take_args_joined(), [" -0.2 false", " -0.2 false"]);
}

#[test]
fn on_scroll_receives_the_held_keys_until_the_glide_ends() {
    let mut screen = WheelScreen::open(
        r#"Rect().frame(width: 100, height: 100).onScroll { emit("wheel", momentum, join(modifiers, "+")) }"#,
        false,
    );
    for held in [0u32, CONTROL, SHIFT | OPTION, COMMAND] {
        screen.scroll(POINT, 0., -40., false, held);
    }
    assert_eq!(
        screen.take_args(),
        [
            vec!["false", ""],
            vec!["false", "ctrl"],
            vec!["false", "shift+option"],
            vec!["false", "cmd"],
        ]
    );
    screen.scroll(POINT, 0., -20., true, CONTROL);
    assert!(screen.glide(POINT, 0., -10.));
    screen.end_glide();
    screen.scroll(POINT, 0., -40., false, 0);
    assert_eq!(
        screen.take_args(),
        [
            vec!["false", "ctrl"],
            vec!["true", "ctrl"],
            vec!["true", "ctrl"],
            vec!["false", ""],
        ]
    );
}
