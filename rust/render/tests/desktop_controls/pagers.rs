use crate::{
    desktop_input::{Host, Screen},
    pointer::surface,
};
use loom_runtime::{
    model::Value,
    page::{Scroll, Surface},
};

#[test]
fn a_pager_rests_on_its_selected_page_and_follows_the_finger() {
    let open = |page: usize, pages: usize, width: f64, right_to_left: bool| {
        let source = format!(
            "state page = {page}\nPager(selection: $page) {{ for i in range({pages}) key i {{ Rect().id(\"page\\(i)\") }} }}.padding(h: 10).id(\"pager\")"
        );
        Screen::open(
            &source,
            Surface {
                right_to_left,
                ..surface(width, 100.)
            },
        )
    };
    for (width, expected) in [(220., 200.), (20., 0.), (12., 0.)] {
        assert_eq!(open(0, 3, width, false).area("page0").width, expected);
    }
    let shift = |screen: &Screen| {
        let layout = screen.page.snapshot().unwrap().layout;
        layout
            .layout
            .tree
            .scroll(screen.element("pager"))
            .map_or(0., |state| state.pager_offset)
    };
    for right_to_left in [false, true] {
        for page in 0..3 {
            let screen = open(page, 3, 220., right_to_left);
            let slot = if right_to_left { 2 - page } else { page };
            assert_eq!(
                (screen.offset("pager").x, shift(&screen)),
                (slot as f64 * 200., 0.)
            );
        }
        let empty = open(2, 0, 220., right_to_left);
        assert_eq!((empty.offset("pager").x, shift(&empty)), (0., 0.));
        for offset in [-200., -70.5, 0., 35., 200., 60., -60.] {
            let mut screen = open(1, 3, 220., right_to_left);
            let finger = if right_to_left { -offset } else { offset };
            let instance = screen.page.named_instance("pager").unwrap();
            screen
                .page
                .step(
                    &[],
                    &[Scroll {
                        instance,
                        distance: -finger,
                    }],
                    screen.surface,
                    &mut Host,
                )
                .unwrap();
            assert_eq!(
                (screen.offset("pager").x, shift(&screen)),
                (200. - finger, offset),
                "{right_to_left}"
            );
            assert_eq!(screen.value("page"), Value::Int(1));
        }
    }
}
