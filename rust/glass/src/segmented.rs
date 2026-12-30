use crate::builder::{Builder, Glass, Mask, Parts, pad};
use crate::control_scenes;
use crate::displacement::Displacement;
use crate::layout::COUNT;
use crate::lens::LensState;
use crate::plan::Plan;
use crate::press::Press;
use crate::program::{Binding, Blend, Entry, Format, Shader, Target};
use crate::program_controls::{Vibrant, clone_needs_offscreen, layer_opacity, offset};
use crate::recipe::Recipe;
use crate::rect_ops;
use crate::scene::{Scene, ShapeTransform};
use crate::segments::SegmentedLayout;
use crate::{Point, Rect, Size, pack};

pub const PLATTER_PAD: f64 = 12.0;
pub const LENS_PAD: f64 = 4.0;

#[derive(Clone, Debug)]
pub struct Segmented {
    pub layout: SegmentedLayout,
    pub state: LensState,
    pub dark: bool,
    pub key: bool,
    pub origin: Point,
}

impl Segmented {
    pub fn pill_offset(&self) -> f64 {
        if self.dark { 0.08 } else { -0.08 }
    }

    pub fn label_offset(&self) -> f64 {
        match (self.dark, self.key) {
            (true, true) => 0.95,
            (true, false) => 0.2,
            (false, true) => -1.0,
            (false, false) => -0.3,
        }
    }

    pub fn flexed_point(&self, p: Point) -> Point {
        let size = self.layout.control_size;
        let flex = self.state.platter.scale;
        let center = Point::new(
            self.origin.x + size.width / 2.0,
            self.origin.y + size.height / 2.0,
        );
        Point::new(
            center.x + flex * (p.x - size.width / 2.0),
            center.y + flex * (p.y - size.height / 2.0),
        )
    }

    pub fn flexed(&self, r: Rect) -> Rect {
        let a = self.flexed_point(Point::new(r.x, r.y));
        let flex = self.state.platter.scale;
        Rect::new(
            a.x,
            a.y,
            rect_ops::width(r) * flex,
            rect_ops::height(r) * flex,
        )
    }

    pub fn plan(&self, canvas: Size, scale: f64, zoom: f64, gamma: f64) -> Option<(Plan, Scene)> {
        let base = control_scenes::segment_platter(self.layout.size, self.dark, self.key)?;
        self.plan_for(base, canvas, scale, zoom, gamma)
    }

    pub fn plan_for(
        &self,
        mut platter: Scene,
        canvas: Size,
        scale: f64,
        zoom: f64,
        gamma: f64,
    ) -> Option<(Plan, Scene)> {
        let size = self.layout.control_size;
        let pr = self.flexed(Rect::new(0.0, 0.0, size.width, size.height));
        platter.canvas = canvas;
        platter.scale = scale * zoom;
        platter.elements[0].frame = pr;
        platter.elements[0].corner_radius = rect_ops::height(pr) / 2.0;
        platter.render_options.target_gamma = gamma;
        let edge = Recipe::edge_highlight(scale);
        let numbers = &mut platter.inputs.numbers;
        numbers.set(crate::Number::KeyFillHighlightHeight, edge);
        numbers.set(crate::Number::KeyFillHighlightEffectOffset, -edge);
        if scale > 2.0 {
            let bias = numbers
                .get(crate::Number::KeyFillHighlightColorBias)
                .unwrap_or(0.0);
            numbers.set(crate::Number::KeyFillHighlightColorBias, bias * 1.2);
        }
        let mut fixed = platter.clone();
        fixed.elements[0].frame = Rect::new(self.origin.x, self.origin.y, size.width, size.height);
        let shared = Plan::new(&fixed, PLATTER_PAD)?;
        Some((shared.sharing(&platter), platter))
    }

    fn label_rect(&self, raster: Rect) -> Rect {
        self.flexed(Rect::new(
            rect_ops::min_x(raster) - self.origin.x,
            rect_ops::min_y(raster) - self.origin.y,
            rect_ops::width(raster),
            rect_ops::height(raster),
        ))
    }

