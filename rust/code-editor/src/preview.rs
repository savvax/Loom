pub use crate::Size;

/// `CGRect`. A negative size reads as the rectangle on the other side of the origin, as in Core Graphics.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Rect { x, y, width, height }
    }
    pub fn of_size(size: Size) -> Self {
        Rect::new(0.0, 0.0, size.width, size.height)
    }
    pub fn min_x(&self) -> f64 {
        self.x.min(self.x + self.width)
    }
    pub fn min_y(&self) -> f64 {
        self.y.min(self.y + self.height)
    }
    pub fn max_x(&self) -> f64 {
        self.x.max(self.x + self.width)
    }
    pub fn max_y(&self) -> f64 {
        self.y.max(self.y + self.height)
    }
    /// `CGRect.width`: never negative.
    pub fn standard_width(&self) -> f64 {
        self.width.abs()
    }
    /// `CGRect.height`: never negative.
    pub fn standard_height(&self) -> f64 {
        self.height.abs()
    }
    pub fn size(&self) -> Size {
        Size::new(self.standard_width(), self.standard_height())
    }
    /// `CGRect.contains(_:)`: the other rectangle lies inside, edges included.
    pub fn contains(&self, other: &Rect) -> bool {
        other.min_x() >= self.min_x()
            && other.max_x() <= self.max_x()
            && other.min_y() >= self.min_y()
            && other.max_y() <= self.max_y()
    }
    /// `CGRect.intersects(_:)`: the rectangles share an area, rectangles that only touch do not.
    pub fn intersects(&self, other: &Rect) -> bool {
        self.min_x() < other.max_x()
            && other.min_x() < self.max_x()
            && self.min_y() < other.max_y()
            && other.min_y() < self.max_y()
    }
}
