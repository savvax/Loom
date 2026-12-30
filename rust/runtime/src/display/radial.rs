use super::{
    Affine, Effect, Grid, Loop, Mixing, Paint, Rgba, Shell, Step, Theme, effects::Fields, infinite::arc_path, keyframes::Channel,
    motion::FRAME, scene::Pen,
};
use crate::{
    model::{Frame, Value},
    session::EvaluatedProperty,
    values::{Result, Values},
};
use super::outline::Tracer;
use loom_motion::policy::PausedLoop;
use loom_motion::{Content, FlowPath, Glyph, KeyframeOptions, RadialProgress, RadialState, RingCurve, Spin, Timing};
use std::sync::Arc;
use std::f64::consts::{FRAC_PI_2, TAU};

const ARC: f64 = 0.5522847498;
const SHORTEST_ARC: f64 = 0.001;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Meter {
    icon: Option<Icon>,
    cancel: Option<Icon>,
    offset: [f64; 2],
    state: RadialState,
    update: Option<i64>,
    animated: bool,
    twist: bool,
    clockwise: bool,
    finish: bool,
    width: f64,
    holes: Holes,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Holes {
    cutout: bool,
    badge: Option<Frame>,
}

#[derive(Clone, Debug, PartialEq)]
struct Icon {
    id: u32,
    name: Arc<str>,
}

impl Icon {
    fn read(values: Values<'_>, value: Value) -> Result<Option<Self>> {
        let Value::String(name) = value else {
            return Ok(None);
        };
        let name = values.string(name)?;
        let id = name.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
        }) >> 1;
        Ok((!name.is_empty()).then(|| Self { id, name: name.into() }))
    }
}

#[derive(Clone, Debug)]
pub struct PlacedIcon {
    pub name: Arc<str>,
    disc: Frame,
    offset: [f64; 2],
    pub opacity: f64,
    scale: f64,
}

impl PlacedIcon {
    pub fn frame(&self, size: crate::layout::box_model::Size) -> Frame {
        let d = self.disc.width;
        let place = |side: f64, offset: f64| {
            let start = ((d - side) / 2.).round() + offset;
            d / 2. + (start - d / 2.) * self.scale
        };
        Frame {
            x: self.disc.x + place(size.width, self.offset[0]),
            y: self.disc.y + place(size.height, self.offset[1]),
            width: size.width * self.scale,
            height: size.height * self.scale,
        }
    }
}

impl super::Scene {
    pub fn control_icons(&self, element: u32) -> &[PlacedIcon] {
        self.icons.get(&element).map_or(&[][..], Vec::as_slice)
    }
}

impl Meter {
    pub(crate) fn uses_host_mask(&self) -> bool {
        self.holes.cutout || self.holes.badge.is_some() || self.icon.is_some() || self.cancel.is_some()
    }

    pub fn read(values: Values<'_>, props: &[EvaluatedProperty]) -> Result<Self> {
        let property = |key| {
            props
                .iter()
                .rev()
                .find(|p| p.action.is_none() && p.key == key)
                .map(|p| p.value)
        };
        let get = |key| property(key).unwrap_or(Value::Null);
        let flag = |key, default| property(key).map_or(Ok(default), |v| values.truth(v));
        let fields = Fields {
            values,
            record: get(118),
        };
        let icon = Icon::read(values, get(29))?;
        let glyph = match get(0) {
            Value::String(id) => Glyph::named(values.string(id)?, icon.as_ref().map(|icon| icon.id)),
            _ => Glyph::None,
        };
        let progress = fields
            .find("value")?
            .and_then(|v| values.double(v))
            .or_else(|| values.double(get(118)))
            .or_else(|| values.double(get(30)))
            .filter(|x| x.is_finite())
            .unwrap_or_default()
            .clamp(0., 1.);
        let mut offset = [0.; 2];
        if let Value::List(list) = get(123) {
            for (at, &value) in offset.iter_mut().zip(values.list(list)?) {
                *at = values.double(value).filter(|x| x.is_finite()).unwrap_or_default();
            }
        }
        let mut badge = None;
        if let Value::List(list) = get(142)
            && let &[x, y, width, height] = values.list(list)?
        {
            let [x, y, width, height] =
                [x, y, width, height].map(|v| values.double(v).filter(|v| v.is_finite()).unwrap_or_default());
            badge = Some(Frame { x, y, width, height });
        }
        Ok(Self {
            icon,
            cancel: Icon::read(values, get(122))?,
            offset,
            state: RadialState {
                glyph,
                progress,
                force: flag(144, false)?,
            },
            update: fields.find("updateID")?.and_then(|v| values.integer(v)),
            animated: flag(143, true)?,
            twist: flag(120, true)?,
            clockwise: flag(121, true)?,
            finish: values.truth(fields.find("finishFadeOnUpdate")?.unwrap_or(Value::Null))?,
            width: values
                .double(get(119))
                .filter(|x| x.is_finite() && *x >= 0.)
                .unwrap_or(2.),
            holes: Holes { cutout: flag(141, false)?, badge },
        })
    }
}

