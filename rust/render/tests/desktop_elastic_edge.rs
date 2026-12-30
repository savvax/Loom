#![forbid(unsafe_code)]

pub mod desktop_input;

use desktop_input::{Screen, at, near, square};
use loom_runtime::controls::{
    Point,
    batch::Input as Touch,
    stretch::overscroll,
    wheel::Phase,
};

const POINT: Point = Point { x: 100., y: 50. };

struct EdgeScreen {
    screen: Screen,
    rests: bool,
}

impl EdgeScreen {
    fn open(source: &str, right_to_left: bool, rests: bool) -> Self {
        let mut surface = square(200.);
        surface.right_to_left = right_to_left;
        let mut edge = Self {
            screen: Screen::open(source, surface),
            rests,
        };
        edge.frame(0.);
        edge
    }

    fn frame(&mut self, after: f64) {
        self.screen.now += after;
        self.screen.settle();
        if self.screen.moves {
            self.screen.moves = self.screen.input(&[
                Touch::HostBounces(true),
                Touch::HostRests(self.rests),
                Touch::WheelFrame,
            ]);
        }
    }

    fn turn(&mut self, dx: f64, dy: f64, precise: bool, phase: Phase, momentum: Phase, velocity: Option<Point>) -> bool {
        let line = if precise { 1. } else { 40. };
        self.screen.moves = true;
        let mut events = vec![
            Touch::WheelRules { rolls: false, embedded: false },
            Touch::HostRests(self.rests),
            Touch::HostBounces(true),
        ];
        if let Some(velocity) = velocity {
            events.push(Touch::LiftSpeed { velocity });
        }
        events.push(Touch::Wheel {
            point: POINT,
            dx: dx / line,
            dy: dy / line,
            phase,
            momentum,
            precise,
            modifiers: 0,
            inverted: false,
        });
        self.screen.input(&events)
    }

    fn scroll(&mut self, dx: f64, dy: f64, precise: bool) {
        self.turn(dx, dy, precise, Phase::None, Phase::None, None);
        self.screen.glide_from = Some(None);
        self.screen.touched = precise.then_some(POINT);
    }

    fn pull(&mut self, dy: f64, dx: f64, precise: bool) {
        self.screen.now += 0.01;
        self.scroll(dx, dy, precise);
        self.frame(0.01);
    }

    fn lift(&mut self, velocity: Point) -> bool {
        let speed = (velocity.x != 0. || velocity.y != 0.).then_some(velocity);
        self.screen.touched.take().is_some_and(|_| {
            self.turn(0., 0., true, Phase::Ended, Phase::None, speed) || self.screen.is_pulled()
        })
    }

    fn glide(&mut self, dx: f64, dy: f64) -> bool {
        let taken = self.screen.glide_from.is_some()
            && self.turn(dx, dy, true, Phase::None, Phase::Changed, None);
        self.screen.glide_from = taken.then_some(Some(POINT));
        taken
    }

    fn offset(&self) -> Point {
        self.screen.offset("list")
    }

    fn y(&self) -> f64 {
        self.offset().y
    }

    fn x(&self) -> f64 {
        self.offset().x
    }

    fn end(&self) -> f64 {
        self.screen.end("list")
    }

    fn pull_y(&self) -> f64 {
        overscroll(self.y(), self.end())
    }
}

fn stretch(drag: f64) -> f64 {
    ((1. - 1. / (drag * 0.075 / 200. + 1.)) * 200.).floor()
}

fn page(height: i64, modifiers: &str) -> String {
    format!(
        r#"ScrollView {{ Rect().frame(width: 200, height: {height}) }}{modifiers}.id("list").frame(width: 200, height: 200)"#
    )
}

fn strip(edges: &str) -> String {
    format!(
        r#"ScrollView(.horizontal, wheel: "pass") {{ Rect().frame(width: 300, height: 200) }}.elastic("{edges}").id("list").frame(width: 200, height: 200)"#
    )
}

#[test]
fn the_top_stretches_while_it_is_pulled_and_springs_back() {
    let mut screen = EdgeScreen::open(&page(1000, ""), false, false);
    assert_eq!(stretch(600.), 36.);
    for _ in 0..10 {
        screen.pull(60., 0., true);
    }
    assert_eq!(screen.y(), -36.);
    screen.frame(1.);
    assert_eq!(screen.y(), -36.);
    assert!(screen.lift(at(0., 0.)));
    screen.frame(0.1);
    assert!(screen.y() < -1.);
    assert!(screen.y() > -20.);
    screen.frame(1.);
    screen.frame(0.1);
    assert_eq!(screen.y(), 0.);
}

#[test]
fn pulling_back_leaves_the_edge_first() {
    let mut screen = EdgeScreen::open(&page(1000, ""), false, false);
    for _ in 0..10 {
        screen.pull(60., 0., true);
    }
    for _ in 0..5 {
        screen.pull(-60., 0., true);
    }
    assert!(near(screen.y(), -stretch(300.), 1.01));
    for _ in 0..6 {
        screen.pull(-60., 0., true);
    }
    assert!(screen.y() > 0.);
    let left = screen.y();
    screen.pull(-60., 0., true);
    assert_eq!(screen.y(), left + 60.);
    assert!(!screen.lift(at(0., 0.)));
}

