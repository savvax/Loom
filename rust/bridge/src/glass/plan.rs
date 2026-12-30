use loom_glass::{
    Capture, CaptureFormat, Inputs, Numbers, Point, PyramidPlan, Rect, Scene, ShapeTransform, Size,
};

#[repr(C)]
pub struct Request {
    pub frame: Rect,
    pub shape: Rect,
    pub canvas: Size,
    pub scale: f64,
    pub backdrop: f64,
    pub margin: f64,
    pub apron: f64,
    pub reach: f64,
    pub outset: f64,
    pub no_base: i64,
    pub y_up: bool,
    pub stretch: bool,
}

pub fn union(frames: &[f64]) -> Rect {
    Scene::union(
        frames
            .chunks_exact(4)
            .map(|r| Rect::new(r[0], r[1], r[2], r[3])),
    )
}

pub fn inputs(numbers: &[f64], low: u64, high: u64) -> Inputs {
    Inputs {
        numbers: Numbers::from_packed(numbers, [low, high]).unwrap_or_default(),
        ..Inputs::default()
    }
}

impl Request {
    pub fn plan(self, inputs: Inputs, format: &str) -> PyramidPlan {
        let mut scene = Scene::new("", self.margin, Vec::new(), inputs);
        scene.canvas = self.canvas;
        scene.scale = self.scale;
        scene.backdrop_scale = self.backdrop;
        scene.shape_transform = Some(ShapeTransform {
            origin: Point::new(self.shape.x, self.shape.y),
            scale: Size::new(self.shape.width, self.shape.height),
        });
        let opts = &mut scene.render_options;
        opts.pyramid_y_up = self.y_up;
        opts.pyramid_covers_stretch = self.stretch;
        opts.pyramid_apron_k = self.apron;
        opts.pyramid_reach = self.reach;
        opts.pyramid_extra_outset = self.outset;
        opts.pyramid_no_base_mip = self.no_base;
        opts.pyramid_capture_format = CaptureFormat::parse(format);
        PyramidPlan::for_frame(&scene, self.frame)
    }
}

#[repr(C)]
#[derive(Default)]
pub struct Pixels {
    x: i64,
    y: i64,
}

impl From<[i64; 2]> for Pixels {
    fn from([x, y]: [i64; 2]) -> Self { Self { x, y } }
}

#[repr(C)]
#[derive(Default)]
pub struct Derived {
    capture: Capture,
    skips_pyramid: bool,
    capture_lossy_by_rule: bool,
    pyramid_lossy_by_rule: bool,
    tex_coord_base: Pixels,
    cap_origin_canvas: Pixels,
    stored_size: Pixels,
}

impl From<&PyramidPlan> for Derived {
    fn from(plan: &PyramidPlan) -> Self {
        Self {
            capture: plan.geometry(),
            skips_pyramid: plan.skips_pyramid(),
            capture_lossy_by_rule: plan.capture_lossy_by_rule(),
            pyramid_lossy_by_rule: plan.pyramid_lossy_by_rule(),
            tex_coord_base: plan.tex_coord_base().into(),
            cap_origin_canvas: plan.cap_origin_canvas().into(),
            stored_size: plan.stored_size().into(),
        }
    }
}
