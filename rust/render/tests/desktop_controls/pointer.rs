use crate::desktop_input::{Host, Screen, at};
use loom_runtime::{
    access::{AccessNode, Told},
    controls::{Point, actions::Tap, batch::{Change, Input as Touch, TimedInput}},
    layout::box_model::Size,
    model::Frame,
    page::{AccessAction, Surface},
    session::Input,
};

const SLOP: f64 = 3.;

fn hover(point: Point) -> Touch<'static> {
    Touch::Hover { point, leave_local: None, content_changed: false }
}

pub fn surface(width: f64, height: f64) -> Surface {
    Surface { viewport: Size { width, height }, accessibility: true, flat_glass: true, renders_frames: true, ..Surface::default() }
}

impl Screen {
    pub fn changes_after(&mut self, event: Touch<'_>) -> Vec<Change> {
        self.surface.now = self.now;
        let input = TimedInput { time: self.now, event };
        let tap = |_, local: Option<Point>, _| Tap { local: local.unwrap_or_default(), ..Tap::default() };
        let (_, changes) = self.page.step_inputs(&[], &[input], self.surface, &mut Host, tap).unwrap();
        let changes = changes.to_vec();
        self.hear();
        changes
    }

    pub fn down(&mut self, x: f64, y: f64) {
        self.down_again(x, y, 1);
    }

    pub fn down_again(&mut self, x: f64, y: f64, clicks: u32) {
        self.move_to(x, y);
        self.press_here(x, y, clicks);
    }

    pub fn press_here(&mut self, x: f64, y: f64, clicks: u32) {
        let point = at(x, y);
        self.input(&[
            Touch::DragBegin { point },
            Touch::PressHandlerBegin { point, replacing: true },
            Touch::ClickPress { point, clicks },
        ]);
    }

    pub fn move_to(&mut self, x: f64, y: f64) {
        self.input(&[hover(at(x, y))]);
    }

    pub fn look_again(&mut self, x: f64, y: f64) {
        self.page.set_keeps_hovered(true);
        self.input(&[Touch::Hover { point: at(x, y), leave_local: None, content_changed: true }]);
    }

    pub fn exit(&mut self) {
        self.input(&[Touch::LeaveLook, Touch::HoverAction { point: None, slide: None }]);
    }

    pub fn hold_until(&mut self, x: f64, y: f64, time: f64) {
        self.frame_at(time);
        self.input(&[Touch::CheckHold { point: at(x, y), window_hit: true, shown: true }]);
    }

    pub fn right_click(&mut self, x: f64, y: f64) {
        self.input(&[Touch::ContextMenu { point: at(x, y), segments: None }]);
    }

    pub fn drag_to(&mut self, x: f64, y: f64) {
        let point = at(x, y);
        self.input(&[
            Touch::DragMove { point, threshold: SLOP, modifiers: 0 },
            Touch::MovePress { point, threshold: SLOP },
            hover(point),
        ]);
    }

    pub fn up(&mut self, x: f64, y: f64) {
        self.up_again(x, y, 1);
    }

    pub fn up_again(&mut self, x: f64, y: f64, clicks: u32) {
        let point = at(x, y);
        self.input(&[
            Touch::PressHandlerEnd { point: Some(point) },
            Touch::DoubleTap { point, clicks },
            Touch::DragEnd { point, threshold: SLOP, modifiers: 0 },
            Touch::Release { point, window_local: None, cancelled: false },
        ]);
    }

    pub fn click(&mut self, x: f64, y: f64) {
        self.click_again(x, y, 1);
    }

    pub fn click_again(&mut self, x: f64, y: f64, clicks: u32) {
        self.down_again(x, y, clicks);
        self.up_again(x, y, clicks);
    }

    pub fn tab(&mut self) {
        self.input(&[Touch::Traverse { forward: true }]);
    }

    pub fn key(&mut self, name: &str) -> bool {
        self.input(&[Touch::Key(name)])
    }

    pub fn escape(&mut self) {
        self.input(&[Touch::CancelPress]);
    }

    pub fn spoken(&self) -> &AccessNode {
        let shown = self.page.snapshot().unwrap();
        shown.access.first().unwrap()
    }

    pub fn perform(&mut self, action: AccessAction) -> bool {
        let nodes = self.page.spoken_nodes(&Host).unwrap();
        let done = self.page.act_on_told(nodes, 0, action, self.now, &mut Host).unwrap();
        if done {
            self.hear();
        }
        done
    }

    pub fn told(&mut self) -> Told {
        let area = Frame { width: self.surface.viewport.width, height: self.surface.viewport.height, ..Frame::default() };
        self.page.told(&Host, area, &mut Host).unwrap().unwrap().remove(0)
    }

    pub fn set_at(&mut self, time: f64, name: &str, value: Input<'_>) {
        self.now = time;
        self.surface.now = time;
        self.set(name, value);
    }

    pub fn wakes(&self) -> bool {
        self.page.snapshot().unwrap().moves_on
    }
}

#[test]
fn a_look_tells_that_the_hovered_view_is_gone() {
    let source = r#"state change = 0
        VStack(spacing: 0) {
            if change == 1 { Rect().frame(width: 100, height: 40) }
            if change != 2 {
                Rect().frame(width: 100, height: 40).onHover { emit("hover", hovering) }.hidden(change == 3).disabled(change == 4)
            }
            Spacer()
        }.frame(width: 100, height: 100).hidden(change == 5)"#;
    let point = at(50., 20.);
    for (change, is_gone) in [(1, false), (2, true), (3, true), (4, true), (5, true)] {
        let mut screen = Screen::open(source, surface(100., 100.));
        screen.page.set_keeps_hovered(true);
        screen.input(&[hover(point)]);
        assert!(!screen.page.pointer_look(point).unwrap().0.left);
        screen.set("change", Input::Int(change));
        screen.frame();
        let look = screen.page.pointer_look(point).unwrap().0;
        assert_eq!([look.changed, look.left], [true, is_gone], "{change}");
        screen.input(&[Touch::Hover { point, leave_local: None, content_changed: true }]);
        assert!(!screen.page.pointer_look(point).unwrap().0.left);
        assert_eq!(screen.take(), ["hover true", "hover false"], "{change}");
    }
}
