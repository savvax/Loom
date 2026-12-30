use gpui::{Pixels, Point};
use loom_bridge::{Fling, Point as MotionPoint};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Momentum {
    #[default]
    Fingers,
    Waits(f64),
    Moves(f64),
    Dropped(f64),
}

impl Momentum {
    const GAP: f64 = 0.25;

    pub fn lifted(taken: bool, time: f64) -> Self {
        if taken { Self::Dropped(time) } else { Self::Waits(time) }
    }

    pub fn continues(self, time: f64) -> bool {
        match self {
            Self::Fingers => false,
            Self::Waits(last) | Self::Moves(last) | Self::Dropped(last) => (0. ..=Self::GAP).contains(&(time - last)),
        }
    }

    pub fn next(self, is_zero: bool, time: f64, step: impl FnOnce() -> bool) -> Self {
        match self {
            Self::Fingers => self,
            Self::Dropped(_) => Self::Dropped(time),
            Self::Waits(_) if is_zero => Self::Waits(time),
            Self::Waits(_) | Self::Moves(_) => {
                if step() && !is_zero { Self::Moves(time) } else { Self::Dropped(time) }
            }
        }
    }
}

#[derive(Clone, Default)]
pub struct TrackpadFling {
    fling: Fling,
    at: Point<Pixels>,
    generation: u64,
}

impl TrackpadFling {
    pub fn track(&mut self, at: Point<Pixels>, dx: f32, dy: f32, time: f64) -> Option<Point<Pixels>> {
        let ended = self.stop(true);
        self.at = at;
        self.fling.track(MotionPoint { x: f64::from(dx), y: f64::from(dy) }, time);
        ended
    }

    pub fn velocity(&self, time: f64) -> MotionPoint {
        let v = self.fling.velocity(time);
        MotionPoint { x: -v.x, y: -v.y }
    }

    pub fn lift(&mut self, time: f64, scale: f64) -> Option<u64> {
        self.fling.start(time, scale);
        if !self.fling.moving() {
            return None;
        }
        self.generation = self.generation.wrapping_add(1);
        Some(self.generation)
    }

    pub fn step(&mut self, generation: u64, time: f64) -> Option<(Point<Pixels>, MotionPoint, bool)> {
        if self.generation != generation || !self.fling.moving() {
            return None;
        }
        let delta = self.fling.step(time)?;
        Some((self.at, delta, self.fling.moving()))
    }

    pub fn stop(&mut self, keeping_samples: bool) -> Option<Point<Pixels>> {
        let moving = self.fling.moving();
        if moving || !keeping_samples {
            self.generation = self.generation.wrapping_add(1);
            self.fling.stop();
        }
        moving.then_some(self.at)
    }
}
