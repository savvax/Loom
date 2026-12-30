#[test]
fn phone_lab() {
    use crate::desktop::stage::runtime_render::lab::{self, LAB};
    let _guard = exclusive();
    for (dark, fractional) in [(false, false), (true, false), (false, true), (true, true)] {
        for name in lab::SCENES {
            if fractional && !matches!(name, "list" | "chat" | "glass") {
                continue;
            }
            println!("running {name} dark={dark} fractional={fractional}");
            LAB.with_borrow_mut(|lab| lab.reset(name, dark));
            lab::install();
            let mut stand = Stand::of(if fractional { phone_frame } else { lab::frame }, 2.);
            let check = || LAB.with_borrow(|lab| assert_eq!(lab.failure, None, "{name}"));
            check();
            let mut at = 10.;
            let settle_lab = |stand: &mut Stand| {
                stand
                    .cx
                    .update_window(stand.window, |_, window, cx| settle(window, cx))
                    .unwrap();
            };
            LAB.with_borrow_mut(|lab| lab.prime(at));
            settle_lab(&mut stand);
            for _ in 0..5 {
                at += 1. / 90.;
                lab_tick(&mut stand, at);
            }
            check();
            let driven = dark && fractional;
            let duration = LAB.with_borrow_mut(|lab| {
                if driven { lab.drive_scroll(at).unwrap() } else { lab.begin(at) }
            });
            check();
            settle_lab(&mut stand);
            let before = stand.painted().1;
            let previous = stand.pixels();
            for n in 1..=if name == "idle" {
                450
            } else {
                (duration * 90.).ceil() as u32 + 4
            } {
                lab_tick(&mut stand, at + f64::from(n) / 90.);
                check();
                if n == if name == "idle" { 450 } else { 18 } {
                    let pixels = stand.pixels();
                    assert_eq!(previous == pixels, name == "idle", "{name}");
                    if !fractional && let Ok(dir) = std::env::var("LAB_SHOTS") {
                        std::fs::write(format!("{dir}/{name}-{dark}.rgba"), &pixels).unwrap();
                    }
                }
            }
            if name == "folders" {
                let placements = LAB.with_borrow(|lab| lab.placements);
                assert!((1..=2).contains(&placements), "{name} required {placements} placements");
                assert_ne!(previous, stand.pixels());
            }
            if name == "tabs" {
                let placements = LAB.with_borrow(|lab| lab.placements);
                assert!(placements <= 3, "{name} required {placements} placements");
            }
            if name == "swipe" {
                LAB.with_borrow(|lab| {
                    assert!(lab.distance > 120.);
                    assert!(lab.placements <= 3, "swipe required {} placements", lab.placements);
                });
            }
            if matches!(name, "push" | "back" | "modal" | "menu") {
                let placements = LAB.with_borrow(|lab| lab.placements);
                assert!(placements <= 2, "{name} required {placements} placements");
            }
            let frames = stand.painted().1 - before;
            println!(
                "{name} in {duration:.3}s, {frames} frames, {:.2} points",
                LAB.with_borrow(|lab| lab.distance)
            );
            if LAB.with_borrow(|lab| lab.flings()) {
                assert!(frames >= 145);
                assert_eq!(LAB.with_borrow(|lab| lab.placements >= 145), driven);
            }
            if name == "idle" {
                assert_eq!(frames, 0);
            } else {
                assert!(frames > 15);
            }
            if LAB.with_borrow(|lab| lab.flings()) {
                assert!(LAB.with_borrow(|lab| lab.distance) > 2500.);
            }
        }
    }
}

fn lab_tick(stand: &mut Stand, time: f64) {
    let before = TEST_TIME.replace(Some(time)).unwrap();
    stand.cx.advance_clock(Duration::from_secs_f64(time - before));
    stand.cx.run_until_parked();
    stand.tick(RequestFrameOptions {
        bypass_inactive_throttling: true,
        ..Default::default()
    });
}

extern "C" fn phone_frame(w: f32, h: f32, _: f32, now: f64) {
    crate::desktop::stage::runtime_render::lab::frame(w, h, 1.875, now);
}
