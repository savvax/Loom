pub(in crate::desktop) fn prime(at: Point<Pixels>) {
    interrupt();
    super::begin(at, true);
}

pub(in crate::desktop) fn fling(at: Point<Pixels>, time: f64) -> Option<f64> {
    let release = launch(at, 4400., 0., time, FlingCurve::Android)?;
    let seconds = release.0.motion.end_time() - time;
    INPUT.with_borrow_mut(|input| input.release = Some(release));
    released(at).then_some(seconds)
}

pub(in crate::desktop) fn stop_lab() {
    interrupt();
}

pub(in crate::desktop) fn lab_swipe(window: &mut Window, cx: &mut App) -> bool {
    use crate::desktop::stage::runtime_render::lab::LAB;
    let at = super::super::frame_time(cx);
    let Some(dx) = LAB.with_borrow_mut(|lab| lab.drag_delta(at)) else { return false };
    if !super::super::drag_page(dx, window, cx) {
        LAB.with_borrow_mut(|lab| lab.failure = Some("swipe was not retained".into()));
        return false;
    }
    super::super::loom_host_link(0.);
    super::super::settle(window, cx);
    true
}
