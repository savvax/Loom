use crate::{
    desktop_input::{Screen, at},
    pointer::surface,
};
use loom_runtime::{controls::batch::Input as Touch, model::Frame};

const CHART: &str = r##"Chart(type: .line, series: [["id": "y", "name": "Joined", "color": "#34C759", "values": [1.0, 2.0, 3.0]]], x: [1704067200.0, 1704153600.0, 1704240000.0]).frame(width: 200, height: 200)"##;

fn shows_values(view: &Screen) -> bool {
    let shown = view.page.snapshot().unwrap();
    let element = view.element("chart");
    let bounds = Frame { x: 0., y: 0., width: 200., height: 200. };
    shown.display.drawing().unwrap().commands.iter().filter(|command| command.element == element).any(|command| {
        let chart = command.chart(shown.session, shown.layout).unwrap();
        chart.is_some_and(|chart| chart.stroke_chart(bounds, 1., false).unwrap().unwrap().overlay.is_some())
    })
}

#[test]
fn a_chart_shows_its_values_also_when_it_is_disabled_or_below_a_control() {
    for (modifiers, above, shows) in [
        ("", "", true),
        (".disabled(true)", "", true),
        (".busy(true)", "", false),
        ("", "Text(\"Label\").frame(width: 200, height: 100)", true),
        ("", "Rect().frame(width: 200, height: 100).onTap { }", true),
        (".disabled(true)", "Segments(titles: [\"a\", \"b\"], selected: 0).frame(width: 200, height: 100)", true),
    ] {
        let source = format!("ZStack(alignment: .topLeading) {{ {CHART}{modifiers}.id(\"chart\"); {above} }}");
        let mut view = Screen::open(&source, surface(200., 200.));
        assert!(!shows_values(&view));
        for y in [150., 50.] {
            view.changes_after(Touch::Hover { point: at(60., y), leave_local: None, content_changed: false });
            assert_eq!(shows_values(&view), shows, "{modifiers} {above} {y}");
        }
        view.changes_after(Touch::Leave);
        assert!(!shows_values(&view), "{modifiers} {above}");
    }
}