    fn content_label_rect(&self, raster: Rect) -> Rect {
        let placed = self.label_rect(raster);
        let anchor = (self.origin.x.floor() + self.origin.x + self.layout.control_size.width) / 2.0;
        Rect::new(
            anchor + self.state.platter.scale * (rect_ops::min_x(raster) - anchor),
            rect_ops::min_y(placed),
            rect_ops::width(placed),
            rect_ops::height(placed),
        )
    }

    fn clone_rect(&self, rect: Rect, index: usize) -> Rect {
        let k = self.state.label_scale();
        let c = self.flexed_point(self.layout.clone_anchor(index));
        Rect::new(
            c.x + k * (rect_ops::min_x(rect) - c.x),
            c.y + k * (rect_ops::min_y(rect) - c.y),
            rect_ops::width(rect) * k,
            rect_ops::height(rect) * k,
        )
    }
}

struct LensShape {
    frame: Rect,
    radius: f64,
    unflexed: Rect,
    transform: Option<ShapeTransform>,
}

impl LensShape {
    fn new(f: &Segmented) -> Self {
        let flex = f.state.platter.scale;
        let stretch = f.state.lens_scale;
        let frame = f.flexed(f.state.rect);
        let stretched = (stretch.width - 1.0).abs() > 1e-5 || (stretch.height - 1.0).abs() > 1e-5;
        let size = if stretched {
            Size::new(
                rect_ops::width(frame) / stretch.width,
                rect_ops::height(frame) / stretch.height,
            )
        } else {
            Size::new(rect_ops::width(frame), rect_ops::height(frame))
        };
        let origin = Point::new(rect_ops::min_x(frame) / flex, rect_ops::min_y(frame) / flex);
        Self {
            frame,
            radius: rect_ops::height(frame) / 2.0,
            unflexed: Rect::new(origin.x, origin.y, size.width / flex, size.height / flex),
            transform: stretched.then_some(ShapeTransform {
                origin,
                scale: stretch,
            }),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Pass {
    Displacement(Box<Displacement>),
    Vibrant(Box<Vibrant>, Option<usize>),
}

#[derive(Clone, Debug)]
pub struct LensPass {
    pub scene: Scene,
    pub foreground_aspect: f64,
    pub opacity: f64,
}

#[derive(Clone, Debug, Default)]
pub struct SegmentedPasses {
    pub platter: Vec<Pass>,
    pub clones: Vec<Pass>,
    pub lens: Option<Box<LensPass>>,
}

impl SegmentedPasses {
    pub fn new(f: &Segmented, root: &Scene, labels: &[Option<Rect>]) -> Self {
        let state = &f.state;
        let flex = state.platter.scale;
        let shape = LensShape::new(f);
        let outline = f.flexed(Rect::new(
            0.0,
            0.0,
            f.layout.control_size.width,
            f.layout.control_size.height,
        ));
        let ink = offset(f.label_offset());
        let placed: Vec<(usize, Rect)> = labels
            .iter()
            .take(f.layout.count())
            .enumerate()
            .filter_map(|(i, rect)| rect.map(|r| (i, r)))
            .collect();
        let mut passes = Self::default();
        if state.lifted && state.p > 0.0 {
            passes.lens = passes.add_lens(f, &shape, root);
        }
        let pill = if state.lifted {
            layer_opacity(1.0 - state.p)
        } else {
            1.0
        };
        if pill > 0.0 {
            let vibrant = Vibrant {
                opacity: pill,
                shape: Some((shape.frame, shape.radius)),
                clip: Some((outline, rect_ops::height(outline) / 2.0)),
                ..Vibrant::new(offset(f.pill_offset()))
            };
            for _ in 0..state.pill_layers.max(1) {
                passes
                    .platter
                    .push(Pass::Vibrant(Box::new(vibrant.clone()), None));
            }
        }
        if !state.lifted
            && let Some(&(index, rect)) = placed.iter().find(|(index, _)| *index == state.selected)
        {
            let vibrant = Vibrant {
                mask: Some(f.content_label_rect(rect)),
                ..Vibrant::new(ink)
            };
            passes
                .platter
                .push(Pass::Vibrant(Box::new(vibrant), Some(index)));
        }
        for &(index, rect) in &placed {
            let vibrant = Vibrant {
                mask: Some(f.content_label_rect(rect)),
                knock: Some((shape.frame, shape.radius)),
                offscreen8: true,
                ..Vibrant::new(ink)
            };
            passes
                .platter
                .push(Pass::Vibrant(Box::new(vibrant), Some(index)));
        }
        let glows = Vibrant::glows(
            &state.platter,
            outline,
            |p| f.flexed_point(p),
            flex,
            None,
            f.dark,
        );
        passes.platter.extend(
            glows
                .into_iter()
                .map(|glow| Pass::Vibrant(Box::new(glow), None)),
        );

        if !state.lifted {
            return passes;
        }
        passes.clones = placed
            .iter()
            .map(|&(index, rect)| {
                let text = f.clone_rect(f.flexed(f.layout.label_text_box(index)), index);
                let offscreen =
                    state.clones_grouped || clone_needs_offscreen(text, shape.frame, shape.radius);
                let vibrant = Vibrant {
                    mask: Some(f.clone_rect(f.label_rect(rect), index)),
                    clip: Some((shape.frame, shape.radius)),
                    offscreen8: offscreen,
                    ..Vibrant::new(ink)
                };
                Pass::Vibrant(Box::new(vibrant), Some(index))
            })
            .collect();
        passes
    }

    #[inline(never)]
    fn add_lens(&mut self, f: &Segmented, shape: &LensShape, root: &Scene) -> Option<Box<LensPass>> {
        let flex = f.state.platter.scale;
        let canvas = Size::new(root.canvas.width / flex, root.canvas.height / flex);
        let mut scene = control_scenes::lens(shape.unflexed, canvas, root.scale * flex)?;
        if let Some(transform) = shape.transform {
            scene.shape_transform = Some(transform);
        }
        let amount = (9.0 * f.state.p * root.scale * flex) as f32;
        let mut displacement = Box::new(Displacement::new(
            scene.clone(),
            shape.frame,
            f.layout.size.displacement_height(),
            amount,
            flex as f32,
        ));
        displacement.scene.elements[0].gradient_ovalization = 0.5;
        self.platter.push(Pass::Displacement(displacement));
        scene.render_options.target_gamma = root.render_options.target_gamma;
        let source = Press::lens_source_size(shape.frame, root.scale);
        Some(Box::new(LensPass {
            scene,
            foreground_aspect: source.width / source.height,
            opacity: layer_opacity(f.state.p),
        }))
    }
}

impl Builder {
    pub fn segmented(&mut self, f: &Segmented, plan: &Plan, labels: &[Option<Mask>]) -> bool {
        let scene = &plan.root;
        let rects: Vec<Option<Rect>> = labels.iter().map(|m| m.as_ref().map(|m| m.rect)).collect();
        let passes = SegmentedPasses::new(f, scene, &rects);
        let canvas = scene.canvas;
        let gamma = scene.render_options.target_gamma;
        let put = |b: &mut Builder, pass: &Pass| match pass {
            Pass::Displacement(d) => b.displacement(plan, d, false),
            Pass::Vibrant(vibrant, label) => {
                let mut mask = label.and_then(|i| labels.get(i)).cloned().flatten();
                if let (Some(rect), Some(mask)) = (vibrant.mask, mask.as_mut()) {
                    mask.rect = rect;
                }
                b.vibrant(Vibrant::clone(vibrant), mask, canvas, scene.scale, gamma)
            }
        };
        let glass = Glass::new(plan.clone());
        if !self.glass(
            &glass,
            Some(&|b| passes.platter.iter().all(|pass| put(b, pass))),
        ) || !passes.clones.iter().all(|pass| put(self, pass))
        {
            return false;
        }
        let Some(lens) = &passes.lens else {
            return true;
        };
        let mut base = plan.clone();
        let flex = f.state.platter.scale;
        base.canvas = [
            base.canvas[0] / flex,
            base.canvas[1] / flex,
            base.canvas[2] / flex,
            base.canvas[3] / flex,
        ];
        let lens_glass = Glass {
            foreground_aspect: Some(lens.foreground_aspect),
            opacity: Some(lens.opacity),
            ..Glass::new(base.sharing(&lens.scene))
        };
        self.glass(&lens_glass, None)
    }

    pub fn displacement(
        &mut self,
        plan: &Plan,
        displacement: &Displacement,
        replaces: bool,
    ) -> bool {
        let scale = plan.root.scale;
        let Some(area) = self.pixel_box(displacement.lens, scale, 1, true) else {
            return true;
        };
        let origin = Point::new(
            self.frame.origin_pixels[0] as f64,
            self.frame.origin_pixels[1] as f64,
        );
        let mut scene = displacement.scene.clone();
        scene.origin_px = origin;
        let clip = (!(displacement.inside || replaces))
            .then(|| self.texture(area.width, area.height, Format::Rgba8Unorm, 1));
        let lens_uniforms = pad::<COUNT>(&pack::pack(&scene, &plan.pyramid.geometry()));
        let no_values = [0.0f32; 52];
        if let Some(clip) = clip {
            let platter_uniforms = self.uniforms(plan, [0, 0], None);
            let params = self.control_parameters(&[], None, Some(area), [0.0, 0.0]);
            let bindings = self.control_bindings(
                Binding::Frame,
                Some(&platter_uniforms),
                &no_values,
                &params,
                None,
                None,
            );
            self.draw(
                Shader::Controls,
                Entry::ClipFrag,
                &bindings,
                Target::Texture(clip, 0),
                Blend::Replace,
                None,
            );
        }
        let mut d = [0.0f32; 23];
        d[..8].copy_from_slice(&displacement.parameters(scale));
        d[8] = if replaces { 1.0 } else { 0.0 };
        d[22] = scale as f32;
        let params = self.control_parameters(&d, Some(area), None, [0.0, 0.0]);
        let bindings = self.control_bindings(
            Binding::Frame,
            Some(&lens_uniforms),
            &no_values,
            &params,
            clip.map(Binding::Texture),
            None,
        );
        self.draw(
            Shader::Controls,
            Entry::DisplaceFrag,
            &bindings,
            Target::Frame,
            Blend::Replace,
            Some(area),
        );
        true
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LensDraw {
    pub rect: Rect,
    pub canvas: Size,
    pub scale: f64,
    pub progress: f64,
    pub dark: bool,
    pub draws_pill: bool,
    pub follows_tabs: bool,
    pub parts: Parts,
}

impl Builder {
    pub fn lens(&mut self, draw: LensDraw, plan: &Plan) -> bool {
        let LensDraw {
            rect,
            canvas,
            scale,
            progress,
            dark,
            draws_pill,
            follows_tabs,
            parts,
        } = draw;
        if draws_pill && progress < 1.0 {
            let pill = Vibrant {
                opacity: 1.0 - progress,
                shape: Some((rect, rect_ops::height(rect) / 2.0)),
                ..Vibrant::new(offset(if dark { 0.08 } else { -0.08 }))
            };
            if !self.vibrant(pill, None, canvas, scale, 2.2) {
                return false;
            }
        }
        if progress
            .partial_cmp(&0.001)
            .is_none_or(|order| order.is_le())
        {
            return true;
        }
        let source = if draws_pill {
            Press::lens_source_size(rect, scale)
        } else {
            Press::tab_lens_source_size(
                rect,
                plan.root.shape_transform.map(|t| t.scale),
                canvas,
                scale,
            )
        };
        let glass = Glass {
            foreground_aspect: Some(source.width / source.height),
            opacity: (!follows_tabs).then_some(progress),
            parts,
            ..Glass::new(plan.clone())
        };
        self.glass(&glass, None)
    }
}

pub fn lens_plan(rect: Rect, canvas: Size, scale: f64) -> Option<Plan> {
    let mut lens = control_scenes::lens(rect, canvas, scale)?;
    lens.render_options.target_gamma = 2.2;
    Plan::new(&lens, LENS_PAD)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::press::PressState;
    use crate::segments::SegmentSize;

    const CANVAS: Size = Size { width: 320.0, height: 100.0 };

    struct Look {
        p: f64,
        lifted: bool,
        scale: f64,
        stretch: Size,
        glow: f64,
        selected: usize,
        pill_layers: i64,
        grouped: bool,
    }

    const LIFTED: Look = Look {
        p: 0.5,
        lifted: true,
        scale: 1.25,
        stretch: Size { width: 1.0, height: 1.0 },
        glow: 0.0,
        selected: 1,
        pill_layers: 1,
        grouped: false,
    };
    const RESTING: Look = Look { p: 0.0, lifted: false, ..LIFTED };

    fn control(look: Look) -> Segmented {
        let layout = SegmentedLayout::new(&[23.5, 34.0], SegmentSize::Large);
        let state = LensState {
            rect: layout.pill_frames[1],
            p: look.p,
            lifted: look.lifted,
            selected: look.selected,
            platter: PressState { scale: look.scale, glow_size: 96.0, glow_opacity: look.glow, active: true, ..PressState::REST },
            animating: false,
            pill_layers: look.pill_layers,
            clones_grouped: look.grouped,
            lens_scale: look.stretch,
        };
        Segmented { layout, state, dark: false, key: true, origin: Point::new(30.5, 12.0) }
    }

    fn labels() -> [Option<Rect>; 2] {
        [Some(Rect::new(40.0, 16.0, 30.0, 20.0)), Some(Rect::new(90.0, 16.0, 40.0, 20.0))]
    }

    fn passes_with(control: &Segmented, labels: &[Option<Rect>]) -> SegmentedPasses {
        let (plan, _) = control.plan(CANVAS, 2.0, 1.0, 2.2).unwrap();
        SegmentedPasses::new(control, &plan.root, labels)
    }

    fn passes(look: Look) -> SegmentedPasses {
        passes_with(&control(look), &labels())
    }

    fn names(passes: &[Pass]) -> Vec<String> {
        let name = |pass: &Pass| match pass {
            Pass::Displacement(_) => "displacement".to_owned(),
            Pass::Vibrant(vibrant, _) if vibrant.glow => "glow".to_owned(),
            Pass::Vibrant(vibrant, Some(label)) if vibrant.knock.is_some() => format!("knocked {label}"),
            Pass::Vibrant(_, Some(label)) => format!("label {label}"),
            Pass::Vibrant(_, None) => "pill".to_owned(),
        };
        passes.iter().map(name).collect()
    }

    fn near(actual: f64, expected: f64) {
        assert!((actual - expected).abs() <= 1e-9, "{actual} versus {expected}");
    }

    #[test]
    fn a_resting_control_draws_the_pill_under_the_selected_label() {
        let shown = passes(RESTING);
        assert_eq!(names(&shown.platter), ["pill", "label 1", "knocked 0", "knocked 1"]);
        assert!(shown.clones.is_empty() && shown.lens.is_none());
    }

    #[test]
    fn a_lifted_control_draws_copies_of_the_labels_and_the_lens_on_top() {
        let shown = passes(Look { glow: 0.4, ..LIFTED });
        assert_eq!(names(&shown.platter), ["displacement", "pill", "knocked 0", "knocked 1", "glow"]);
        assert_eq!(names(&shown.clones), ["label 0", "label 1"]);
        let lens = shown.lens.unwrap();
        assert_eq!((lens.opacity, lens.scene.render_options.target_gamma), (layer_opacity(0.5), 2.2));
    }

    #[test]
    fn the_lens_and_the_pill_replace_each_other() {
        let start = passes(Look { p: 0.0, ..LIFTED });
        assert_eq!(names(&start.platter), ["pill", "knocked 0", "knocked 1"]);
        assert!(start.lens.is_none());
        let end = passes(Look { p: 1.0, ..LIFTED });
        assert_eq!(names(&end.platter), ["displacement", "knocked 0", "knocked 1"]);
        assert!(end.lens.is_some());
        let thick = passes(Look { p: 0.0, pill_layers: 3, ..LIFTED });
        assert_eq!(names(&thick.platter).iter().filter(|name| *name == "pill").count(), 3);
    }

    #[test]
    fn a_label_without_a_picture_is_left_out() {
        let rect = Some(Rect::new(90.0, 16.0, 40.0, 20.0));
        assert_eq!(names(&passes_with(&control(RESTING), &[rect, None]).platter), ["pill", "knocked 0"]);
        assert_eq!(names(&passes_with(&control(LIFTED), &[None, rect]).clones), ["label 1"]);
        assert!(passes_with(&control(LIFTED), &[]).clones.is_empty());
        let nowhere = passes(Look { selected: 9, ..RESTING });
        assert_eq!(names(&nowhere.platter), ["pill", "knocked 0", "knocked 1"]);
    }

    #[test]
    fn grouped_copies_are_drawn_offscreen() {
        let offscreen = |grouped| {
            let clones = passes(Look { grouped, ..LIFTED }).clones;
            clones.into_iter().map(|pass| matches!(pass, Pass::Vibrant(vibrant, _) if vibrant.offscreen8)).collect::<Vec<_>>()
        };
        assert_eq!(offscreen(true), [true, true]);
        assert!(!offscreen(false)[0]);
    }

    #[test]
    fn a_zoomed_control_keeps_the_edge_of_its_display() {
        for scale in [1.0, 2.0, 3.0] {
            let root = |zoom| Scene::clone(&control(LIFTED).plan(CANVAS, scale, zoom, 2.2).unwrap().0.root);
            let expected = Scene { scale: scale * 1.5, ..root(1.0) };
            assert_eq!(root(1.5), expected, "{scale}");
        }
    }

    #[test]
    fn displacement_is_measured_in_pixels() {
        let control = control(LIFTED);
        let shown = passes_with(&control, &labels());
        let Pass::Displacement(displacement) = &shown.platter[0] else { panic!("A lifted lens displaces the platter") };
        let lens = LensShape::new(&control).frame;
        assert_eq!(displacement.lens, lens);
        let edges = [rect_ops::min_x(lens), rect_ops::min_y(lens), rect_ops::max_x(lens), rect_ops::max_y(lens)].map(|edge| (edge * 2.0) as f32);
        let height = control.layout.size.displacement_height() as f32;
        assert_eq!(displacement.parameters(2.0), [edges[0], edges[1], edges[2], edges[3], height, 11.25, 1.25, 0.0]);
        assert_eq!(displacement.scene.elements[0].gradient_ovalization, 0.5);
    }

    #[test]
    fn the_lens_shape_undoes_the_flex_of_the_platter_and_the_stretch() {
        let still = control(LIFTED);
        let plain = LensShape::new(&still);
        assert_eq!(plain.frame, still.flexed(still.state.rect));
        assert_eq!(plain.radius, plain.frame.height / 2.0);
        assert!(plain.transform.is_none());
        near(plain.unflexed.width, still.state.rect.width);
        near(plain.unflexed.x * 1.25, plain.frame.x);
        let stretch = Size::new(1.1, 0.8);
        let pulled = control(Look { stretch, ..LIFTED });
        let stretched = LensShape::new(&pulled);
        assert_eq!(stretched.frame, plain.frame);
        near(stretched.unflexed.width * 1.1, plain.unflexed.width);
        near(stretched.unflexed.height * 0.8, plain.unflexed.height);
        let transform = Some(ShapeTransform { origin: Point::new(plain.unflexed.x, plain.unflexed.y), scale: stretch });
        assert_eq!(stretched.transform, transform);
        assert_eq!(passes_with(&pulled, &labels()).lens.unwrap().scene.shape_transform, transform);
    }

    #[test]
    fn labels_flex_with_the_platter_and_copies_scale_around_their_anchor() {
        let still = control(Look { scale: 1.0, ..LIFTED });
        let raster = Rect::new(50.0, 16.0, 30.0, 20.0);
        assert_eq!((still.label_rect(raster), still.content_label_rect(raster)), (raster, raster));
        let flexed = control(LIFTED);
        let (label, content) = (flexed.label_rect(raster), flexed.content_label_rect(raster));
        assert_eq!((label.width, content.y), (37.5, label.y));
        near(content.x - label.x, 0.0625);
        let (anchor, k) = (flexed.flexed_point(flexed.layout.clone_anchor(1)), flexed.state.label_scale());
        let copy = flexed.clone_rect(Rect::new(anchor.x - 5.0, anchor.y - 2.0, 10.0, 4.0), 1);
        near(rect_ops::mid_x(copy), anchor.x);
        near(copy.width, 10.0 * k);
    }

    #[test]
    fn the_pill_and_the_labels_follow_the_look_and_the_key_window() {
        let offsets = |dark, key| {
            let shown = Segmented { dark, key, ..control(RESTING) };
            [shown.pill_offset(), shown.label_offset()]
        };
        assert_eq!(offsets(false, true), [-0.08, -1.0]);
        assert_eq!(offsets(false, false), [-0.08, -0.3]);
        assert_eq!(offsets(true, true), [0.08, 0.95]);
        assert_eq!(offsets(true, false), [0.08, 0.2]);
    }
}