#[derive(Default)]
pub(super) struct Motion {
    model: RadialProgress,
    last: Option<Meter>,
    icons: Vec<Icon>,
    spin_begin: Option<f64>,
    pause: PausedLoop,
}

pub(super) struct Icons {
    known: Vec<Icon>,
    cancel: Option<u32>,
    offset: [f64; 2],
}

const KEPT_ICONS: usize = 3;

impl Motion {
    pub fn sample(
        &mut self,
        meter: Meter,
        diameter: f64,
        grid: Grid,
        now: Option<f64>,
        paused: bool,
    ) -> (RadialProgress, f64, bool) {
        let time = now.unwrap_or_default();
        let model = &mut self.model;
        let shape = |model: &RadialProgress| {
            let flags = (model.twist, model.clockwise, model.has_cancel_icon);
            (model.diameter, model.line_width, flags)
        };
        let before = shape(model);
        model.diameter = diameter;
        model.line_width = meter.width;
        model.twist = meter.twist;
        model.clockwise = meter.clockwise;
        model.scale = grid.density().max(1.);
        model.finishes_ring_fade = meter.finish;
        model.has_cancel_icon = meter.cancel.is_some();
        if self
            .last
            .as_ref()
            .is_none_or(|old| old.state != meter.state || old.update != meter.update)
        {
            let animated = self.last.is_some() && meter.animated;
            model.set(meter.state, animated, time, animated && now.is_none());
        } else if shape(model) != before {
            model.advance(time);
        }
        for icon in meter.icon.iter().chain(&meter.cancel) {
            self.icons.retain(|known| known.id != icon.id);
            self.icons.push(icon.clone());
        }
        let extra = self.icons.len().saturating_sub(KEPT_ICONS);
        self.icons.drain(..extra);
        self.last = Some(meter);
        let mut shown = *model;
        shown.advance(time);
        let spin = Spin::new(&shown.frames(time));
        if spin.map(|s| s.begin) != self.spin_begin {
            self.spin_begin = spin.map(|s| s.begin);
            self.pause = PausedLoop::default();
        }
        self.pause.follow(paused && spin.is_some_and(|s| s.duration.is_infinite()), time);
        let spin_time = self.pause.time(time);
        let spins = !self.pause.is_paused() && spin.is_some_and(|s| time < s.begin + s.duration);
        (shown, spin_time, spins)
    }

    pub fn holes(&self) -> Holes {
        self.last.as_ref().map(|meter| meter.holes).unwrap_or_default()
    }

