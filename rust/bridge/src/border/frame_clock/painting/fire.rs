use crate::border::{Number, guard, lend, lend_written};
use crate::{LoomBridgeAnswer, REFUSED_ANSWER};
use loom_motion::FireTimerEvents;
use loom_runtime::display::{FireTimerMarks, FireTimerMotion, FireTimerStyle};
use loom_runtime::model::Frame;
use std::sync::{Mutex, PoisonError};

#[repr(C)]
#[derive(Clone, Copy)]
struct Look {
    width: f64,
    height: f64,
    deadline: f64,
    timeout: f64,
    line: f64,
    disc: f64,
    wall: f64,
    time: f64,
    density: f64,
    seed: u64,
    paused: bool,
    sparks: bool,
    events: bool,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Color {
    channels: [f64; 4],
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Mark {
    x: f64,
    y: f64,
    size: f64,
    radius: f64,
    from: f64,
    to: f64,
    stroke: f64,
    color: Color,
}

numbers!(Color Mark);

#[repr(C)]
struct Drawing {
    timer: LoomBridgeAnswer,
    marks: usize,
    wait: f64,
    due: f64,
    half: bool,
    timeout: bool,
}

impl Drawing {
    fn empty(timer: LoomBridgeAnswer) -> Self {
        Self { timer, marks: 0, wait: f64::INFINITY, due: f64::INFINITY, half: false, timeout: false }
    }
}

struct Listed<'a> {
    marks: &'a mut [Mark],
    drawing: Drawing,
}

impl Listed<'_> {
    fn put(&mut self, mark: Mark) {
        if let Some(slot) = self.marks.get_mut(self.drawing.marks) {
            *slot = mark;
            self.drawing.marks += 1;
        }
    }
}

impl FireTimerMarks for Listed<'_> {
    fn circle(&mut self, frame: Frame, channels: [f64; 4]) {
        let color = Color { channels };
        self.put(Mark { x: frame.x, y: frame.y, size: frame.width, color, ..Mark::default() });
    }

    fn arc(&mut self, ring: Frame, radius: f64, from: f64, to: f64, stroke: f64, channels: [f64; 4]) {
        let (x, y) = (ring.x + ring.width / 2., ring.y + ring.height / 2.);
        self.put(Mark { x, y, radius, from, to, stroke, color: Color { channels }, size: 0. });
    }

    fn events(&mut self, events: FireTimerEvents) {
        (self.drawing.half, self.drawing.timeout) = (events.half, events.timeout);
    }

    fn again(&mut self, seconds: f64) {
        self.drawing.wait = self.drawing.wait.min(seconds);
    }

    fn due(&mut self, seconds: f64) {
        self.drawing.due = seconds;
    }
}

fn draw(timer: u64, look: Look, colors: &[Color], marks: &mut [Mark]) -> Drawing {
    let (id, made) = if timer == 0 {
        let made = crate::keep(|_| 0, || Some(Mutex::new(FireTimerMotion::seeded(look.seed))));
        (made.id, made)
    } else {
        (timer, REFUSED_ANSWER)
    };
    let drawing = Drawing::empty(made);
    let Some(motion) = crate::find::<Mutex<FireTimerMotion>>(id) else { return drawing };
    let mut motion = motion.lock().unwrap_or_else(PoisonError::into_inner);
    let colors: Vec<[f64; 4]> = colors.iter().map(|color| color.channels).collect();
    let fallback = colors.first().copied().unwrap_or_default();
    let style = FireTimerStyle::new(
        look.deadline,
        look.timeout,
        look.paused,
        look.sparks,
        look.events,
        Some(look.line),
        look.disc,
        colors,
    );
    let frame = Frame { x: 0., y: 0., width: look.width, height: look.height };
    let mut listed = Listed { marks, drawing };
    style.mark(&mut motion, true, frame, look.time, look.wall, look.density, fallback, &mut listed);
    listed.drawing
}