#[test]
fn the_end_of_a_lazy_list_stretches() {
    for (pulls, step) in [(12, 1000.0), (60, 150.0)] {
        let mut screen = EdgeScreen::open(
            r#"ScrollView { List(spacing: 0) { for row in range(200) key row { Rect().frame(width: 200, height: row % 2 == 0 ? 30 : 50) } } }.id("list").frame(width: 200, height: 200)"#,
            false,
            false,
        );
        for _ in 0..pulls {
            screen.pull(-step, 0., true);
        }
        assert!(screen.lift(at(0., 0.)));
        for _ in 0..15 {
            screen.frame(0.1);
        }
        let end = screen.end();
        assert!(near(screen.y(), end, 0.01));
        screen.pull(-30., 0., true);
        assert!(near(screen.y(), end + 30., 0.01));
        screen.frame(0.1);
        assert!(near(screen.y(), end + 30., 0.01));
        screen.pull(-60., 0., true);
        assert!(near(screen.y(), end + 33., 0.01));
        assert!(screen.lift(at(0., 0.)));
        for _ in 0..15 {
            screen.frame(0.1);
        }
        assert!(near(screen.y(), end, 0.01));
    }
}

#[test]
fn elastic_picks_the_edges() {
    for (edges, top, bottom) in [
        ("both", true, true),
        ("top", true, false),
        ("bottom", false, true),
        ("none", false, false),
    ] {
        let mut screen = EdgeScreen::open(&page(300, &format!(r#".elastic("{edges}")"#)), false, false);
        screen.pull(100., 0., true);
        assert!(near(screen.y(), if top { -stretch(100.) } else { 0. }, 0.01), "{edges}");
        assert_eq!(screen.lift(at(0., 0.)), top, "{edges}");
        for _ in 0..15 {
            screen.frame(0.1);
        }
        screen.pull(-200., 0., true);
        let stretched = if cfg!(any(target_os = "linux", target_os = "windows")) {
            100. + stretch(100.)
        } else {
            200.
        };
        let expected = if bottom { stretched } else { 100. };
        assert!(near(screen.y(), expected, 0.01), "{edges}: {}", screen.y());
    }
}

#[test]
fn a_strip_stretches_at_the_edges_it_picks_and_springs_back() {
    for (edges, leading, trailing) in [
        ("both", true, true),
        ("leading", true, false),
        ("trailing", false, true),
        ("none", false, false),
    ] {
        let mut screen = EdgeScreen::open(&strip(edges), false, false);
        screen.pull(0., 100., false);
        assert_eq!(screen.x(), 0., "{edges}");
        for _ in 0..10 {
            screen.pull(0., 60., true);
        }
        assert!(near(screen.x(), if leading { -stretch(600.) } else { 0. }, 0.01), "{edges}");
        assert_eq!(screen.lift(at(0., 0.)), leading, "{edges}");
        for _ in 0..15 {
            screen.frame(0.1);
        }
        assert_eq!(screen.x(), 0., "{edges}");
        screen.pull(0., -90., true);
        assert!(!screen.lift(at(0., 0.)));
        screen.screen.now += 0.01;
        assert!(!screen.glide(-30., 0.));
        screen.frame(0.05);
        assert_eq!(screen.x() > 105., trailing, "{edges}");
        for _ in 0..15 {
            screen.frame(0.1);
        }
        assert_eq!(screen.x(), 100., "{edges}");
    }
}

#[test]
fn a_strip_from_the_right_stretches_at_its_leading_edge() {
    let mut column = EdgeScreen::open(&page(300, ""), false, false);
    column.pull(-100., 0., false);
    for _ in 0..10 {
        column.pull(-60., 0., true);
    }
    let mut screen = EdgeScreen::open(&strip("leading"), true, false);
    assert_eq!(screen.x(), 100.);
    for _ in 0..10 {
        screen.pull(0., -60., true);
    }
    assert!(screen.x() > 110.);
    assert!(near(screen.x(), column.y(), 0.01));
    assert!(screen.lift(at(0., 0.)));
    for _ in 0..15 {
        screen.frame(0.1);
    }
    assert_eq!(screen.x(), 100.);
    for _ in 0..10 {
        screen.pull(0., 60., true);
    }
    assert_eq!(screen.x(), 0.);
}

#[test]
fn a_short_list_stretches_under_a_trackpad_only() {
    let mut screen = EdgeScreen::open(&page(80, ""), false, false);
    screen.pull(100., 0., false);
    assert_eq!(screen.y(), 0.);
    screen.pull(100., 0., true);
    assert!(near(screen.y(), -stretch(100.), 0.01));
}

#[test]
fn momentum_bounces_off_the_end() {
    let mut screen = EdgeScreen::open(&page(300, ""), false, false);
    screen.pull(-90., 0., true);
    assert!(!screen.lift(at(0., 0.)));
    screen.screen.now += 0.01;
    assert!(!screen.glide(0., -30.));
    assert_eq!(screen.y(), 100.);
    screen.frame(0.05);
    assert!(screen.y() > 105.);
    for _ in 0..15 {
        screen.frame(0.1);
    }
    assert_eq!(screen.y(), 100.);
}

#[test]
fn an_edge_lets_go_at_rest_where_no_lift_arrives() {
    let mut screen = EdgeScreen::open(&page(1000, ""), false, true);
    screen.pull(100., 0., true);
    for _ in 0..15 {
        screen.frame(0.1);
    }
    assert_eq!(screen.y(), 0.);
}

#[test]
fn an_edge_that_came_back_leaves_the_other_edge_alone() {
    let mut screen = EdgeScreen::open(&page(500, ""), false, true);
    screen.pull(-400., 0., true);
    let expected = if cfg!(any(target_os = "linux", target_os = "windows")) {
        300. + stretch(100.)
    } else {
        400.
    };
    assert!(near(screen.y(), expected, 0.01), "{}", screen.y());
    screen.frame(1.);
    screen.frame(0.6);
    assert_eq!(screen.y(), 300.);
    screen.screen.now += 0.0005;
    screen.scroll(0., 300., true);
    assert_eq!(screen.y(), 0.);
    screen.pull(100., 0., true);
    assert!(near(screen.y(), -stretch(100.), 0.001));
}

#[test]
fn an_edge_forgets_a_list_that_went_elsewhere() {
    let mut screen = EdgeScreen::open(&page(1000, ""), false, false);
    screen.pull(9., 0., true);
    assert_eq!(screen.y(), 0.);
    assert!(screen.lift(at(0., 0.)));
    screen.scroll(0., -400., false);
    assert_eq!(screen.y(), 400.);
    screen.scroll(0., -9., true);
    assert_eq!(screen.y(), 409.);
    screen.frame(0.1);
    assert_eq!(screen.y(), 409.);
}

#[test]
fn fingers_that_lift_while_they_pull_send_the_edge_further() {
    let mut furthest = Vec::new();
    for velocity in [0.0, -6000.0] {
        let mut screen = EdgeScreen::open(&page(1000, ""), false, false);
        for _ in 0..10 {
            screen.pull(60., 0., true);
        }
        assert!(screen.lift(at(0., velocity)));
        let mut least = screen.y();
        for _ in 0..60 {
            screen.frame(1. / 60.);
            least = least.min(screen.y());
        }
        furthest.push(least);
        assert_eq!(screen.y(), 0.);
    }
    assert_eq!(furthest[0], -36.);
    assert!(furthest[1] < -40.);
}

#[test]
fn an_edge_that_springs_back_follows_rows_that_arrive() {
    let mut screen = EdgeScreen::open(
        r#"
        state rows = 10
        on more() { rows = 20 }
        ScrollView { VStack(spacing: 0) { for row in range(rows) { Rect().frame(width: 200, height: 40) } } }.id("list").frame(width: 200, height: 200)
        "#,
        false,
        false,
    );
    screen.pull(-200., 0., true);
    for _ in 0..5 {
        screen.pull(-60., 0., true);
    }
    let min_over = if cfg!(any(target_os = "linux", target_os = "windows")) { 15. } else { 60. };
    assert!(screen.pull_y() > min_over);
    assert!(screen.lift(at(0., 0.)));
    screen.frame(1. / 60.);
    screen.screen.send("more", &[]);
    screen.frame(1. / 60.);
    assert_eq!(screen.end(), 600.);
    let next = screen.y();
    screen.frame(1. / 60.);
    assert!(screen.y() < next);
    assert!(screen.y() > 600.);
    screen.frame(1.);
    assert_eq!(screen.y(), 600.);
}

#[test]
fn rows_that_arrive_while_a_list_is_pulled_leave_the_others_where_they_are() {
    for (anchor, dy, first, last, kept) in [
        ("(anchor: .bottom)", 60.0, 0, 60, 800.0),
        ("", -60.0, 40, 100, 0.0),
    ] {
        for lifts in [false, true] {
            let source = format!(
                r#"
                state rows = range(40, 60)
                on more() {{ rows = range({first}, {last}) }}
                ScrollView{anchor} {{ List(spacing: 0) {{ for row in rows key row {{ Rect().frame(width: 200, height: 20) }} }} }}.id("list").frame(width: 200, height: 200)
                "#
            );
            let mut screen = EdgeScreen::open(&source, false, false);
            for _ in 0..12 {
                screen.pull(dy, 0., true);
            }
            let pulled = screen.y();
            assert_ne!(screen.pull_y(), 0., "{anchor}");
            if lifts {
                assert!(screen.lift(at(0., 0.)));
            }
            screen.screen.send("more", &[]);
            screen.frame(0.);
            assert_eq!(screen.y(), pulled + kept, "{anchor}");
            screen.pull(dy / 60., 0., true);
            screen.frame(3.);
            assert!(near(screen.y(), pulled + kept - dy / 60., 1.), "{anchor}");
        }
    }
}
