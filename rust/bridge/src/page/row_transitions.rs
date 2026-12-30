use super::{queries::query, stage::{Picture, Stage, ease, eased, near, numbers, within}};
use loom_runtime::{layout::tree::Kind, model::Frame, session::{Input, Input::{Bool, List, Text}}};

const FADES: &str = r#".transition("fade/1/linear|fade/1/linear")"#;
const ROWS: &str = "List(spacing: 0)";

const STRUCTURAL: &str = "meta structuralAnimation = 1";

impl Stage {
    fn drawn(&mut self, time: f64, changes: &[(&str, Input<'_>)]) -> Vec<Picture> {
        self.draw(time, changes);
        self.art()
    }

    fn transitioning(&self) -> bool {
        query(self.id, &[Text("transitioning")]).unwrap()[0] != 0
    }

    fn made(&self) -> usize {
        self.page(|live| {
            let s = live.page.snapshot().unwrap();
            let elements = (0..s.session.instances().len()).filter_map(|at| s.layout.element(at));
            elements.filter(|&element| s.layout.layout.tree.n(element).kind == Kind::Image).count()
        })
    }
}

fn rows(count: i64, modifiers: &str, container: &str, meta: &str) -> Stage {
    let rows: Vec<_> = (0..count).collect();
    Stage::open(&format!(r#"{meta}
        state rows = {rows:?}
        ScrollView {{ {container} {{ for row in rows key row {{ Image("\(row)").frame(width: 40, height: 40){modifiers} }} }} }}.scrollIndicators(false).fillWidth().fillHeight().id("scroll")"#))
}

fn marked(row: &str, exit: &str) -> Stage {
    let rows: Vec<_> = (0..60).collect();
    Stage::open(&format!(r#"
        state on = false
        state rows = {rows:?}
        ScrollView {{ List(spacing: 0) {{ for row in rows key row {{ {row} {{ Image("\(row)").frame(width: 40, height: 40) if on {{ Image("mark").frame(width: 10, height: 10).transition("fade/1/linear|{exit}") }} }} }} }} }}.scrollIndicators(false).fillWidth().fillHeight().id("scroll")"#))
}

fn joined(parts: &[&[i64]], rest: std::ops::Range<i64>) -> Vec<Input<'static>> {
    numbers(parts.concat().into_iter().chain(rest))
}

fn names(pictures: &[Picture]) -> Vec<&str> {
    pictures.iter().map(|picture| picture.name.as_str()).collect()
}

fn sorted(pictures: &[Picture]) -> Vec<&str> {
    let mut names = names(pictures);
    names.sort_unstable();
    names
}

fn alphas(pictures: &[Picture]) -> Vec<f64> {
    pictures.iter().map(|picture| picture.alpha).collect()
}

fn named(pictures: &[Picture], wanted: &[&str]) -> Vec<Picture> {
    pictures.iter().filter(|picture| wanted.contains(&picture.name.as_str())).cloned().collect()
}

fn faded(pictures: &[Picture]) -> Vec<Picture> {
    pictures.iter().filter(|picture| picture.alpha != 1.).cloned().collect()
}

fn half_shown(pictures: &[Picture]) -> Vec<Picture> {
    pictures.iter().map(|picture| Picture { alpha: 0.5, ..picture.clone() }).collect()
}

fn in_view(pictures: &[Picture]) -> Vec<Picture> {
    pictures.iter().filter(|picture| (0. ..200.).contains(&picture.frame.y)).cloned().collect()
}

fn marks(pictures: &[Picture]) -> Vec<Picture> {
    in_view(&named(pictures, &["mark"]))
}

#[test]
fn a_leaving_view_stays_in_place_while_its_siblings_slide() {
    let mut stage = Stage::ready(r#"
        state on = true
        state level = 0
        VStack(alignment: .leading, spacing: 0) {
            Image("a").frame(width: 40, height: 40).zIndex(level)
            if on { Image("b").frame(width: 40, height: 40).transition("|fade/1/linear") }
            Image("c").frame(width: 40, height: 40)
        }.fillWidth().fillHeight()
    "#);
    let before = stage.art();
    stage.animate(ease(1.));
    stage.drawn(1., &[("on", Bool(false))]);
    let (during, end) = (stage.drawn(1.5, &[]), stage.drawn(3., &[]));
    assert_eq!((names(&during), names(&end)), (vec!["a", "b", "c"], vec!["a", "c"]));
    assert_eq!(during[1], half_shown(&before[1..2])[0]);
    let [from, shown, to] = [&before[2], &during[2], &end[1]].map(|picture| picture.frame.y);
    assert!(to < shown && shown < from);
    near(shown, from + (to - from) * eased(0.5));
}

#[test]
fn a_removed_row_fades_out_in_its_place_while_the_rows_below_close_the_gap() {
    let mut stage = rows(10, "", ROWS, "");
    let old = stage.drawn(0., &[]);
    assert_eq!(names(&old[..5]), ["0", "1", "2", "3", "4"]);
    stage.animate(ease(1.));
    assert_eq!(stage.drawn(1., &[("rows", List(&joined(&[&[0]], 2..10)))])[..5], old[..5]);
    let half = stage.drawn(1.5, &[]);
    assert_eq!(names(&half[..5]), ["0", "1", "2", "3", "4"]);
    assert_eq!(faded(&half), half_shown(&old[1..2]));
    assert!(half[2].frame.y > 40. && half[2].frame.y < 80.);
    let end = stage.drawn(2.1, &[]);
    assert_eq!(names(&end[..4]), ["0", "2", "3", "4"]);
    assert_eq!((end[1].alpha, end[1].frame), (1., old[1].frame));
    assert_eq!(stage.wake(), None);
}

#[test]
fn an_inserted_row_fades_in_while_the_rows_below_make_room() {
    let mut stage = rows(10, "", ROWS, "");
    let old = stage.drawn(0., &[]);
    stage.animate(ease(1.));
    assert_eq!(named(&stage.drawn(1., &[("rows", List(&joined(&[&[0, 99]], 1..10)))]), &["99"]), []);
    let half = stage.drawn(1.5, &[]);
    assert_eq!(names(&half[..4]), ["0", "99", "1", "2"]);
    assert_eq!(names(&faded(&half)), ["99"]);
    assert!(half[1].alpha > 0.);
    assert_eq!(half[1].frame, old[1].frame);
    assert!(half[2].frame.y > 40. && half[2].frame.y < 80.);
    let end = stage.drawn(2.1, &[]);
    assert_eq!((names(&end[..4]), faded(&end)), (vec!["0", "99", "1", "2"], vec![]));
    assert_eq!(stage.wake(), None);
}

#[test]
fn a_row_or_a_cell_plays_its_own_transition_without_an_animated_update() {
    for container in [ROWS, "LazyGrid(columns: 3, spacing: 10)"] {
        let mut stage = rows(9, FADES, container, "");
        let old = stage.drawn(0., &[]);
        stage.drawn(1., &[("rows", List(&joined(&[&[0, 99]], 2..9)))]);
        let half = faded(&stage.drawn(1.5, &[]));
        assert_eq!((alphas(&half), sorted(&half)), (vec![0.5; 2], vec!["1", "99"]), "{container}");
        assert!(half.iter().all(|picture| picture.frame == old[1].frame), "{container}");
        let end = stage.drawn(2.1, &[]);
        assert_eq!(names(&end), names(&old).into_iter().map(|name| if name == "1" { "99" } else { name }).collect::<Vec<_>>(), "{container}");
        assert_eq!(faded(&end), [], "{container}");
        assert_eq!(stage.wake(), None, "{container}");
    }
}

#[test]
fn the_default_animation_of_the_structure_fades_rows() {
    let mut stage = rows(10, "", ROWS, STRUCTURAL);
    stage.drawn(0., &[]);
    stage.drawn(1., &[("rows", List(&joined(&[&[0, 99]], 2..10)))]);
    assert_eq!(sorted(&faded(&stage.drawn(1.5, &[]))), ["1", "99"]);
    let end = stage.drawn(2.1, &[]);
    assert_eq!((names(&end[..3]), faded(&end)), (vec!["0", "99", "2"], vec![]));
    assert_eq!(stage.wake(), None);
}

#[test]
fn rows_that_scroll_into_sight_play_nothing() {
    for modifiers in ["", FADES] {
        let mut stage = rows(90, modifiers, ROWS, STRUCTURAL);
        assert_eq!(stage.drawn(0., &[])[0].name, "0");
        for (time, offset) in [(1., 40.), (2., 800.), (3., 1000.), (4., 0.), (5., 2400.)] {
            stage.scroll("scroll", offset);
            let drawn = stage.drawn(time, &[]);
            assert_eq!(faded(&drawn), []);
            assert!(names(&drawn).contains(&(offset / 40.).to_string().as_str()), "{offset}");
            assert!(!stage.transitioning(), "{offset}");
        }
    }
}

#[test]
fn rows_that_an_update_brings_into_sight_play_nothing() {
    let mut stage = rows(60, "", ROWS, STRUCTURAL);
    stage.drawn(0., &[]);
    stage.scroll("scroll", 800.);
    stage.drawn(1., &[]);
    stage.scroll("scroll", 0.);
    for drawn in [stage.drawn(2., &[("rows", List(&joined(&[&[99]], 22..60)))]), stage.drawn(2.5, &[])] {
        assert_eq!((names(&in_view(&drawn)), faded(&drawn)), (vec!["99", "22", "23", "24", "25"], vec![]));
    }
    assert_eq!(stage.drawn(4., &[])[0].name, "99");
    assert!(!stage.transitioning());
}

#[test]
fn the_first_rows_of_a_list_play_nothing_and_the_last_ones_fade_out() {
    let mut stage = rows(0, "", ROWS, "");
    stage.drawn(0., &[]);
    stage.animate(ease(1.));
    let old = stage.drawn(1., &[("rows", List(&numbers(0..3)))]);
    assert_eq!((names(&old), alphas(&old)), (vec!["0", "1", "2"], vec![1.; 3]));
    assert!(!stage.transitioning());
    stage.drawn(2.1, &[]);
    stage.animate(ease(1.));
    stage.drawn(3., &[("rows", List(&[]))]);
    assert_eq!(stage.drawn(3.5, &[]), half_shown(&old));
    assert_eq!(stage.drawn(4.1, &[]), []);
    assert_eq!(stage.wake(), None);
}

#[test]
fn rows_out_of_sight_play_nothing() {
    for new in [joined(&[&[0, 1, 2, 3, 4, 5]], 7..60), joined(&[&[0, 1, 2, 3, 4, 5, 99]], 6..60)] {
        let mut stage = rows(60, FADES, ROWS, "");
        stage.drawn(0., &[]);
        assert!(stage.made() > 6);
        let drawn = stage.drawn(1., &[("rows", List(&new))]);
        assert_eq!((names(&in_view(&drawn)), faded(&drawn)), (vec!["0", "1", "2", "3", "4"], vec![]));
        assert!(!stage.transitioning());
        assert_eq!(stage.wake(), None);
    }
}

#[test]
fn two_updates_before_a_frame_fade_out_the_rows_that_were_drawn() {
    let mut stage = rows(60, "", ROWS, "");
    stage.drawn(0., &[]);
    stage.scroll("scroll", 400.);
    let old = stage.drawn(1., &[]);
    for rows in [&[0, 1, 2, 3, 4, 5, 6, 9, 98, 10, 11, 97, 13][..], &[0, 1, 2, 3, 4, 5, 6, 9, 11, 13]] {
        stage.animate(ease(1.));
        stage.set("rows", List(&joined(&[rows], 14..60)));
        stage.place();
    }
    stage.drawn(2., &[]);
    let half = faded(&stage.drawn(2.5, &[]));
    assert_eq!(names(&half), ["10", "12"]);
    assert_eq!(half, half_shown(&named(&old, &["10", "12"])));
}

#[test]
fn a_removed_row_stays_on_the_screen_when_the_list_holds_the_rows_around_it() {
    for (modifiers, animated) in [("", true), (FADES, false)] {
        let mut stage = rows(60, modifiers, ROWS, "");
        stage.drawn(0., &[]);
        stage.scroll("scroll", 400.);
        let old = stage.drawn(1., &[]);
        if animated {
            stage.animate(ease(1.));
        }
        stage.drawn(2., &[("rows", List(&joined(&[&[0, 1, 2, 3, 4, 5, 6, 7, 9, 11]], 13..60)))]);
        assert_eq!(stage.offset("scroll"), 320.);
        let leaves = half_shown(&named(&old, &["10", "12"]));
        let half = stage.drawn(2.5, &[]);
        assert_eq!(names(&faded(&half)), ["10", "12"]);
        assert_eq!(faded(&half), leaves);
        assert_eq!(names(&named(&half, &["11"])), ["11"]);
        assert_eq!(named(&half, &["11"]), named(&old, &["11"]));
        stage.drawn(2.6, &[("rows", List(&joined(&[&[0, 1, 2, 3, 4, 97, 98, 5, 6, 7, 9, 11]], 13..60)))]);
        assert_eq!(stage.offset("scroll"), 400.);
        let later = faded(&stage.drawn(2.7, &[]));
        assert_eq!(half_shown(&later), leaves);
        assert_eq!(faded(&stage.drawn(3.1, &[])), []);
    }
}

#[test]
fn a_removed_row_stays_in_its_place_when_only_another_list_holds_its_rows() {
    let list = |name: &str| format!(r#"ScrollView {{ List(spacing: 0) {{ for row in rows key row {{ Image("\(row)").frame(width: 40, height: 40) }} }} }}.scrollIndicators(false).frame(width: 100, height: 200).id("{name}")"#);
    let all: Vec<_> = (0..60).collect();
    let mut stage = Stage::open(&format!("state rows = {all:?}\nHStack(spacing: 0) {{ {} {} }}", list("first"), list("other")));
    stage.drawn(0., &[]);
    stage.scroll("other", 400.);
    let old = stage.drawn(1., &[]);
    stage.animate(ease(1.));
    stage.drawn(2., &[("rows", List(&joined(&[&[0]], 2..60)))]);
    assert_eq!(stage.offset("other"), 360.);
    let left = named(&in_view(&old), &["1"]);
    assert_eq!(left, [Picture { name: "1".to_owned(), alpha: 1., frame: Frame { x: 0., y: 40., width: 100., height: 40. } }]);
    assert_eq!(faded(&stage.drawn(2.5, &[])), half_shown(&left));
}

#[test]
fn a_view_at_the_top_of_a_row_stays_on_the_screen_when_the_list_holds_its_rows() {
    let mut stage = marked("Group", "fade/1/linear");
    stage.drawn(0., &[("on", Bool(true))]);
    stage.scroll("scroll", 400.);
    let places = |pictures: &[Picture]| marks(pictures).iter().map(|mark| mark.frame.y.round()).collect::<Vec<_>>();
    let before = places(&stage.drawn(1., &[]));
    assert!(!before.is_empty());
    stage.drawn(2., &[("rows", List(&numbers(4..60))), ("on", Bool(false))]);
    assert!(stage.offset("scroll") < 400.);
    let half = stage.drawn(2.5, &[]);
    assert_eq!(alphas(&marks(&half)), vec![0.5; before.len()]);
    assert_eq!(places(&half), before);
}

#[test]
fn a_removed_row_of_a_list_in_a_row_keeps_its_place_in_that_row() {
    let groups: Vec<_> = (0..30).collect();
    let mut stage = Stage::open(&format!(r#"
        state groups = {groups:?}
        state rows = [0, 1, 2]
        ScrollView {{ List(spacing: 0) {{ for group in groups key group {{ VStack(spacing: 0) {{ List(spacing: 0) {{ for row in rows key row {{ Image("\(group)-\(row)").frame(width: 40, height: 40){FADES} }} }} }} }} }} }}.scrollIndicators(false).fillWidth().fillHeight().id("scroll")"#));
    stage.drawn(0., &[]);
    stage.scroll("scroll", 480.);
    stage.drawn(1., &[]);
    stage.drawn(2., &[("groups", List(&numbers(1..30))), ("rows", List(&numbers([0, 2])))]);
    assert!(stage.offset("scroll") < 480.);
    assert_eq!(named(&stage.drawn(2.5, &[]), &["4-1"])[0].alpha, 0.5);
    let places = stage.pictures();
    within(places["4-1"].y - places["4-0"].y, 40., 0.01);
}

#[test]
fn a_removed_row_stays_on_the_screen_when_its_list_moves_too() {
    let all: Vec<_> = (0..60).collect();
    for (modifiers, background, animated) in [("", "", true), (FADES, "", false), (FADES, ".background(.red)", false)] {
        let mut stage = Stage::open(&format!(r#"
            state on = true
            state above = [0, 1, 2]
            state rows = {all:?}
            ScrollView {{ VStack(spacing: 0) {{
                if on {{ Rect().frame(height: 40) }}
                List(spacing: 0) {{ for row in above key row {{ Rect().frame(height: 40) }} }}
                List(spacing: 0) {{ for row in rows key row {{ Image("\(row)").frame(width: 40, height: 40){modifiers} }} }}{background}
            }} }}.scrollIndicators(false).fillWidth().fillHeight().id("scroll")"#));
        stage.drawn(0., &[]);
        stage.scroll("scroll", 400.);
        let old = named(&stage.drawn(1., &[]), &["8"]);
        assert_eq!(old.len(), 1);
        if animated {
            stage.animate(ease(1.));
        }
        stage.set("rows", List(&joined(&[&[0, 1, 2, 3, 4, 5, 6, 7]], 9..60)));
        stage.drawn(2., &[("on", Bool(false))]);
        assert_eq!(stage.offset("scroll"), 360.);
        let removed = named(&stage.drawn(2.25, &[]), &["8"]);
        assert_eq!((removed.len(), removed[0].frame), (1, old[0].frame));
        stage.drawn(2.5, &[("above", List(&numbers([0, 2]))), ("rows", List(&joined(&[&[1, 2, 3, 4, 5, 6, 7]], 9..60)))]);
        assert_eq!(stage.offset("scroll"), 280.);
        assert_eq!(named(&stage.drawn(2.75, &[]), &["8"]), [Picture { alpha: 0.25, ..old[0].clone() }]);
        assert_eq!(named(&stage.drawn(3.1, &[]), &["8"]), []);
    }
}

#[test]
fn a_part_of_a_view_with_its_own_layer_stays_in_that_view() {
    let mut stage = Stage::open(&format!(r#"
        state on = true
        state rows = [0, 1, 2]
        ScrollView {{ VStack(spacing: 0) {{
            VStack(spacing: 0) {{ Image("next").frame(width: 40, height: 40) if on {{ Image("a").frame(width: 40, height: 40){FADES} }} }}.background(.red)
            List(spacing: 0) {{ for row in rows key row {{ Rect().frame(height: 40) }} }}
            List(spacing: 0) {{ for row in range(60) key row {{ Image("\(row)").frame(width: 40, height: 40) }} }}
        }} }}.scrollIndicators(false).fillWidth().fillHeight().id("scroll")"#));
    stage.drawn(0., &[]);
    stage.scroll("scroll", 50.);
    stage.drawn(1., &[]);
    stage.drawn(2., &[("rows", List(&numbers([0]))), ("on", Bool(false))]);
    stage.draw(2.5, &[]);
    let places = stage.pictures();
    assert_eq!(places["a"].y - places["next"].y, 40.);
}

#[test]
fn a_reused_row_does_not_fade_out_the_loop_of_its_old_row() {
    let all: Vec<_> = (0..90).collect();
    for modifiers in ["", FADES] {
        let mut stage = Stage::open(&format!(r#"{STRUCTURAL}
            state rows = {all:?}
            ScrollView {{ List(spacing: 0) {{ for row in rows key row {{ HStack(spacing: 0) {{ for part in range(row < 30 ? 3 : 1) key part {{ Image("\(row)-\(part)").frame(width: 40, height: 40){modifiers} }} }} }} }} }}.scrollIndicators(false).fillWidth().fillHeight().id("scroll")"#));
        stage.drawn(0., &[]);
        stage.scroll("scroll", 1600.);
        let drawn = stage.drawn(1., &[]);
        assert_eq!((names(&in_view(&drawn)), faded(&drawn)), (vec!["40-0", "41-0", "42-0", "43-0", "44-0"], vec![]));
        assert!(!stage.transitioning(), "{modifiers}");
        stage.drawn(1.1, &[]);
        stage.drawn(2., &[("rows", List(&numbers((0..41).chain([99]).chain(41..90))))]);
        assert_eq!(names(&faded(&stage.drawn(2.5, &[]))), ["99-0"], "{modifiers}");
    }
}

#[test]
fn a_part_inside_a_row_plays_after_many_rows_came_before_it() {
    let mut stage = marked("ZStack(alignment: .topLeading)", "fade/1/linear");
    stage.drawn(0., &[]);
    stage.scroll("scroll", 400.);
    stage.drawn(1., &[]);
    stage.drawn(2., &[("rows", List(&numbers((100..140).chain(0..60))))]);
    stage.drawn(3., &[("on", Bool(true))]);
    assert_eq!(alphas(&marks(&stage.drawn(3.5, &[]))), [0.5; 5]);
}

#[test]
fn a_removed_row_moves_with_its_list_when_a_view_comes_above_it() {
    let mut stage = Stage::open(r#"
        state on = false
        state rows = [0, 1, 2, 3, 4, 5, 6, 7, 8]
        ScrollView { VStack(spacing: 0) {
            if on { Rect().frame(height: 40) }
            List(spacing: 0) { for row in rows key row { Image("\(row)").frame(width: 40, height: 40) } }
        } }.scrollIndicators(false).fillWidth().fillHeight()"#);
    stage.drawn(0., &[]);
    stage.set("rows", List(&joined(&[&[0]], 2..9)));
    stage.animate(ease(1.));
    stage.drawn(1., &[("on", Bool(true))]);
    for time in [1.25, 1.5, 1.75] {
        stage.draw(time, &[]);
        let places = stage.pictures();
        assert!(places["0"].y > 0.);
        within(places["1"].y - places["0"].y, 40., 0.01);
    }
}

#[test]
fn a_removed_row_scrolls_with_its_list() {
    let mut stage = rows(60, "", ROWS, "");
    stage.drawn(0., &[]);
    let mut old = half_shown(&stage.drawn(1., &[])[3..4]);
    assert_eq!(names(&old), ["3"]);
    stage.animate(ease(1.));
    stage.drawn(2., &[("rows", List(&joined(&[&[0, 1, 2]], 4..60)))]);
    stage.scroll("scroll", 60.);
    old[0].frame.y -= 60.;
    assert_eq!(faded(&stage.drawn(2.5, &[])), old);
}

#[test]
fn a_part_inside_an_old_row_plays() {
    let mut stage = marked("ZStack(alignment: .topLeading)", "fade/1/linear");
    stage.drawn(0., &[]);
    for (start, offset) in [(1., 0.), (10., 800.)] {
        stage.scroll("scroll", offset);
        stage.drawn(start, &[]);
        stage.drawn(start + 1., &[("on", Bool(true))]);
        assert_eq!(alphas(&marks(&stage.drawn(start + 1.5, &[]))), [0.5; 5]);
        let shown = stage.drawn(start + 2.1, &[]);
        assert_eq!((alphas(&marks(&shown)), faded(&shown)), (vec![1.; 5], vec![]));
        stage.drawn(start + 3., &[("on", Bool(false))]);
        assert_eq!(alphas(&named(&stage.drawn(start + 3.5, &[]), &["mark"])), [0.5; 5]);
        assert_eq!(named(&stage.drawn(start + 4.1, &[]), &["mark"]), []);
        assert_eq!(stage.wake(), None);
    }
}

#[test]
fn a_new_view_at_the_top_of_an_old_row_shows_at_once_and_fades_out() {
    let mut stage = marked("Group", "fade/1/linear");
    stage.drawn(0., &[]);
    let shown = named(&stage.drawn(1., &[("on", Bool(true))]), &["mark"]);
    assert!(!shown.is_empty() && faded(&shown).is_empty());
    assert!(!stage.transitioning());
    stage.drawn(2., &[("on", Bool(false))]);
    let half = named(&stage.drawn(2.5, &[]), &["mark"]);
    assert!(!half.is_empty() && half.iter().all(|mark| mark.alpha == 0.5));
    assert_eq!(named(&stage.drawn(3.1, &[]), &["mark"]), []);
}

#[test]
fn a_reused_row_does_not_show_the_part_that_leaves_its_old_row() {
    let mut stage = marked("ZStack(alignment: .topLeading)", "fade/10/linear");
    stage.drawn(0., &[]);
    stage.drawn(1., &[("on", Bool(true))]);
    stage.drawn(3., &[]);
    stage.drawn(4., &[("on", Bool(false))]);
    assert!(!named(&stage.drawn(5., &[]), &["mark"]).is_empty());
    stage.scroll("scroll", 1600.);
    let drawn = stage.drawn(6., &[]);
    assert_eq!((named(&drawn, &["40"]).len(), named(&drawn, &["mark"])), (1, vec![]));
}

#[test]
fn preparing_a_row_outside_the_viewport_does_not_wake_its_page() {
    for view in [
        r##"Rect().fill("#008844").keyframes(opacity: [1, 0.2], duration: 1, repeat: true)"##,
        "InfiniteProgress(1, lineWidth: 1)",
    ] {
        let mut page = Stage::open(&format!(r##"
            state rows = range(40)
            ScrollView {{
                List(spacing: 0) {{
                    for i in rows key i {{
                        ZStack {{
                            Rect().fill("#333333").frame(width: 100, height: 20)
                            if i == 15 {{ {view}.frame(width: 8, height: 8) }}
                        }}.frame(width: 100, height: 20)
                    }}
                }}
            }}.frame(width: 100, height: 100).id("scroll")
        "##));
        page.size = [100.; 2];
        page.draw(0., &[]);
        let mut idle = Vec::new();
        for (i, y) in [180., 186., 190., 201., 201., 201., 210., 201., 201.].into_iter().enumerate() {
            if page.offset("scroll") != y {
                page.scroll("scroll", y);
            }
            let wake = page.draw((i + 1) as f64 / 90., &[]);
            assert_eq!(page.offset("scroll"), y);
            if y == 210. {
                assert!(wake.is_some(), "{view}");
            } else {
                idle.push(wake);
            }
        }
        assert!(!idle.windows(2).any(|pair| pair == [Some(0.), Some(0.)]), "{view}: {idle:?}");
        assert!(idle.iter().all(Option::is_none), "{view}: {idle:?}");
        page.time = 2.;
        assert_eq!(page.wake(), None);
        assert_eq!(page.draw(3., &[]), None);
    }
}

#[test]
fn a_fixed_offset_moves_the_entire_cycle_out_of_view() {
    let mut page = Stage::open(r##"
        state x = 500
        ZStack {
            Rect().fill("#008844").frame(width: 8, height: 8).offset(x: x)
                .keyframes(opacity: [1, 0.2], duration: 1, repeat: true)
        }.fillWidth().fillHeight()
    "##);
    for (i, x) in [500, 0, -500, 0].into_iter().enumerate() {
        let wake = page.draw(i as f64, &[("x", Input::Int(x))]);
        assert_eq!(wake.is_some(), x == 0);
    }
}