control_calls! {
    fn loom_fire_draw(timer:u64,look:Look,colors:*const Color,count:usize,marks:*mut Mark,capacity:usize) -> Drawing = Drawing::empty(REFUSED_ANSWER),
        lend(colors, count, |colors| lend_written(marks, capacity, |marks|
            draw(timer, look, colors.unwrap_or_default(), marks.unwrap_or_default())));
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f64 = 1. / 60.;

    struct Picture {
        timer: u64,
        look: Look,
        marks: Vec<Mark>,
    }

    impl Picture {
        fn new(look: Look) -> Self {
            Self { timer: 0, look, marks: vec![Mark::default(); 130] }
        }

        fn draw(&mut self, wall: f64, paused: bool) -> Drawing {
            (self.look.wall, self.look.time, self.look.paused) = (wall, wall - 1000., paused);
            let blue = [Color { channels: [0., 0., 1., 1.] }];
            let drawing = draw(self.timer, self.look, &blue, &mut self.marks);
            if self.timer == 0 {
                self.timer = drawing.timer.id;
            }
            drawing
        }

        fn arc(&self, drawing: &Drawing) -> Option<f64> {
            self.marks[..drawing.marks].iter().find(|mark| mark.stroke > 0.).map(|mark| mark.from)
        }
    }

    impl Drop for Picture {
        fn drop(&mut self) {
            crate::loom_bridge_free(self.timer);
        }
    }

    fn look() -> Look {
        Look {
            width: 50.,
            height: 50.,
            deadline: 1010.,
            timeout: 20.,
            line: 2.,
            disc: 36.,
            wall: 0.,
            time: 0.,
            density: 2.,
            seed: 0,
            paused: false,
            sparks: false,
            events: true,
        }
    }

    #[test]
    fn a_picture_of_a_timer_keeps_its_pause_and_reports_each_event_once() {
        let mut picture = Picture::new(look());
        let first = picture.draw(1000., false);
        assert!(picture.timer != 0 && crate::is_kept(picture.timer));
        assert_eq!((first.half, first.timeout), (true, false));
        assert_eq!((picture.marks[0].size, picture.marks[0].stroke), (36., 0.));
        assert_eq!(picture.arc(&first), Some(loom_motion::fire_angle(0.5)));
        let held = picture.draw(1002., true);
        let later = picture.draw(1008., true);
        assert_eq!((held.half, later.half, later.timeout), (false, false, false));
        assert_eq!(picture.arc(&later), Some(loom_motion::fire_angle(0.4)));
        assert_eq!(later.wait, f64::INFINITY);
        assert_eq!(later.due, f64::INFINITY);
        let resumed = picture.draw(1012., false);
        assert_eq!(picture.arc(&resumed), Some(loom_motion::fire_angle(0.4)));
        assert_eq!((resumed.wait, resumed.due), (FRAME, 8.));
        let over = picture.draw(1020., false);
        assert_eq!((over.half, over.timeout), (false, true));
        let rest = picture.draw(1021., false);
        assert_eq!((rest.half, rest.timeout, rest.wait, rest.due, rest.marks), (false, false, f64::INFINITY, f64::INFINITY, 1));
        let timer = picture.timer;
        drop(picture);
        assert!(!crate::is_kept(timer));
    }

    #[test]
    fn a_picture_without_events_leaves_them_for_the_page() {
        let mut picture = Picture::new(Look { events: false, ..look() });
        let drawing = picture.draw(1020., false);
        assert_eq!((drawing.half, drawing.timeout, drawing.due), (false, false, f64::INFINITY));
        picture.look.events = true;
        let asked = picture.draw(1020., false);
        assert_eq!((asked.half, asked.timeout), (true, true));
    }

    #[test]
    fn timers_with_their_own_seeds_throw_their_own_sparks() {
        let sparks = |seed| {
            let mut picture = Picture::new(Look { seed, sparks: true, ..look() });
            picture.draw(1001., false);
            let drawing = picture.draw(1001.1, false);
            picture.marks[2..drawing.marks].iter().map(|mark| (mark.x, mark.y)).collect::<Vec<_>>()
        };
        assert!(!sparks(0).is_empty());
        assert_eq!(sparks(0), sparks(0));
        assert_ne!(sparks(0), sparks(7));
    }

    #[test]
    fn a_picture_writes_no_more_marks_than_it_has_room_for() {
        let mut picture = Picture::new(look());
        picture.marks.truncate(3);
        let drawing = picture.draw(1002., false);
        assert_eq!(drawing.marks, 3);
        let mut whole = Picture::new(look());
        let all = whole.draw(1002., false);
        assert!(all.marks > 3 && all.marks < 130);
        assert!(whole.marks[2..all.marks].iter().all(|spark| spark.size == loom_motion::spark_diameter(2.)));
    }
}
