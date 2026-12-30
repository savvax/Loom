use crate::number::{max, min};
use crate::{Point, Size};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DirectionalSlide {
    direction: Point,
    pub fades: bool,
}

impl DirectionalSlide {
    pub fn named(name: &str) -> Option<Self> {
        let base = name.strip_suffix("Fade");
        let (x, y) = match base.unwrap_or(name) {
            "slideRight" => (1., 0.),
            "slideLeft" => (-1., 0.),
            "slideBottom" => (0., 1.),
            "slideTop" => (0., -1.),
            _ => return None,
        };
        Some(Self { direction: Point { x, y }, fades: base.is_some() })
    }

    pub fn offset(self, distance: Option<f64>, size: Size, flipped: bool) -> Point {
        let along = if self.direction.x != 0. { size.width } else { size.height };
        let length = min(100_000., max(0., distance.unwrap_or(along)));
        Point { x: self.direction.x * length, y: self.direction.y * length * if flipped { 1. } else { -1. } }
    }
}
