use super::{frame, idle, panes, window};
use gpui::{App, DispatchPhase, LongPressEvent, Pixels, Point, TouchDragEvent, TouchPhase, Window};
use safer_ffi::prelude::*;
use std::cell::Cell;

type Hook = extern "C" fn(u32, f32, f32) -> bool;

const DOWN: u32 = 0;
const HELD: u32 = 1;
const MOVED: u32 = 2;
const UP: u32 = 3;
const CANCELLED: u32 = 4;

thread_local! {
    static HOOK: Cell<Option<Hook>> = const { Cell::new(None) };
}

fn tell(start: u32, phase: TouchPhase, position: Point<Pixels>, window: &mut Window, cx: &mut App) {
    idle::received();
    let Some(hook) = HOOK.get() else { return };
    panes::enter(window);
    if phase == TouchPhase::Started {
        window::contact::finish();
        window::stop_fling(true);
    }
    let kind = match phase {
        TouchPhase::Started if frame::covers(position, window, cx) => return,
        TouchPhase::Started => start,
        TouchPhase::Moved => MOVED,
        TouchPhase::Ended => UP,
        TouchPhase::Cancelled => CANCELLED,
    };
    if hook(kind, position.x.into(), position.y.into()) {
        window.prevent_default();
    }
    window::settle(window, cx);
}

pub fn listen(window: &mut Window) {
    window.on_mouse_event(|e: &TouchDragEvent, phase: DispatchPhase, window, cx| {
        if phase.bubble() {
            panes::enter(window);
            if window::contact::drag_sheet(e, window, cx) { return; }
            if !window::contact::flight::catch(e, window, cx) { tell(DOWN, e.phase, e.position, window, cx); }
        }
    });
    window.on_mouse_event(|e: &LongPressEvent, phase: DispatchPhase, window, cx| {
        if phase.bubble() {
            tell(HELD, e.phase, e.position, window, cx);
        }
    });
}

#[ffi_export]
pub fn loom_host_on_finger(change: extern "C" fn(u32, f32, f32) -> bool) {
    HOOK.set(Some(change));
}