    pub fn icons(&self) -> Icons {
        let last = self.last.as_ref();
        Icons {
            known: self.icons.clone(),
            cancel: last.and_then(|meter| meter.cancel.as_ref()).map(|icon| icon.id),
            offset: last.map_or([0.; 2], |meter| meter.offset),
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    model: RadialProgress,
    spin_time: f64,
    spins: bool,
    icons: &Icons,
    holes: Holes,
    bounds: Frame,
    paint: &Paint,
    theme: &Theme,
    now: Option<f64>,
    pen: &mut Pen<'_>,
) {
    let d = bounds.width;
    if !(d > 0. && d.is_finite()) {
        return;
    }
    let frame = Frame {
        height: d,
        ..bounds
    };
    let level = pen.level();
    let has_holes = holes.cutout || holes.badge.is_some();
    if has_holes {
        pen.open(Effect::Composite(frame));
    }
    if let Some(bg) = paint.background.shown() {
        if pen.scene().native_loops && !model.twist {
            let path = pen.trace(|tracer| ellipse(Frame { x: 0., y: 0., ..frame }, tracer));
            pen.put(Step::Path { path, frame, fits: false, fill: Some(theme.rgba(bg)), even_odd: false, stroke: None });
        } else {
            pen.put(Step::Fill {
                shell: Shell {
                    frame,
                    radii: [d / 2.; 4],
                    smooth: false,
                },
                color: theme.rgba(bg),
            });
        }
    }
    let mut color = theme.color(paint.foreground.or(paint.tint), "white");
    if has_holes && holes.cutout {
        pen.open(Effect::Mix(Mixing::DestinationOut));
        color = [0., 0., 0., 1.];
    }
    let time = now.unwrap_or_else(|| model.horizon());
    let shot = model.frame(time);
    let body = shot.body;
    let inner = model.inner_radius();
    if let Some(old) = body.old {
        glyph(
            icons,
            old,
            frame,
            inner,
            color,
            body.old_alpha,
            body.old_scale,
            pen,
        );
        glyph(
            icons,
            body.content,
            frame,
            inner,
            color,
            body.alpha,
            body.scale,
            pen,
        );
    } else {
        glyph(icons, body.content, frame, inner, color, 1., 1., pen);
    }
    pen.put_icons(frame);
    if let Some(value) = body.flow {
        let path = FlowPath::new(d, model.ring_center(), model.ring_radius());
        let start = value * path.measure.entry_distance;
        let end = start + path.measure.stem_length;
        let point = |at: f64| {
            let k = path
                .distances
                .partition_point(|x| *x < at)
                .clamp(1, path.points.len() - 1);
            let a = path.points[k - 1];
            let b = path.points[k];
            let span = path.distances[k] - path.distances[k - 1];
            let t = if span > 0. {
                ((at - path.distances[k - 1]) / span).clamp(0., 1.)
            } else {
                0.
            };
            (a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
        };
        let (x, y) = point(start);
        let trace = pen.trace(|tracer| {
            tracer.start([x, y]);
            for (p, s) in path.points.iter().zip(&path.distances) {
                if start < *s && *s < end {
                    tracer.line([p.x, p.y]);
                }
            }
            let (x, y) = point(end);
            tracer.line([x, y]);
        });
        let arrow = if d < 24. { 1.3 } else { 2. };
        pen.round_stroke(
            frame,
            trace,
            arrow + (model.line_width - arrow) * value,
            color,
        );
    }
    let spin = now.filter(|_| model.twist).and_then(|_| Spin::new(&model.frames(time)));
    let native = pen.native_cycle() && now.is_some()
        && (spin.is_some() || !model.state().force || model.ring().progress_track().is_some());
    if native && shot.ring_alpha > 0. && model.ring_radius() > 0. {
        let mut ink = color;
        ink[3] *= shot.ring_alpha;
        native_arc(&model, spin, frame, ink, pen);
    } else if shot.ring_alpha > 0. && shot.progress > 0. && model.ring_radius() > 0. {
        let turn = spin.as_ref().map_or(0., |s| s.angle(spin_time)) - FRAC_PI_2;
        let end = shot.progress * TAU;
        let (start, stop) = if model.clockwise {
            (turn, turn + end)
        } else {
            (turn + end, turn + TAU)
        };
        let shape = Frame {
            height: model.ring_center().y * 2.,
            ..frame
        };
        let mut ink = color;
        ink[3] *= shot.ring_alpha;
        let radius = model.ring_radius();
        if (stop - start).abs() > SHORTEST_ARC {
            let ring = pen.trace(|tracer| arc_path(shape, radius, start, stop, tracer));
            pen.round_stroke(frame, ring, model.line_width, ink);
        }
    }
    if has_holes {
        if !holes.cutout {
            pen.open(Effect::Mix(Mixing::DestinationOut));
        }
        if let Some(badge) = holes.badge.filter(|badge| badge.width > 0. && badge.height > 0.) {
            let path = pen.trace(|tracer| ellipse(badge, tracer));
            pen.put(Step::Path {
                frame,
                path,
                fits: false,
                fill: Some([0., 0., 0., 1.]),
                stroke: None,
                even_odd: false,
            });
        }
        pen.close(level);
    }
    if now.is_some() {
        if model.morph_track().is_some() || model.swap_track().is_some() || model.flow_track().is_some() || model.ring().alpha_track().is_some() {
            pen.again(FRAME);
        } else if spin.is_some() && spins || model.ring().progress_track().is_some() {
            pen.endless(FRAME);
        }
    }
}

fn native_arc(model: &RadialProgress, spin: Option<Spin>, frame: Frame, ink: Rgba, pen: &mut Pen<'_>) {
    let level = pen.level();
    let center = model.ring_center();
    if let Some(spin) = spin {
        let from = spin.from.to_degrees();
        let options = KeyframeOptions { duration: Spin::TURN, repeat_count: f32::INFINITY, ..Default::default() };
        let turn = Loop::tween(Channel::Rotation, [from, from + 360.], spin.begin, options);
        pen.play(turn, [frame.x + center.x, frame.y + center.y]);
        pen.open(Effect::Transform(Affine::moved(0., 0.)));
    }
    let shape = Frame { height: center.y * 2., ..frame };
    let ring = pen.trace(|tracer| arc_path(shape, model.ring_radius(), -FRAC_PI_2, TAU - FRAC_PI_2, tracer));
    let progress = if let Some(track) = model.ring().progress_track() {
        let channel = if model.clockwise { Channel::StrokeEnd } else { Channel::StrokeStart };
        let timing = match track.curve {
            RingCurve::EaseOut => Timing::Bezier([1. / 3., 1., 2. / 3., 1.]),
            _ => Timing::LINEAR,
        };
        let options = KeyframeOptions { duration: track.duration, timing, ..Default::default() };
        pen.play(Loop::tween(channel, [track.from, track.to], track.start + track.delay, options), [0.; 2]);
        track.to
    } else {
        model.ring().shown_progress()
    };
    let trim = if model.clockwise { [0., progress] } else { [progress, 1.] };
    pen.round_trim(frame, ring, model.line_width, ink, Some(trim));
    pen.close(level);
}

fn ellipse(frame: Frame, tracer: &mut Tracer<'_>) {
    let (rx, ry) = (frame.width / 2., frame.height / 2.);
    let (x, y) = (frame.x + rx, frame.y + ry);
    let (kx, ky) = (rx * ARC, ry * ARC);
    tracer.start([x + rx, y]);
    tracer.curve([x + rx, y + ky], [x + kx, y + ry], [x, y + ry]);
    tracer.curve([x - kx, y + ry], [x - rx, y + ky], [x - rx, y]);
    tracer.curve([x - rx, y - ky], [x - kx, y - ry], [x, y - ry]);
    tracer.curve([x + kx, y - ry], [x + rx, y - ky], [x + rx, y]);
    tracer.close();
}

fn glyph(
    icons: &Icons,
    content: Content,
    frame: Frame,
    inner: f64,
    mut color: Rgba,
    alpha: f64,
    scale: f64,
    pen: &mut Pen<'_>,
) {
    if alpha <= 0. || scale <= 0. {
        return;
    }
    let shown = match content {
        Content::Glyph(Glyph::Icon(id)) => Some(id),
        Content::Glyph(Glyph::Fetching) => icons.cancel,
        _ => None,
    };
    if let Some(id) = shown {
        if let Some(icon) = icons.known.iter().find(|icon| icon.id == id) {
            pen.icon(PlacedIcon {
                name: icon.name.clone(),
                disc: frame,
                offset: icons.offset,
                opacity: alpha,
                scale,
            });
        }
        return;
    }
    color[3] *= alpha;
    let d = frame.width;
    let h = d / 2.;
    let at = |x: f64| h + (x - h) * scale;
    let mut stroke = |width: f64, points: &[[f64; 2]]| {
        let path = pen.trace(|tracer| {
            for (index, &[x, y]) in points.iter().enumerate() {
                let to = [at(x), at(y)];
                if index == 0 { tracer.start(to) } else { tracer.line(to) }
            }
        });
        pen.round_stroke(frame, path, width * scale, color);
    };
    let k = d / 50.;
    let width = if d < 24. { 1.3 } else { 2. };
    let cross =
        (if d < 40. { 9_f64 } else { 14_f64 }).min((inner - 2.).max(0.) * 2_f64.sqrt()) / 2.;
    let tip = h + 18. * k / 2. + k;
    let head = 15. * k / 2.;
    let arrow = [
        [[h, h - 18. * k / 2. + k], [h, h + 18. * k / 2. - 1. + k]],
        [[h - head, h + 18. * k / 2. - head + k], [h, tip]],
        [[h + head, h + 18. * k / 2. - head + k], [h, tip]],
    ];
    let cancel = [
        [[h, h]; 2],
        [[h - cross, h - cross], [h + cross, h + cross]],
        [[h + cross, h - cross], [h - cross, h + cross]],
    ];
    match content {
        Content::Glyph(Glyph::Remote) => {
            stroke(width, &arrow[0]);
            stroke(width, &[arrow[1][0], arrow[1][1], arrow[2][0]]);
        }
        Content::Glyph(Glyph::Fetching) => {
            stroke(2., &cancel[1]);
            stroke(2., &cancel[2]);
        }
        Content::Morph { value, stem } => {
            for (i, (a, b)) in arrow.into_iter().zip(cancel).enumerate() {
                let line: [[_; 2]; 2] = std::array::from_fn(|j| {
                    std::array::from_fn(|q| a[j][q] + (b[j][q] - a[j][q]) * value)
                });
                if i != 0 || (stem && (line[0][1] - line[1][1]).abs() > 0.01) {
                    stroke(width + (2. - width) * value, &line);
                }
            }
        }
        Content::Glyph(Glyph::Success) => {
            let (left, down, dx, dy) = if d < 36. {
                (7., 4.5, 10., -11.)
            } else {
                (10., 7., 15., -16.)
            };
            let start = [h - left, h + 1.];
            let corner = [start[0] + down, start[1] + down];
            let reach = (1. - 0.33) * 1.5;
            stroke(
                if (d - 32.).abs() < 0.1 { 2. } else { 2.5 },
                &[
                    [corner[0] + dx * reach, corner[1] + dy * reach],
                    corner,
                    start,
                ],
            );
        }
        Content::Glyph(Glyph::Play) => {
            let factor = if d < 40. { k } else { 1. };
            let x = |u: f64| at((d - 15.) / 2. + 1.5 + 7.5 + (u - 7.5) * factor);
            let y = |v: f64| at((d - 18.) / 2. + 9. + (v - 9.) * factor);
            let path = pen.trace(|tracer| {
                tracer.start([x(1.71891969), y(0.209353049)]);
                tracer.curve(
                    [x(0.769586558), y(-0.350676705)],
                    [x(0.), y(0.0908839327)],
                    [x(0.), y(1.18800046)],
                );
                tracer.line([x(0.), y(16.8564753)]);
                tracer.curve(
                    [x(0.), y(17.9569971)],
                    [x(0.750549162), y(18.357187)],
                    [x(1.67393713), y(17.7519379)],
                );
                tracer.line([x(14.1073836), y(9.60224049)]);
                tracer.curve(
                    [x(15.0318735), y(8.99626906)],
                    [x(15.0094718), y(8.04970371)],
                    [x(14.062401), y(7.49100858)],
                );
                tracer.close();
            });
            pen.put(Step::Path {
                frame,
                path,
                fits: false,
                fill: Some(color),
                stroke: None,
                even_odd: false,
            });
        }
        Content::Glyph(Glyph::None | Glyph::Icon(_) | Glyph::Impossible) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn download() -> Meter {
        Meter {
            state: RadialState {
                glyph: Glyph::Remote,
                ..Default::default()
            },
            update: None,
            animated: true,
            twist: false,
            clockwise: true,
            finish: true,
            width: 2.,
            icon: None,
            cancel: None,
            offset: [0.; 2],
            holes: Holes::default(),
        }
    }

    fn icon(name: &str, id: u32) -> Meter {
        let mut meter = download();
        meter.state.glyph = Glyph::Icon(id);
        meter.icon = Some(Icon { id, name: name.into() });
        meter
    }

    fn shown(motion: &mut Motion, meter: Meter, time: f64) -> Vec<(String, f64, Frame)> {
        let mut scene = crate::display::Scene::default();
        let disc = Frame { x: 10., y: 20., width: 40., height: 40. };
        let (model, spin_time, spins) = motion.sample(meter, 40., Grid::default(), Some(time), false);
        let icons = motion.icons();
        let (paint, theme) = (Paint::default(), Theme::standard(false));
        draw(model, spin_time, spins, &icons, motion.holes(), disc, &paint, &theme, Some(time), &mut scene.pen(7, 3));
        let pictures = scene.commands.iter().filter(|c| matches!(c.step, Step::Content(_))).count();
        let icons = scene.control_icons(7);
        assert_eq!(pictures, usize::from(!icons.is_empty()));
        let size = crate::layout::box_model::Size { width: 15., height: 18. };
        icons.iter().map(|icon| (icon.name.to_string(), icon.opacity, icon.frame(size))).collect()
    }

    #[test]
    fn an_icon_stands_in_the_middle_of_the_disc_at_its_own_size() {
        let mut meter = icon("play", 1);
        meter.offset = [1., 0.];
        let shown = shown(&mut Motion::default(), meter, 0.);
        let frame = Frame { x: 24., y: 31., width: 15., height: 18. };
        assert_eq!(shown, [("play".into(), 1., frame)]);
    }

    #[test]
    fn the_old_icon_leaves_while_the_new_one_comes() {
        let mut motion = Motion::default();
        shown(&mut motion, icon("play", 1), 0.);
        shown(&mut motion, icon("pause", 2), 1.);
        let middle = shown(&mut motion, icon("pause", 2), 1.05);
        let names: Vec<_> = middle.iter().map(|icon| icon.0.as_str()).collect();
        assert_eq!(names, ["play", "pause"]);
        assert!(middle.iter().all(|icon| icon.1 > 0. && icon.1 < 1.));
        assert_eq!(shown(&mut motion, icon("pause", 2), 3.).len(), 1);
    }

    #[test]
    fn first_frame_shows_the_requested_glyph_without_a_swap() {
        let mut motion = Motion::default();
        let (model, _, _) = motion.sample(download(), 40., Grid::default(), Some(0.), false);
        assert!(model.swap_track().is_none());
        assert_eq!(model.frame(0.).body.content, Content::Glyph(Glyph::Remote));
    }

    fn loading(progress: f64) -> Meter {
        let mut meter = download();
        meter.state = RadialState { glyph: Glyph::Fetching, progress, force: false };
        meter
    }

    fn strokes(motion: &mut Motion, meter: Meter, time: f64) -> usize {
        let mut scene = crate::display::Scene::default();
        let disc = Frame { x: 10., y: 20., width: 44., height: 44. };
        let (model, spin_time, spins) = motion.sample(meter, 44., Grid::default(), Some(time), false);
        let (paint, theme) = (Paint::default(), Theme::standard(false));
        draw(model, spin_time, spins, &motion.icons(), motion.holes(), disc, &paint, &theme, Some(time), &mut scene.pen(7, 3));
        scene.commands.iter().filter(|command| matches!(command.step, Step::Path { .. })).count()
    }

    #[test]
    fn a_ring_is_gone_as_soon_as_its_download_is_cancelled() {
        let mut motion = Motion::default();
        assert_eq!(strokes(&mut motion, download(), 0.), 2);
        for time in [1., 1.2, 2.] {
            strokes(&mut motion, loading(0.5), time);
        }
        assert_eq!(strokes(&mut motion, loading(0.5), 2.5), 3);
        assert_eq!(strokes(&mut motion, download(), 3.), 2);
        assert_eq!(strokes(&mut motion, download(), 3.1), 3);
        assert_eq!(strokes(&mut motion, download(), 4.), 2);
    }

    #[test]
    fn a_ring_that_turns_backwards_leaves_no_dot_when_it_is_full() {
        let mut meter = loading(0.62);
        meter.clockwise = false;
        let mut motion = Motion::default();
        strokes(&mut motion, meter.clone(), 1.);
        assert_eq!(strokes(&mut motion, meter.clone(), 2.), 3);
        meter.state.progress = 1.;
        strokes(&mut motion, meter.clone(), 3.);
        assert_eq!(strokes(&mut motion, meter, 4.), 2);
    }

    #[test]
    fn an_instant_update_from_a_loading_ring_restores_the_arrow() {
        let mut motion = Motion::default();
        let mut load = download();
        load.state.glyph = Glyph::Impossible;
        load.state.progress = 0.48;
        let (model, _, _) = motion.sample(load, 40., Grid::default(), Some(0.), false);
        assert_eq!(model.frame(0.).progress, 0.);
        assert_eq!(model.frame(1.).progress, 0.48);
        let (model, _, _) = motion.sample(
            Meter {
                animated: false,
                ..download()
            },
            40.,
            Grid::default(),
            Some(0.),
            false,
        );
        assert_eq!(model.frame(0.).body.content, Content::Glyph(Glyph::Remote));
        assert!(model.frame(0.).body.old.is_none());
    }

    #[derive(Debug, PartialEq)]
    struct Mark {
        points: Vec<[f64; 2]>,
        width: Option<f64>,
        alpha: f64,
    }

    fn drawn(scene: &crate::display::Scene) -> Vec<Mark> {
        let paths = scene.commands.iter().filter_map(|command| match &command.step {
            Step::Path { path, stroke, fill, .. } => Some(Mark {
                points: scene.outline(*path).unwrap().prefix().unwrap().0.points,
                width: stroke.as_ref().map(|stroke| stroke.width),
                alpha: stroke.as_ref().map_or_else(|| fill.unwrap()[3], |stroke| stroke.color[3]),
            }),
            _ => None,
        });
        paths.collect()
    }

    fn line(width: f64, points: &[[f64; 2]]) -> Mark {
        Mark { points: points.to_vec(), width: Some(width), alpha: 1. }
    }

    fn posed(content: Content, d: f64, inner: f64, cancel: bool, alpha: f64, scale: f64) -> (Vec<Mark>, Vec<String>) {
        let known = [(7, "pause"), (9, "stop")].map(|(id, name)| Icon { id, name: name.into() }).to_vec();
        let icons = Icons { known, cancel: cancel.then_some(9), offset: [0.; 2] };
        let mut scene = crate::display::Scene::default();
        let disc = Frame { x: 0., y: 0., width: d, height: d };
        glyph(&icons, content, disc, inner, [1.; 4], alpha, scale, &mut scene.pen(7, 3));
        let names = scene.control_icons(7).iter().map(|icon| icon.name.to_string()).collect();
        (drawn(&scene), names)
    }

    fn marks(content: Content, d: f64, inner: f64) -> Vec<Mark> {
        posed(content, d, inner, false, 1., 1.).0
    }

    fn near(points: &[[f64; 2]], expected: &[[f64; 2]], accuracy: f64) -> bool {
        points.len() == expected.len() && points.as_flattened().iter().zip(expected.as_flattened()).all(|(a, b)| (a - b).abs() <= accuracy)
    }

    #[test]
    fn a_cross_is_two_strokes_that_fit_inside_the_ring() {
        for (d, inner, low, high) in [(50., 20., 18., 32.), (30., 20., 10.5, 19.5), (10., 1., 5., 5.)] {
            let cross = [line(2., &[[low, low], [high, high]]), line(2., &[[high, low], [low, high]])];
            assert_eq!(marks(Content::Glyph(Glyph::Fetching), d, inner), cross, "{d}");
        }
        for (twist, reach) in [(true, 0.5), (false, 5.)] {
            let inner = loom_motion::RadialProgressGlyphGeometry::ring_inner_radius(20., 3., twist);
            let start = marks(Content::Glyph(Glyph::Fetching), 20., inner)[0].points[0][0];
            assert!((start - (10. - reach * 0.5_f64.sqrt())).abs() <= 0.0001, "{twist} {start}");
        }
    }

    #[test]
    fn a_cancel_icon_replaces_only_the_cross() {
        let shown = |glyph, cancel| posed(Content::Glyph(glyph), 50., 20., cancel, 1., 1.);
        assert_eq!(shown(Glyph::Fetching, true), (vec![], vec!["stop".to_owned()]));
        assert_eq!(shown(Glyph::Impossible, true), (vec![], vec![]));
        assert_eq!(shown(Glyph::Remote, true), shown(Glyph::Remote, false));
        assert_eq!(shown(Glyph::Icon(7), true), (vec![], vec!["pause".to_owned()]));
        assert_eq!(shown(Glyph::None, false), (vec![], vec![]));
    }

    #[test]
    fn an_arrow_is_a_stem_and_one_bent_head() {
        let arrow = [line(2., &[[25., 17.], [25., 34.]]), line(2., &[[17.5, 27.5], [25., 35.], [32.5, 27.5]])];
        assert_eq!(marks(Content::Glyph(Glyph::Remote), 50., 20.), arrow);
        assert!(marks(Content::Glyph(Glyph::Remote), 20., 20.).iter().all(|mark| mark.width == Some(1.3)));
    }

    #[test]
    fn a_checkmark_is_one_line_and_gets_thicker_with_its_size() {
        for (d, width, points) in [
            (32., 2., [[23.55, 10.445], [13.5, 21.5], [9., 17.]]),
            (50., 2.5, [[37.075, 16.92], [22., 33.], [15., 26.]]),
        ] {
            let [check] = &marks(Content::Glyph(Glyph::Success), d, 20.)[..] else { panic!("{d}") };
            assert!(near(&check.points, &points, 1e-12), "{check:?}");
            assert_eq!(check.width, Some(width));
        }
    }

    #[test]
    fn a_small_play_mark_shrinks() {
        let outline = |[left, top]: [f64; 2], scale: f64| {
            let at = |x: f64, y: f64| [left + 7.5 + (x - 7.5) * scale, top + 9. + (y - 9.) * scale];
            [
                at(1.71891969, 0.209353049),
                at(0.769586558, -0.350676705),
                at(0., 0.0908839327),
                at(0., 1.18800046),
                at(0., 16.8564753),
                at(0., 17.9569971),
                at(0.750549162, 18.357187),
                at(1.67393713, 17.7519379),
                at(14.1073836, 9.60224049),
                at(15.0318735, 8.99626906),
                at(15.0094718, 8.04970371),
                at(14.062401, 7.49100858),
            ]
        };
        for (d, origin, scale) in [(50., [19., 16.], 1.), (25., [6.5, 3.5], 0.5)] {
            let [play] = &marks(Content::Glyph(Glyph::Play), d, 20.)[..] else { panic!("{d}") };
            assert!(near(&play.points, &outline(origin, scale), 1e-12), "{play:?}");
            assert_eq!(play.width, None);
        }
    }

    #[test]
    fn a_morph_loses_its_stem_when_nothing_is_left_of_it() {
        let shown = |value, stem| marks(Content::Morph { value, stem }, 50., 21.);
        let heads = [line(2., &[[17.5, 27.5], [25., 35.]]), line(2., &[[32.5, 27.5], [25., 35.]])];
        let start = shown(0., true);
        assert_eq!(start[0], line(2., &[[25., 17.], [25., 34.]]));
        assert_eq!(start[1..], heads);
        assert_eq!(shown(0., false), heads);
        assert_eq!([0.97, 0.98, 0.9995].map(|value| shown(value, true).len()), [3, 3, 2]);
        let width = marks(Content::Morph { value: 0.5, stem: false }, 20., 10.)[0].width.unwrap();
        assert!((width - 1.65).abs() <= 0.0001);
    }

    fn picture(model: RadialProgress, time: f64) -> Vec<Mark> {
        let icons = Icons { known: Vec::new(), cancel: None, offset: [0.; 2] };
        let mut scene = crate::display::Scene::default();
        let disc = Frame { x: 0., y: 0., width: model.diameter, height: model.diameter };
        let paint = (Paint::default(), Theme::standard(false));
        draw(model, time, false, &icons, Holes::default(), disc, &paint.0, &paint.1, Some(time), &mut scene.pen(7, 3));
        drawn(&scene)
    }

    fn moment(mut low: f64, mut high: f64, is_before: impl Fn(f64) -> bool) -> f64 {
        for _ in 0..60 {
            let middle = (low + high) / 2.;
            if is_before(middle) { low = middle } else { high = middle }
        }
        low
    }

    fn model(diameter: f64, line_width: f64) -> RadialProgress {
        let mut model = RadialProgress::default();
        (model.diameter, model.line_width, model.scale) = (diameter, line_width, 1.);
        model
    }

    fn asks(glyph: Glyph) -> RadialState {
        RadialState { glyph, ..Default::default() }
    }

    #[test]
    fn the_old_glyph_lies_under_the_new_one() {
        let mut swap = model(50., 2.);
        swap.set(asks(Glyph::Success), false, 0., false);
        let still = picture(swap, 0.5);
        assert_eq!(still, marks(Content::Glyph(Glyph::Success), 50., 21.));
        swap.set(asks(Glyph::Play), true, 1., false);
        let time = moment(1., swap.horizon(), |time| swap.frame(time).body.alpha < 0.75);
        let shown = picture(swap, time);
        let expected = [(Glyph::Success, 0.25, 0.7), (Glyph::Play, 0.75, 0.9)];
        assert_eq!(shown.len(), expected.len());
        for (mark, (glyph, alpha, scale)) in shown.iter().zip(expected) {
            let whole = posed(Content::Glyph(glyph), 50., 21., false, alpha, scale).0;
            assert!(near(&mark.points, &whole[0].points, 1e-6), "{mark:?}");
            assert!((mark.alpha - alpha).abs() <= 1e-6, "{mark:?}");
        }
        assert_eq!(picture(swap, 9.), marks(Content::Glyph(Glyph::Play), 50., 21.));
    }

    #[test]
    fn the_flowing_stem_is_the_last_mark_and_ends_in_the_ring() {
        let mut flow = model(51., 3.);
        flow.set(asks(Glyph::Remote), false, 0., false);
        flow.set(asks(Glyph::Fetching), true, 1., false);
        let end = flow.flow_track().unwrap().end();
        let stem = |target: f64| {
            let time = moment(1., end, |time| flow.frame(time).body.flow.is_some_and(|value| value < target));
            let mut shown = picture(flow, time);
            assert_eq!(shown.len(), 3, "{target} {shown:?}");
            shown.pop().unwrap()
        };
        let shown = [0., 0.5, 1.].map(stem);
        for (mark, width) in shown.iter().zip([2., 2.5, 3.]) {
            assert!((mark.width.unwrap() - width).abs() <= 1e-6, "{mark:?}");
        }
        let from = loom_motion::RadialProgressGlyphGeometry::arrow(51.).stem.from;
        assert!(near(&shown[0].points[..1], &[[from.x, from.y]], 1e-6));
        assert!(shown[2].points.len() > 2);
        for [x, y] in &shown[2].points {
            assert!(((x - 25.5).hypot(y - 25.) - 19.5).abs() <= 0.01, "{x} {y}");
        }
    }

    fn asked(kind: Glyph, progress: f64, force: bool, update: Option<i64>) -> Meter {
        Meter { state: RadialState { glyph: kind, progress, force }, update, ..download() }
    }

    fn read(kind: &str, icon: &str, progress: f64, force: bool) -> RadialState {
        use crate::session::Input;
        let (constants, mut arena) = (crate::binary::Constants::default(), crate::values::Arena::default());
        let given = [(0, Input::Text(kind)), (29, Input::Text(icon)), (118, Input::Double(progress)), (144, Input::Bool(force))];
        let props = given.map(|(key, value)| {
            let value = value.value(&constants, &mut arena).unwrap();
            EvaluatedProperty { key, value, action: None, binding: None }
        });
        Meter::read(Values { constants: &constants, arena: &arena }, &props).unwrap().state
    }

    #[test]
    fn progress_stays_between_empty_and_full() {
        assert_eq!(read("download", "", 1.5, true), RadialState { glyph: Glyph::Remote, progress: 1., force: true });
        assert_eq!(read("icon", "", -1., false), RadialState { glyph: Glyph::None, progress: 0., force: false });
    }

    #[test]
    fn the_first_state_appears_without_motion() {
        let mut motion = Motion::default();
        let mut moves = |meter: Meter, time| motion.sample(meter, 40., Grid::default(), Some(time), false).0.is_animating();
        assert!(!moves(asked(Glyph::Play, 0.5, false, None), 0.));
        assert!(moves(asked(Glyph::Remote, 0.6, false, None), 1.));
        assert!(!moves(Meter { animated: false, ..asked(Glyph::Play, 0.7, false, None) }, 5.));
    }

    #[test]
    fn the_same_state_is_kept_and_a_new_shape_only_repaints_it() {
        let mut motion = Motion::default();
        let mut sample = |meter: Meter, diameter, time| motion.sample(meter, diameter, Grid::default(), Some(time), false).0;
        let play = || asked(Glyph::Play, 0.5, false, None);
        sample(asked(Glyph::Remote, 0.5, false, None), 40., 0.);
        let changed = sample(play(), 40., 1.);
        let swap = *changed.swap_track().unwrap();
        for (meter, diameter) in [(play(), 40.), (Meter { animated: false, ..play() }, 40.), (Meter { width: 3., ..play() }, 40.), (play(), 50.)] {
            let width = meter.width;
            let shown = sample(meter, diameter, 1.05);
            assert_eq!((shown.diameter, shown.line_width, shown.swap_track()), (diameter, width, Some(&swap)));
        }
        assert_ne!(sample(asked(Glyph::Success, 0.5, false, None), 40., 1.1).swap_track(), Some(&swap));
    }

    #[test]
    fn every_part_of_a_state_and_its_update_number_count() {
        let mut motion = Motion::default();
        let mut sample = |glyph, force, update, time| motion.sample(asked(glyph, 0.5, force, update), 40., Grid::default(), Some(time), false).0;
        let mut started = |force, update, time| sample(Glyph::Fetching, force, update, time).ring().progress_track().map(|track| track.start);
        assert_eq!(started(false, Some(1), 0.), Some(0.));
        assert_eq!(started(false, Some(1), 0.01), Some(0.));
        assert_eq!(started(false, Some(2), 0.02), Some(0.02));
        assert_eq!(started(false, None, 0.03), Some(0.03));
        assert_eq!(started(true, None, 0.04), None);
        let mut swapped = |icon, time| sample(Glyph::Icon(icon), true, None, time).swap_track().map(|track| track.start);
        assert_eq!(swapped(1, 0.05), Some(0.05));
        assert_eq!(swapped(2, 0.06), Some(0.06));
        assert_eq!(swapped(2, 0.07), Some(0.06));
        assert!(Motion::default().sample(asked(Glyph::Icon(2), 0.5, true, None), 40., Grid::default(), Some(0.08), false).0.swap_track().is_none());
    }
}
