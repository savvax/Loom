pub mod host;
pub mod layer_tracks;

use super::effects::{Shades, in_order};
use super::letters::{self, Fall, Letters, Moment, ShownLetters, Timeline};
use super::theme::{Ink, Rgba, Theme};
use super::timing::{MOST_FRAMES, MotionLimits, field, fields, text, timing, truthy};
use crate::layout::page::fingerprint;
use crate::layout::tree::Kind;
use crate::model::Value;
use crate::values::Values;
use loom_motion::policy::{PausedLoop, repeats_forever};
use loom_motion::transforms::{Affine, Matrix};
use loom_motion::{KeyframeClock, KeyframeOptions, Property, Segments, Timing, Track};
use std::sync::Arc;

const NAMES: [&str; 23] = [
    "opacity",
    "scale",
    "rotation",
    "x",
    "y",
    "width",
    "height",
    "scaleX",
    "scaleY",
    "shadowOpacity",
    "blur",
    "strokeStart",
    "strokeEnd",
    "lineDashPhase",
    "reveal",
    "lineWidth",
    "startAngle",
    "cornerRadius",
    "maskWidth",
    "maskHeight",
    "maskRadius",
    "maskX",
    "maskY",
];
const LISTS: [&str; 5] = ["path", "gradientColors", "gradientStops", "matrix", "maskRect"];

const MOST_STRETCH: f64 = 16.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Channel {
    Opacity,
    Scale,
    Rotation,
    X,
    Y,
    Width,
    Height,
    ScaleX,
    ScaleY,
    ShadowOpacity,
    Blur,
    StrokeStart,
    StrokeEnd,
    DashPhase,
    LineWidth,
    StartAngle,
    CornerRadius,
}

impl Channel {
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "opacity" => Self::Opacity,
            "scale" => Self::Scale,
            "rotation" => Self::Rotation,
            "x" => Self::X,
            "y" => Self::Y,
            "width" => Self::Width,
            "height" => Self::Height,
            "scaleX" => Self::ScaleX,
            "scaleY" => Self::ScaleY,
            "shadowOpacity" => Self::ShadowOpacity,
            "blur" => Self::Blur,
            "strokeStart" => Self::StrokeStart,
            "strokeEnd" => Self::StrokeEnd,
            "lineDashPhase" => Self::DashPhase,
            "lineWidth" => Self::LineWidth,
            "startAngle" => Self::StartAngle,
            "cornerRadius" => Self::CornerRadius,
            _ => return None,
        })
    }

    pub(crate) fn is_line(self) -> bool {
        matches!(self, Self::StrokeStart | Self::StrokeEnd | Self::DashPhase | Self::LineWidth)
    }

    #[inline(always)]
    pub(crate) const fn bit(self) -> u32 {
        1_u32 << (self as u8)
    }
}

pub(crate) const LINE_MASK: u32 =
    Channel::StrokeStart.bit() | Channel::StrokeEnd.bit() | Channel::DashPhase.bit() | Channel::LineWidth.bit();
pub(crate) const MOVES_MASK: u32 = Channel::Scale.bit()
    | Channel::ScaleX.bit()
    | Channel::ScaleY.bit()
    | Channel::Rotation.bit()
    | Channel::X.bit()
    | Channel::Y.bit()
    | Channel::Width.bit()
    | Channel::Height.bit()
    | Channel::CornerRadius.bit()
    | Channel::ShadowOpacity.bit();

#[derive(Clone, Debug, PartialEq)]
struct Numbers {
    channel: Channel,
    values: Vec<f64>,
    segments: Segments,
    peak: f64,
}

#[derive(Clone, Debug, PartialEq)]
struct Colors {
    is_foreground: bool,
    inks: Vec<Ink>,
    segments: Segments,
}

#[derive(Clone, Debug, PartialEq)]
struct Row<Item> {
    frames: Vec<Vec<Item>>,
    segments: Segments,
}

impl<Item: Copy + PartialEq> Row<Item> {
    fn new(frames: Vec<Vec<Item>>, segments: Segments) -> Option<Self> {
        let count = frames.first()?.len();
        (count > 0 && frames.iter().all(|frame| frame.len() == count)).then_some(Self { frames, segments })
    }

    fn sample(&self, progress: f64, count: usize) -> Option<(&[Item], &[Item], f64)> {
        let part = self.segments.sample(progress).filter(|part| part.fraction.is_finite())?;
        let [from, to] = [part.from, part.to].map(|at| self.frames[at].as_slice());
        (from.len() == count).then_some((from, to, part.fraction.clamp(0.0, 1.0)))
    }

    fn is_constant(&self) -> bool {
        self.frames.iter().all(|frame| *frame == self.frames[0])
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Gradients {
    colors: Option<Row<Ink>>,
    places: Option<Row<f64>>,
}

#[derive(Clone, Debug, PartialEq)]
struct Matrices {
    frames: Vec<Matrix>,
    offsets: [Option<Vec<f64>>; 2],
    segments: Segments,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextReveal {
    pub from: f64,
    pub to: f64,
    pub progress: f64,
}

impl TextReveal {
    pub fn steps(self, total: usize) -> (usize, usize, usize) {
        let clamped = |value: f64| {
            if value.is_finite() {
                value.round().clamp(0.0, total as f64) as usize
            } else {
                0
            }
        };
        let from = clamped(self.from);
        let to = clamped(self.to);
        (from, to, (from.abs_diff(to) / 256).max(1))
    }

    pub fn count(self, total: usize) -> usize {
        let (from, to, step) = self.steps(total);
        if from == to {
            return to;
        }
        let distance = from.abs_diff(to);
        let strides = (distance - 1) / step + 1;
        let len = strides + 1;
        let progress = if self.progress.is_finite() { self.progress.clamp(0.0, 1.0) } else { 0.0 };
        let index = ((progress * len as f64) as usize).min(len - 1);
        if index >= strides {
            to
        } else if from <= to {
            from + index * step
        } else {
            from - index * step
        }
    }
}

const KF_FOLLOWS: u8 = 1 << 0;
const KF_KEEPS_AWAKE: u8 = 1 << 1;
const KF_SIMPLE_TRACKS: u8 = 1 << 2;
const KF_IS_CONSTANT: u8 = 1 << 3;
const KF_HAS_REST: u8 = 1 << 4;
const KF_SAME_SEGMENTS: u8 = 1 << 5;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Keyframes {
    options: KeyframeOptions,
    numbers: Box<[Numbers]>,
    colors: Box<[Colors]>,
    gradients: Option<Box<Gradients>>,
    matrices: Option<Box<Matrices>>,
    pub(super) path: Option<Box<super::motion::path_motion::PathTrack>>,
    pub(super) rect_mask: Option<Box<super::rect_mask::RectMask>>,
    pub(super) round_mask: Option<Box<super::rect_mask::RoundMask>>,
    reveal: Option<Box<[f64; 2]>>,
    restart: u64,
    settle: f64,
    letters: Option<Box<Letters>>,
    pub(super) timeline: Option<Box<Timeline>>,
    pub(super) is_sampled: bool,
    pub(crate) is_partial: bool,
    pub(crate) drives_control: bool,
    flags: u8,
    channel_mask: u32,
}

impl Keyframes {
    #[inline(always)]
    fn has_flag(&self, bit: u8) -> bool {
        self.flags & bit != 0
    }

    #[inline(always)]
    fn set_flag(&mut self, bit: u8, value: bool) {
        if value {
            self.flags |= bit;
        } else {
            self.flags &= !bit;
        }
    }

    fn compute_flags(&mut self) {
        let mut mask = 0_u32;
        let mut has_rest = self.numbers.is_empty();
        for n in &self.numbers {
            mask |= n.channel.bit();
            if !has_rest {
                let keys = n.segments.keys();
                if n.values.len() != keys.len()
                    || keys.len() < 2
                    || keys[0] != 0.0
                    || keys[keys.len() - 1] != 1.0
                    || keys.windows(2).any(|w| !(w[0] <= w[1]))
                    || n.values.windows(2).any(|w| w[0] == w[1])
                {
                    has_rest = true;
                }
            }
        }
        self.channel_mask = mask;
        self.set_flag(KF_HAS_REST, has_rest);
        let same_segments = self.numbers.len() <= 1
            || self.numbers[1..].iter().all(|n| n.segments == self.numbers[0].segments);
        self.set_flag(KF_SAME_SEGMENTS, same_segments);
        let is_constant = self.compute_is_constant();
        self.set_flag(KF_IS_CONSTANT, is_constant);
    }

    pub(super) fn repeats(&self) -> bool {
        self.options.repeat_count > 1.0 && !self.turns() && !self.is_partial && !self.has_flag(KF_KEEPS_AWAKE)
    }

    pub(super) fn plays_in_window(&self, kind: Kind) -> bool {
        let stretches = |Numbers { values, peak, .. }: &Numbers| values.iter().all(|v| (f64::EPSILON..=MOST_STRETCH).contains(v)) && values.contains(peak);
        let plays = match (kind, &*self.numbers) {
            (Kind::Image, [Numbers { channel: Channel::Rotation, values, .. }]) => values.len() == 2 && values[0] != values[1],
            (Kind::Rect, [known @ Numbers { channel: Channel::ScaleX | Channel::ScaleY, values, .. }]) => values.len() == 2 && values[0] != values[1] && stretches(known),
            (Kind::Circle, tracks) => tracks.iter().all(|known| known.channel == Channel::Opacity || known.channel == Channel::Scale && stretches(known)),
            _ => false,
        };
        plays && self.colors.is_empty() && self.gradients.is_none() && self.letters.is_none()
            && self.options.repeat_count == f32::INFINITY && self.is_only_numbers() && self.plays_plainly()
    }

    pub(super) fn loops_forever(&self) -> bool {
        !self.is_sampled && repeats_forever(self.options.repeat_count, 0.0)
    }

    pub(super) fn matrix_keys(&self) -> Option<&[f64]> {
        Some(self.matrices.as_deref()?.segments.keys())
    }

    pub(super) fn plane_between(&self, from: usize, to: usize, fraction: f64, is_mirrored: bool) -> Option<Matrix> {
        let Matrices { frames, offsets, .. } = self.matrices.as_deref()?;
        let mut m = frames.get(from)?.interpolated(*frames.get(to)?, fraction).0;
        for at in [2, 6, 8, 9, 11, 14] { m[at] = 0.; }
        m[10] = 1.;
        for (axis, values) in offsets.iter().enumerate() {
            let Some(values) = values else { continue };
            let by = values[from] + (values[to] - values[from]) * fraction;
            let by = if axis == 0 && is_mirrored { -by } else { by };
            for row in [0, 4, 12] { m[row + axis] += by * m[row + 3]; }
        }
        Some(Matrix(m))
    }

    pub(super) fn plane(&self, progress: f64, is_mirrored: bool) -> Option<Matrix> {
        let part = self.matrices.as_deref()?.segments.sample(progress)?;
        self.plane_between(part.from, part.to, part.fraction, is_mirrored)
    }

    pub(super) fn turns(&self) -> bool {
        self.matrices.is_some()
    }

    pub(super) fn commit_delay(&self) -> f64 {
        if self.options.since.is_some() || self.options.is_global { 0. } else { self.options.delay.max(0.) }
    }

    pub(super) fn plays_plainly(&self) -> bool {
        self.has_flag(KF_SIMPLE_TRACKS) && !self.has_flag(KF_KEEPS_AWAKE)
            && self.path.as_ref().is_none_or(|path| path.segments.covers_all())
            && self.gradients.as_ref().is_none_or(|tracks| {
                tracks.colors.as_ref().is_none_or(|row| row.segments.covers_all())
                    && tracks.places.as_ref().is_none_or(|row| row.segments.covers_all())
            }) && !self.is_constant()
            && self.numbers.iter().all(|n| n.segments.covers_all() && n.values.iter().all(|v| v.is_finite()))
    }

    pub(super) fn tracks(&self) -> impl Iterator<Item = (Channel, &[f64], &Segments)> {
        self.numbers.iter().map(|n| (n.channel, n.values.as_slice(), &n.segments))
    }

    pub(super) fn is_timed(&self) -> bool {
        self.is_sampled || self.letters.is_some()
    }

    pub(super) fn moves_shape(&self) -> bool {
        self.path.is_some() || self.channel_mask & LINE_MASK != 0
    }

    pub(super) fn follows_timeline(&self) -> bool {
        self.has_flag(KF_FOLLOWS)
    }

    pub(super) fn only_drives_control(&self) -> bool {
        const BENDS_MASK: u32 = Channel::LineWidth.bit() | Channel::DashPhase.bit() | Channel::StartAngle.bit();
        self.drives_control && !self.is_partial && self.gradients.is_none() && self.channel_mask & BENDS_MASK == 0
    }

    pub(super) fn shades(&self) -> bool {
        self.gradients.is_some()
    }

    pub(super) fn shades_gradient(&self, shades: &Shades) -> bool {
        let count = shades.given.as_deref().unwrap_or(&shades.stops).len();
        self.gradients.as_ref().is_some_and(|tracks| {
            tracks.colors.as_ref().is_some_and(|row| row.frames[0].len() == count)
                || tracks.places.as_ref().is_some_and(|row| row.frames[0].len() == count)
        })
    }

    pub(super) fn shades_angle(&self) -> bool {
        self.channel_mask & Channel::StartAngle.bit() != 0
    }

    pub(super) fn reveals(&self) -> bool {
        self.reveal.is_some()
    }

    pub(super) fn reveal_at(&self, progress: f64) -> Option<TextReveal> {
        let &[from, to] = self.reveal.as_deref()?;
        Some(TextReveal { from, to, progress })
    }

    pub(super) fn last_window(&self, size: [f64; 2]) -> Option<super::rect_mask::Window> {
        self.round_mask.as_ref().map(|mask| mask.sample(None, size))
    }

    pub(super) fn drop_letters(&mut self) {
        self.letters = None;
        let is_constant = self.compute_is_constant();
        self.set_flag(KF_IS_CONSTANT, is_constant);
    }

    pub(super) fn masks(&self) -> bool {
        self.rect_mask.is_some() || self.round_mask.is_some()
    }

    pub(super) fn is_only_numbers(&self) -> bool {
        self.has_flag(KF_SIMPLE_TRACKS) && !self.turns() && !self.masks() && self.path.is_none() && self.reveal.is_none() && !self.shades() && !self.shades_angle()
    }

    #[inline(always)]
    pub(super) fn is_constant(&self) -> bool {
        self.has_flag(KF_IS_CONSTANT)
    }

    fn compute_is_constant(&self) -> bool {
        !self.is_partial
            && self.letters.is_none()
            && self.matrices.is_none()
            && self.path.is_none()
            && self.rect_mask.is_none()
            && self.round_mask.is_none()
            && self.reveal.is_none()
            && self.gradients.as_ref().is_none_or(|gradients| {
                gradients.colors.as_ref().is_none_or(Row::is_constant) && gradients.places.as_ref().is_none_or(Row::is_constant)
            })
            && self.numbers.iter().all(|n| {
                n.values
                    .first()
                    .is_none_or(|first| n.values.iter().all(|v| v.to_bits() == first.to_bits()))
            })
            && self.colors.iter().all(|c| {
                c.inks
                    .first()
                    .is_none_or(|first| c.inks.iter().all(|ink| ink == first))
            })
    }

    pub(super) fn peaks(&self) -> impl Iterator<Item = (Channel, f64)> {
        self.numbers.iter().map(|n| (n.channel, n.peak))
    }

    #[inline]
    pub(super) fn animates_size(&self) -> bool {
        self.channel_mask & (Channel::Width.bit() | Channel::Height.bit()) != 0
    }

    #[inline]
    pub(super) fn animates_opacity(&self) -> bool {
        self.channel_mask & Channel::Opacity.bit() != 0
    }

    #[inline]
    pub(super) fn paints(&self) -> bool {
        const PAINTS_MASK: u32 =
            Channel::LineWidth.bit() | Channel::ShadowOpacity.bit() | Channel::Blur.bit() | Channel::StartAngle.bit();
        !self.colors.is_empty() || self.path.is_some() || self.channel_mask & PAINTS_MASK != 0
    }

    pub(crate) fn read(values: Values<'_>, theme: &mut Theme, value: Value, limits: &MotionLimits) -> Option<Self> {
        let found = fields(values, value)?;
        let list = |name: &str| match field(&found, name) {
            Some(Value::List(range)) => values.list(range).ok(),
            _ => None,
        };
        let frames = |name| host::frames(values, &found, name);
        let mut count = 0;
        let mut numbers = Vec::new();
        let mut masks = Vec::new();
        let mut reveal = None;
        let mut is_partial = false;
        let mut fall = field(&found, "fall").and_then(|fall| Fall::read(values, fall));
        let texts = match &mut fall {
            Some(fall) => std::mem::take(&mut fall.texts),
            None => list("text").map_or(Vec::new(), |items| letters::strings(values, items)),
        };
        if texts.len() >= 2 {
            count = texts.len();
        }
        for name in NAMES {
            let Some(played) = host::numbers(values, &found, name, &mut fall) else { continue };
            if played.len() < 2 {
                continue;
            }
            count = count.max(played.len());
            match Channel::named(name) {
                Some(channel) => numbers.push((name, channel, played)),
                None if name == "reveal" => {
                    if let (Some(&first), Some(&last)) = (played.first(), played.last()) {
                        reveal = Some(Box::new([first, last]));
                    }
                }
                None if name.starts_with("mask") => masks.push((name, played)),
                None => is_partial = true,
            }
        }
        let mut colors = Vec::new();
        for name in ["background", "foreground"] {
            let Some(list) = frames(name) else { continue };
            let named = list.iter().take(MOST_FRAMES).filter_map(|&v| text(values, v));
            let inks: Vec<Ink> = named.map(|name| theme.ink(name, true)).collect();
            if inks.len() >= 2 {
                count = count.max(inks.len());
                colors.push((name, inks));
            }
        }
        let mut shades = false;
        for name in LISTS {
            let frames = list(name).unwrap_or_default().iter().take(MOST_FRAMES);
            let kept = frames.filter(|&&frame| match name {
                "path" => text(values, frame).is_some(),
                "matrix" => matrix(values, frame).is_some(),
                _ => matches!(frame, Value::List(_)),
            }).count();
            if kept >= 2 {
                count = count.max(kept);
                shades |= matches!(name, "gradientColors" | "gradientStops");
            }
        }
        let mut drives_control = false;
        if let Some(params) = field(&found, "params").and_then(|params| fields(values, params)) {
            for (_, value) in params {
                let kept = host::parameters(values, value).count();
                if kept >= 2 {
                    count = count.max(kept);
                    drives_control = true;
                }
            }
        }
        drives_control |= list("events").unwrap_or_default().iter().take(MOST_FRAMES).any(|&event| {
            host::event(values, event).is_some()
        });
        let timeline = field(&found, "timeline").and_then(|timeline| Timeline::read(values, timeline));
        if count == 0 && !drives_control && timeline.is_none() {
            return None;
        }
        let (mut options, settle) = host::options(values, &found, &mut fall, count);
        let turns = list("matrix").unwrap_or_default().iter().take(MOST_FRAMES);
        let turns: Vec<_> = turns.filter_map(|&frame| matrix(values, frame)).collect();
        let settle = settle.min(limits.duration);
        let is_sampled = limits.samples
            && field(&found, "sampled").is_some_and(|value| truthy(values, value))
            && (options.since.is_some() || options.delay == 0.0)
            && !options.is_global
            && settle == 0.0
            && turns.len() < 2;
        limits.options(&mut options);
        let own_curve = |name| host::own_curve(values, &found, name);
        let segments = |name, count| Segments::new(count, &options, own_curve(name));
        let overshoot = |curve: Timing| {
            let [_, a, _, b] = curve.control_points();
            0.0_f64.max(-a).max(-b).max(a - 1.0).max(b - 1.0)
        };
        let extra = options.curves.iter().copied().map(overshoot).fold(overshoot(options.timing), f64::max);
        let mut numbers: Vec<_> = numbers
            .into_iter()
            .map(|(name, channel, played)| {
                let property = Property::named(name);
                let values: Vec<_> = played.iter().map(|&v| property.played(v, limits.blur)).collect();
                let own = own_curve(name);
                let segments = Segments::new(values.len(), &options, own);
                let largest = values.iter().map(|v| v.abs()).fold(0.0, f64::max);
                let peak = largest * (1.0 + 2.0 * own.map_or(extra, overshoot));
                Numbers { channel, segments, values, peak }
            })
            .collect();
        let colors: Box<[_]> = colors
            .into_iter()
            .map(|(name, inks)| Colors {
                is_foreground: name == "foreground",
                segments: segments(name, inks.len()),
                inks,
            })
            .collect();
        let rows = |name: &str| {
            let frames = list(name).unwrap_or_default().iter().take(MOST_FRAMES);
            let frames: Vec<_> = frames.filter_map(|&frame| letters::list(values, Some(frame))).collect();
            (frames.len() >= 2).then_some(frames)
        };
        let gradients = shades.then(|| {
            let colors = rows("gradientColors").and_then(|rows| {
                let segments = segments("gradientColors", rows.len());
                let inks = rows.into_iter().map(|row| {
                    let mut inks: Vec<_> = row.iter()
                        .map(|&color| text(values, color).map_or(Ink::NONE, |name| theme.ink(name, true)))
                        .collect();
                    if let [ink] = inks[..] {
                        inks.push(ink);
                    }
                    inks
                });
                Row::new(inks.collect(), segments)
            });
            let places = rows("gradientStops").and_then(|rows| {
                let segments = segments("gradientStops", rows.len());
                let place = |&at: &Value| values.double(at).filter(|at| at.is_finite()).unwrap_or(0.0);
                Row::new(rows.into_iter().map(|row| row.iter().map(place).collect()).collect(), segments)
            });
            Box::new(Gradients { colors, places })
        });
        let matrices = (turns.len() >= 2).then(|| {
            let offsets = [Channel::X, Channel::Y].map(|channel| {
                let along = |numbers: &Numbers| numbers.channel == channel && numbers.values.len() == turns.len();
                Some(numbers.remove(numbers.iter().position(along)?).values)
            });
            Matrices { segments: segments("matrix", turns.len()), offsets, frames: turns }
        });
        let mut path = None;
        if let Some(items) = list("path").filter(|items| items.len() >= 2) {
            let items = &items[..items.len().min(MOST_FRAMES)];
            let names = items.iter().map(|&v| text(values, v)).collect::<Option<Vec<_>>>();
            path = names.and_then(|names| super::motion::path_motion::PathTrack::new(
                names.into_iter(), segments("path", items.len()),
            ));
            is_partial |= path.is_none();
        }
        let rect_mask = list("maskRect").filter(|items| items.len() >= 2).map(|items| {
            let items = &items[..items.len().min(MOST_FRAMES)];
            super::rect_mask::RectMask::new(values, items, segments("maskRect", items.len()))
        });
        let round_mask = (!masks.is_empty()).then(|| {
            let curve = field(&found, "maskCurve").and_then(|value| text(values, value));
            super::rect_mask::RoundMask::new(
                masks.into_iter().map(|(name, values)| (name, segments(name, values.len()), values)),
                curve.and_then(|curve| match curve {
                    "continuous" => Some(true),
                    "circular" => Some(false),
                    _ => None,
                }),
                field(&found, "maskInvert").is_some_and(|value| truthy(values, value)),
            )
        });
        let restart = field(&found, "restart").map_or(0, |value| fingerprint(values, value).unwrap_or(1));
        let mut letters = (texts.len() >= 2).then(|| Letters::new(texts, options.times.as_ref()));
        if is_sampled
            && let Some(letters) = &mut letters
            && let Some(copies) = field(&found, "copies")
            && let Some(y) = numbers.iter().find(|numbers| numbers.channel == Channel::Y)
        {
            letters.copy(values, copies, fall.as_ref(), y.values.len(), &y.segments, theme);
        }
        let plain = matrices.as_ref().is_none_or(|track| {
            track.segments.covers_all()
                && track.segments.keys().windows(2).enumerate().all(|(i, pair)| {
                    pair[0] < pair[1] && track.segments.curve(i).is_none_or(|[a,b,c,d]| a == b && c == d)
                })
                && numbers.iter().all(|n| n.channel == Channel::Opacity)
                && track.frames.iter().all(|m| {
                    let [a, b, _, d, e, f, _, h, _, _, _, _, _, _, _, w] = m.0;
                    w == 1. && a * f - b * e > 0. && d.abs() < 1. && h.abs() < 1.
                })
        }) && colors.is_empty() && !is_partial && !drives_control
            && rect_mask.as_ref().is_none_or(|mask| mask.can_play() && reveal.is_none())
            && round_mask.as_ref().is_none_or(|mask| mask.can_play() && reveal.is_none() && rect_mask.is_none());
        let mut flags = 0_u8;
        if plain && letters.is_none() && timeline.is_none() && !is_sampled {
            flags |= KF_SIMPLE_TRACKS;
        }
        if is_sampled && options.repeat_count == 0.0 && !options.autoreverse {
            flags |= KF_FOLLOWS;
        }
        if ["params", "events", "copies", "timeline"].into_iter().any(|key| {
            field(&found, key).is_some_and(|value| value != Value::Null)
        }) {
            flags |= KF_KEEPS_AWAKE;
        }
        let mut made = Self {
            letters: letters.map(Box::new),
            timeline: timeline.map(Box::new),
            is_sampled,
            is_partial,
            drives_control,
            settle,
            options,
            numbers: numbers.into(),
            colors,
            gradients,
            matrices: matrices.map(Box::new),
            rect_mask: rect_mask.map(Box::new),
            round_mask: round_mask.map(Box::new),
            reveal,
            path: path.map(Box::new),
            restart,
            flags,
            channel_mask: 0,
        };
        made.compute_flags();
        Some(made)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Playing {
    pub source: Arc<Keyframes>,
    clock: KeyframeClock,
    pause: PausedLoop,
    media_offset: f64,
    is_over: bool,
    has_line: bool,
    has_dash: bool,
}

impl Playing {
    pub(super) fn tween(channel: Channel, values: [f64; 2], start: f64, options: KeyframeOptions) -> Self {
        let segments = Segments::new(2, &options, None);
        let peak = values[0].abs().max(values[1].abs());
        let mut made = Keyframes {
            numbers: Box::new([Numbers { channel, values: values.into(), segments, peak }]),
            options,
            flags: KF_SIMPLE_TRACKS,
            ..Keyframes::default()
        };
        made.compute_flags();
        let source = Arc::new(made);
        Self::new(&source, channel.is_line(), channel == Channel::DashPhase, start, 0., |t| t)
    }

    pub fn new(source: &Arc<Keyframes>, has_line: bool, has_dash: bool, now: f64, media_offset: f64, local: impl Fn(f64) -> f64) -> Self {
        let clock = KeyframeClock::new(&source.options, now, media_offset, local);
        Self { source: source.clone(), clock, pause: PausedLoop::default(), media_offset, is_over: false, has_line, has_dash }
    }

    pub fn follow(&mut self, pauses: bool, now: f64) {
        self.pause.follow(pauses && self.source.loops_forever(), now);
    }

    pub fn is_paused(&self) -> bool {
        self.pause.is_paused()
    }

    fn plays(&self, channel: Channel) -> bool {
        !channel.is_line() || self.has_line && (channel != Channel::DashPhase || self.has_dash)
    }

    pub fn move_on(&mut self, by: f64) {
        self.clock.move_on(by);
    }

    pub fn goes_as(&self, other: &Self) -> bool {
        self.clock == other.clock && self.pause == other.pause && (Arc::ptr_eq(&self.source, &other.source) || self.source == other.source)
    }

    pub(super) fn media_start(&self) -> Option<f64> {
        let options = &self.source.options;
        if let Some(since) = options.since {
            let origin = since - self.media_offset + options.delay - options.offset;
            return (self.clock.origin() == origin).then_some(since + options.delay - options.offset);
        }
        (!options.is_global && options.delay == 0. && options.offset == 0. && self.pause == PausedLoop::default()).then_some(0.)
    }

    pub fn timing(&self) -> [f64; 4] {
        let options = &self.source.options;
        let repeats = if options.repeat_count >= 1.0 { options.repeat_count } else { 1.0 };
        [self.clock.origin(), self.clock.duration(), f64::from(u8::from(options.autoreverse)), f64::from(repeats)]
    }

    pub(super) fn end(&self) -> f64 {
        self.clock.end()
    }

    pub fn ends(&self) -> bool {
        self.end().is_finite()
    }

    pub fn is_past(&self, now: f64) -> bool {
        self.clock.end() <= self.pause.time(now) && !self.source.is_timed()
    }

    pub fn progress(&self, now: f64) -> Option<f64> {
        self.delayed_progress(now, 0.)
    }

    pub fn delayed_progress(&self, played: f64, delay: f64) -> Option<f64> {
        let held = if self.is_paused() { delay } else { 0. };
        self.clock.progress(self.pause.time(played) - held)
    }

    pub fn moment(&mut self, timeline: Option<Timeline>, own: Option<f64>, now: f64) -> Option<Moment> {
        let Some(timeline) = timeline else {
            return own.filter(|_| !self.is_over).map(Moment::Own);
        };
        let moment = timeline.moment(self.clock.duration(), now, self.media_offset).filter(|_| !self.is_over);
        self.is_over = moment.is_none();
        moment
    }

    pub fn letters(&self, own: Option<f64>, moment: Option<Moment>, has_own_text: bool, opacity: f64) -> Option<ShownLetters> {
        let is_sampled = self.source.is_sampled && !has_own_text;
        let moment = if is_sampled { moment } else { own.map(Moment::Own) }?;
        Some(self.source.letters.as_ref()?.shown(moment, is_sampled, opacity))
    }

    pub fn sampled(&self, channel: Channel, moment: Moment) -> Option<f64> {
        let numbers = self.source.numbers.iter().find(|numbers| numbers.channel == channel)?;
        moment.value(Track { values: &numbers.values, segments: &numbers.segments })
    }

    pub fn next_letter(&self, own: Option<f64>, now: f64) -> Option<f64> {
        let source = &self.source;
        let quiet = !source.has_flag(KF_FOLLOWS) && source.numbers.is_empty() && source.colors.is_empty() && !source.shades() && !source.reveals();
        let letters = source.letters.as_ref().filter(|_| quiet)?;
        self.clock.wait(letters.next(own?), self.pause.time(now))
    }

    pub fn value(&self, channel: Channel, progress: f64) -> Option<f64> {
        let numbers = self.source.numbers.iter().find(|numbers| numbers.channel == channel)?;
        let value = Track { values: &numbers.values, segments: &numbers.segments }.value(progress);
        value.is_finite().then_some(value)
    }

    pub(super) fn visit_values(
        &self,
        progress: f64,
        sees: impl Fn(Channel) -> bool,
        mut visit: impl FnMut(Channel, f64),
    ) -> bool {
        let mut seen_any = false;
        let mut seen_mask = 0_u32;
        let same_segments = self.source.has_flag(KF_SAME_SEGMENTS);
        let mut shared_segment = None;
        for numbers in &self.source.numbers {
            let channel = numbers.channel;
            if !self.plays(channel) || !sees(channel) {
                continue;
            }
            seen_any = true;
            let bit = channel.bit();
            if seen_mask & bit != 0 {
                continue;
            }
            seen_mask |= bit;
            let track = Track { values: &numbers.values, segments: &numbers.segments };
            let value = if same_segments {
                let seg = *shared_segment.get_or_insert_with(|| numbers.segments.sample(progress));
                track.value_in(seg)
            } else {
                track.value(progress)
            };
            if value.is_finite() {
                visit(channel, value);
            }
        }
        seen_any
    }

    #[inline]
    pub fn matrix(&self, progress: f64) -> Option<Matrix> {
        let Matrices { frames, segments, .. } = self.source.matrices.as_deref()?;
        let part = segments.sample(progress)?;
        Some(frames[part.from].interpolated(frames[part.to], part.fraction))
    }

    #[inline]
    pub(super) fn slide_with_matrix(&self, turn: &mut super::motion::Turn, progress: f64) {
        let Some(Matrices { offsets, segments, .. }) = self.source.matrices.as_deref() else { return };
        for (offset, values) in turn.offset.iter_mut().zip(offsets) {
            if let Some(values) = values {
                *offset += Track { values, segments }.value(progress);
            }
        }
    }

    #[inline]
    pub fn window(&self, progress: Option<f64>, size: [f64; 2]) -> Option<super::rect_mask::Window> {
        match &self.source.round_mask {
            Some(mask) => Some(mask.sample(progress, size)),
            None => self.source.rect_mask.as_ref()?.sample(progress),
        }
    }

    #[inline]
    pub fn reveal(&self, progress: Option<f64>) -> Option<TextReveal> {
        self.source.reveal_at(progress.unwrap_or(1.0))
    }

    #[inline(always)]
    pub fn has_channel(&self, channel: Channel) -> bool {
        self.source.channel_mask & channel.bit() != 0
    }

    #[inline(always)]
    pub fn has_any_mask(&self, mask: u32) -> bool {
        self.source.channel_mask & mask != 0
    }

    pub fn has(&self, seen: impl Fn(Channel) -> bool) -> bool {
        self.source.numbers.iter().any(|numbers| seen(numbers.channel))
    }

    pub fn color(&self, is_shape: bool, progress: f64, theme: &Theme) -> Option<Rgba> {
        let find = |foreground| self.source.colors.iter().find(|colors| colors.is_foreground == foreground);
        let colors = if is_shape { find(true).or_else(|| find(false)) } else { find(false) }?;
        let part = colors.segments.sample(progress).filter(|part| part.fraction.is_finite())?;
        let [from, to] = [part.from, part.to].map(|at| theme.color(colors.inks[at], "text"));
        Some(if part.fraction <= 0.0 {
            from
        } else if part.fraction >= 1.0 {
            to
        } else {
            mixed_premultiplied(from, to, part.fraction)
        })
    }

    pub(super) fn gradient_rows(&self, lag: f64, shades: &Shades, theme: &Theme) -> Vec<[f64; 7]> {
        let [start, duration, reverses, repeats] = self.timing();
        let head = |channel, count| [7., channel, count as f64, start + lag, duration, reverses, repeats];
        let mut rows = Vec::new();
        let mut track = |channel, segments: &Segments, width, value: &dyn Fn(usize, usize) -> [f64; 7]| {
            if width != shades.stops.len() { return; }
            rows.push(head(channel, segments.keys().len()));
            for (i, &key) in segments.keys().iter().enumerate() {
                let [a, b, c, d] = segments.curve(i).unwrap_or([0., 0., 1., 1.]);
                rows.push([8., key, width as f64, a, b, c, d]);
                rows.extend((0..width).map(|j| value(i, j)));
            }
        };
        if let Some(gradients) = &self.source.gradients {
            if let Some(colors) = &gradients.colors {
                track(9., &colors.segments, colors.frames[0].len(), &|i, j| {
                    let [r, g, b, a] = theme.color(colors.frames[i][j], "clear");
                    [0., r, g, b, a, 0., 0.]
                });
            }
            if let Some(places) = &gradients.places {
                track(10., &places.segments, places.frames[0].len(), &|i, j| {
                    [places.frames[i][j], 0., 0., 0., 0., 0., 0.]
                });
            }
        }
        if let super::Shape::Conic { center: [x, y], .. } = shades.shape
            && let Some(turn) = self.source.numbers.iter().find(|n| n.channel == Channel::StartAngle)
        {
            let first = rows.len();
            rows.push(head(11., 0));
            let point = |time, angle: f64| [8., time, x + angle.cos() / 2., y + angle.sin() / 2., 0., 1., 1.];
            rows.push(point(0., turn.values[0]));
            for (i, segment) in turn.values.windows(2).enumerate() {
                let (from, to) = (turn.segments.keys()[i], turn.segments.keys()[i + 1]);
                let minimum = if turn.segments.curve(i).is_some() { 8 } else { 1 };
                let arc = (segment[1] - segment[0]).abs();
                let count = ((arc * 24. / std::f64::consts::TAU).ceil() as usize).clamp(minimum, 256);
                for step in 1..=count {
                    let time = if step == count { to } else { from + (to - from) * step as f64 / count as f64 };
                    let angle = self.value(Channel::StartAngle, time).unwrap_or(segment[1]);
                    rows.push(point(time, angle));
                }
            }
            rows[first][2] = (rows.len() - first - 1) as f64;
        }
        rows
    }

    pub fn stops(&self, progress: f64, shades: &Shades, theme: &Theme, into: &mut Vec<(f64, Rgba)>) -> Option<()> {
        let gradients = self.source.gradients.as_ref()?;
        let given = shades.given.as_deref().unwrap_or(&shades.stops);
        let colors = gradients.colors.as_ref().and_then(|row| row.sample(progress, given.len()));
        let places = gradients.places.as_ref().and_then(|row| row.sample(progress, given.len()));
        if colors.is_none() && places.is_none() {
            return None;
        }
        let first = into.len();
        let color = |ink| theme.color(ink, "clear");
        into.extend(given.iter().enumerate().map(|(at, &(place, ink))| {
            let place = places.map_or(place, |(from, to, by)| from[at] + (to[at] - from[at]) * by);
            let shown = colors.map_or_else(|| color(ink), |(from, to, by)| {
                let (from, to) = (color(from[at]), color(to[at]));
                std::array::from_fn(|part| from[part] + (to[part] - from[part]) * by)
            });
            (place, shown)
        }));
        in_order(&mut into[first..]);
        Some(())
    }

    #[inline(always)]
    pub fn has_colors(&self, is_shape: bool) -> bool {
        !self.source.colors.is_empty() && self.source.colors.iter().any(|colors| !colors.is_foreground || is_shape)
    }

    #[inline(always)]
    pub fn moves(&self, stroked_path: bool) -> bool {
        let source = &self.source;
        !source.is_sampled && !source.turns() && !self.is_still()
            && (source.channel_mask & MOVES_MASK != 0 || self.moves_line() || stroked_path && source.path.is_some())
    }

    #[inline(always)]
    pub fn moves_line(&self) -> bool {
        if !self.has_line {
            return false;
        }
        let mask = if self.has_dash { LINE_MASK } else { LINE_MASK & !Channel::DashPhase.bit() };
        self.source.channel_mask & mask != 0
    }

    #[inline(always)]
    pub fn is_still(&self) -> bool {
        self.source.is_constant() && self.clock.end().is_infinite()
    }

    #[cfg(test)]
    fn rest_reference(&self, now: f64, seen: impl Fn(Channel) -> bool) -> Option<f64> {
        let time = self.pause.time(now);
        if self.source.is_constant() && self.clock.end().is_finite() {
            return Some((self.clock.end() - time).max(0.0));
        }
        let elapsed = self.clock.elapsed(time);
        if !self.source.is_partial && elapsed < 0.0 && elapsed.is_finite() {
            return Some(-elapsed);
        }
        let progress = self.clock.progress(time)?;
        self.rest_with_progress(time, progress, seen)
    }

    #[inline(always)]
    pub fn rest_at(&self, now: f64, progress: f64, seen: impl Fn(Channel) -> bool) -> Option<f64> {
        let time = self.pause.time(now);
        if self.source.is_constant() && self.clock.end().is_finite() {
            return Some((self.clock.end() - time).max(0.0));
        }
        let elapsed = self.clock.elapsed(time);
        if !self.source.is_partial && elapsed < 0.0 && elapsed.is_finite() {
            return Some(-elapsed);
        }
        if !self.source.has_flag(KF_HAS_REST) && progress >= 0.0 && progress < 1.0 {
            return None;
        }
        self.rest_with_progress(time, progress, seen)
    }

    #[inline(never)]
    fn rest_with_progress(&self, now: f64, progress: f64, seen: impl Fn(Channel) -> bool) -> Option<f64> {
        if !self.source.is_only_numbers() || !self.source.numbers.iter().all(|numbers| self.plays(numbers.channel) && seen(numbers.channel)) {
            return None;
        }
        let mut end = 1.0_f64;
        for numbers in &self.source.numbers {
            let track = Track { values: &numbers.values, segments: &numbers.segments };
            end = end.min(track.rest(progress)?);
        }
        self.clock.wait(end, now)
    }
}

fn matrix(values: Values<'_>, frame: Value) -> Option<Matrix> {
    let Value::List(range) = frame else { return None };
    let numbers = values.list(range).ok()?;
    let is_finite = |&number: &Value| values.double(number).is_some_and(f64::is_finite);
    if !numbers.iter().all(is_finite) {
        return None;
    }
    super::effects::matrix_of(numbers.len(), |at| values.double(numbers[at]).unwrap_or(0.0))
}

pub(crate) fn mixed_premultiplied(from: Rgba, to: Rgba, by: f64) -> Rgba {
    let alpha = from[3] + (to[3] - from[3]) * by;
    if !(alpha > 0.0) {
        return [0.0; 4];
    }
    let part = |at: usize| {
        let (a, b) = (from[at] * from[3], to[at] * to[3]);
        (a + (b - a) * by) / alpha
    };
    [part(0), part(1), part(2), alpha]
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Settling {
    pub moved: u16,
    pub duration: f64,
    pub since: f64,
    pub opacity: f64,
    pub scale: [f64; 2],
    pub angle: f64,
    pub offset: [f64; 2],
}

impl Settling {
    const CHANNELS: [Channel; 7] = [
        Channel::Opacity,
        Channel::Scale,
        Channel::ScaleX,
        Channel::ScaleY,
        Channel::Rotation,
        Channel::X,
        Channel::Y,
    ];

    pub fn leaving(source: &Keyframes, now: f64) -> Option<Self> {
        let moved = source.numbers.iter().filter(|numbers| Self::CHANNELS.contains(&numbers.channel));
        let mut moved = moved.fold(0, |all, numbers| all | 1 << numbers.channel as u16);
        if let Some(matrices) = &source.matrices {
            for (values, channel) in matrices.offsets.iter().zip([Channel::X, Channel::Y]) {
                moved |= u16::from(values.is_some()) << channel as u16;
            }
        }
        (source.settle > 0.0 && moved != 0).then_some(Self {
            moved,
            duration: source.settle,
            since: now,
            opacity: 1.0,
            scale: [1.0; 2],
            angle: 0.0,
            offset: [0.0; 2],
        })
    }

    pub fn moves(&self, channel: Channel) -> bool {
        self.moved & 1 << channel as u16 != 0
    }

    pub fn share(&self, now: f64) -> Option<f64> {
        let elapsed = now - self.since;
        (elapsed < self.duration).then(|| (elapsed / self.duration).max(0.0))
    }
}

#[derive(Clone)]
pub struct ExitOpacity {
    keys: Option<Playing>,
    base: super::motion::Track<f64>,
    initial: f64,
}

impl ExitOpacity {
    pub(super) fn capture_ref(keys: Option<&Playing>, base: &super::motion::Track<f64>, time: f64) -> Option<Self> {
        let initial = match keys {
            Some(track) => track.value(Channel::Opacity, track.progress(time)?)?,
            None => base.value(time),
        }.clamp(0., 1.);
        (initial > 0.001).then(|| Self { keys: keys.cloned(), base: base.clone(), initial })
    }

    pub(super) fn unseen(track: Playing) -> Self {
        Self { keys: Some(track), base: super::motion::Track::new(1.), initial: 1. }
    }

    pub fn factor(&self, time: f64) -> f32 {
        let keyed = self.keys.as_ref().and_then(|track| track.value(Channel::Opacity, track.progress(time)?));
        (keyed.unwrap_or_else(|| self.base.value(time)).clamp(0., 1.) / self.initial) as f32
    }
}

#[derive(Clone)]
pub struct ExitScale {
    track: Playing,
    initial: f64,
    center: [f64; 2],
}

impl ExitScale {
    pub(super) fn capture_ref(track: &Playing, time: f64, center: [f64; 2]) -> Option<Self> {
        const SCALE_AXES: u32 = Channel::ScaleX.bit() | Channel::ScaleY.bit();
        if !center.iter().all(|v| v.is_finite()) || track.has_any_mask(SCALE_AXES) {
            return None;
        }
        let initial = track.value(Channel::Scale, track.progress(time)?)?;
        (initial > 0.).then(|| Self { track: track.clone(), initial, center })
    }

    pub fn sample(&self, time: f64) -> Option<(f64, [f64; 2])> {
        let scale = self.track.value(Channel::Scale, self.track.progress(time)?)?;
        let factor = scale / self.initial;
        (factor.is_finite() && factor >= 0.).then_some((factor, self.center))
    }
}

#[cfg(test)]
fn read_tracks(fields: &[(&str, crate::session::Input<'_>)], limits: &MotionLimits) -> Keyframes {
    let constants = crate::binary::Constants::default();
    let mut arena = crate::values::Arena::default();
    let value = crate::session::Input::Record(fields).value(&constants, &mut arena).unwrap();
    let values = Values { constants: &constants, arena: &arena };
    Keyframes::read(values, &mut Theme::standard(false), value, limits).unwrap()
}

#[test]
fn played_tracks_apply_their_limits_and_skip_empty_values() {
    use crate::session::Input::{Int, List, Text};

    let fields = [
        ("x", List(&[Int(0), Int(4)])),
        ("xCurve", Text("easeIn")),
        ("y", List(&[Int(1), Int(2), Int(3)])),
        ("blur", List(&[Int(-4), Int(900)])),
        ("lineWidth", List(&[Int(-2), Int(7)])),
        ("strokeEnd", List(&[Int(-2), Int(7)])),
        ("lineDashPhase", List(&[Int(-2), Int(7)])),
        ("opacity", List(&[])),
    ];
    let frames = read_tracks(&fields, &MotionLimits::TRUSTED);
    let track = |channel| {
        frames.tracks().find(|t| t.0 == channel).map(|(_, values, segments)| Track { values, segments })
    };
    assert_eq!(track(Channel::X).unwrap().values, [0., 4.]);
    assert_eq!(track(Channel::Y).unwrap().values, [1., 2., 3.]);
    assert_eq!(track(Channel::Blur).unwrap().values, [0., 200.]);
    assert_eq!(track(Channel::LineWidth).unwrap().values, [0., 7.]);
    assert_eq!(track(Channel::StrokeEnd).unwrap().values, [0., 1.]);
    assert_eq!(track(Channel::DashPhase).unwrap().values, [-2., 7.]);
    assert_eq!(track(Channel::Y).unwrap().value(0.25), 1.5);
    assert!(track(Channel::Opacity).is_none());
    assert!(track(Channel::Scale).is_none());
    assert!(track(Channel::X).unwrap().value(0.5) < 1.5);
    assert_eq!(track(Channel::Blur).unwrap().value(0.5), 100.);
    let limited = read_tracks(&fields, &MotionLimits { blur: 30., ..MotionLimits::TRUSTED });
    assert_eq!(limited.tracks().find(|t| t.0 == Channel::Blur).unwrap().1, [0., 30.]);
}

#[test]
fn matrices_take_only_the_offsets_with_the_same_number_of_values() {
    use crate::session::Input::{Int, List};

    let identity = List(&[Int(1), Int(0), Int(0), Int(1), Int(0), Int(0)]);
    let frames = read_tracks(&[
        ("x", List(&[Int(0), Int(4)])),
        ("y", List(&[Int(1), Int(2), Int(3)])),
        ("matrix", List(&[identity, identity])),
    ], &MotionLimits::TRUSTED);
    assert!(!frames.tracks().any(|t| t.0 == Channel::X));
    assert_eq!(frames.tracks().find(|t| t.0 == Channel::Y).unwrap().1, [1., 2., 3.]);
}

#[test]
fn departing_opacity_continues_from_the_captured_phase() {
    let playing = departure_track(Channel::Opacity);
    let fade = ExitOpacity::capture_ref(Some(&playing), &super::motion::Track::new(0.25), 11.).unwrap();
    assert_eq!(fade.factor(11.), 1.);
    assert_eq!(fade.factor(11.5), 0.5);
    assert_eq!(fade.factor(12.5), 1.5);
    assert_eq!(fade.factor(16.5), 0.5);
}

#[cfg(test)]
fn departure_track(channel: Channel) -> Playing {
    let options = KeyframeOptions { duration: 2., repeat_count: 3., ..Default::default() };
    Playing::tween(channel, [1., 0.], 10., options)
}

#[test]
fn departing_scale_keeps_the_original_pivot_and_clock() {
    let center = [49.5, 33.];
    let track = departure_track(Channel::Scale);
    assert!(ExitScale::capture_ref(&track, 11., [f64::NAN, 0.]).is_none());
    let zoom = ExitScale::capture_ref(&track, 11., center).unwrap();
    assert_eq!(zoom.sample(11.), Some((1., center)));
    assert_eq!(zoom.sample(11.5), Some((0.5, center)));
    assert_eq!(zoom.sample(12.5), Some((1.5, center)));
}

#[test]
fn text_reveal_counts_match_swift_stride_steps() {
    let forward = |progress| TextReveal { from: 0., to: 10., progress }.count(10);
    assert_eq!(forward(0.0), 0);
    assert_eq!(forward(0.5), 5);
    assert_eq!(forward(1.0), 10);
    let reverse = |progress| TextReveal { from: 10., to: 0., progress }.count(10);
    assert_eq!(reverse(0.0), 10);
    assert_eq!(reverse(0.5), 5);
    assert_eq!(reverse(1.0), 0);
    assert_eq!(TextReveal { from: 5., to: 5., progress: 0.4 }.count(10), 5);
    assert_eq!(TextReveal { from: -4., to: 99., progress: 1.0 }.count(12), 12);
    assert_eq!(TextReveal { from: 0., to: 10., progress: 0.5 }.count(0), 0);
    assert_eq!(TextReveal { from: 0., to: 600., progress: 0.0 }.count(600), 0);
    assert_eq!(TextReveal { from: 0., to: 600., progress: 0.5 }.count(600), 300);
    assert_eq!(TextReveal { from: 0., to: 600., progress: 1.0 }.count(600), 600);
}

#[test]
fn rest_at_matches_reference_for_continuous_flat_and_constant_tracks() {
    let continuous_opts = KeyframeOptions {
        duration: 1.2,
        repeat_count: f32::INFINITY,
        delay: 0.2,
        ..Default::default()
    };
    let continuous = Playing::tween(Channel::Opacity, [0.3, 1.0], 10.0, continuous_opts);
    assert!(!continuous.source.has_flag(KF_HAS_REST));
    assert!(continuous.has_channel(Channel::Opacity));
    assert!(!continuous.has_channel(Channel::Scale));
    for time in [10.0, 10.1, 10.2, 10.5, 11.399, 11.4, 12.0] {
        if let Some(progress) = continuous.progress(time) {
            assert_eq!(
                continuous.rest_at(time, progress, |_| true),
                continuous.rest_reference(time, |_| true),
                "mismatch at time {time}"
            );
        }
    }

    let flat_opts = KeyframeOptions { duration: 2.0, repeat_count: 1.0, ..Default::default() };
    let segments = Segments::new(3, &flat_opts, None);
    let mut flat_keys = Keyframes {
        numbers: Box::new([Numbers {
            channel: Channel::Scale,
            values: vec![0.5, 0.5, 1.0],
            segments,
            peak: 1.0,
        }]),
        options: flat_opts,
        flags: KF_SIMPLE_TRACKS,
        ..Keyframes::default()
    };
    flat_keys.compute_flags();
    assert!(flat_keys.has_flag(KF_HAS_REST));
    let flat = Playing::new(&Arc::new(flat_keys), false, false, 5.0, 0.0, |t| t);
    for time in [5.0, 5.25, 6.0, 6.5, 7.0] {
        if let Some(progress) = flat.progress(time) {
            assert_eq!(
                flat.rest_at(time, progress, |_| true),
                flat.rest_reference(time, |_| true),
                "flat mismatch at time {time}"
            );
        }
    }

    let const_opts = KeyframeOptions { duration: 1.0, repeat_count: 2.0, ..Default::default() };
    let constant = Playing::tween(Channel::Opacity, [0.8, 0.8], 2.0, const_opts);
    assert!(constant.source.is_constant());
    let progress = constant.progress(2.5).unwrap();
    assert_eq!(constant.rest_at(2.5, progress, |_| true), constant.rest_reference(2.5, |_| true));
}

#[test]
fn visit_values_shared_segment_matches_per_channel_value() {
    let opts = KeyframeOptions {
        duration: 1.0,
        timing: Timing::Preset(loom_motion::Preset::EaseInOut),
        ..Default::default()
    };
    let shared_seg = Segments::new(3, &opts, None);
    let mut shared_keys = Keyframes {
        numbers: Box::new([
            Numbers { channel: Channel::Opacity, values: vec![0.2, 1.0, 0.4], segments: shared_seg.clone(), peak: 1.0 },
            Numbers { channel: Channel::Scale, values: vec![0.8, 1.2, 0.9], segments: shared_seg, peak: 1.2 },
        ]),
        options: opts.clone(),
        flags: KF_SIMPLE_TRACKS,
        ..Keyframes::default()
    };
    shared_keys.compute_flags();
    assert!(shared_keys.has_flag(KF_SAME_SEGMENTS));
    let playing = Playing::new(&Arc::new(shared_keys), false, false, 0.0, 0.0, |t| t);
    for progress in [0.0, 0.13, 0.5, 0.77, 1.0] {
        let mut visited = Vec::new();
        assert!(playing.visit_values(progress, |_| true, |c, v| visited.push((c, v))));
        assert_eq!(visited.len(), 2);
        for (channel, value) in visited {
            assert_eq!(value.to_bits(), playing.value(channel, progress).unwrap().to_bits());
        }
    }

    let diff_seg_a = Segments::new(2, &opts, None);
    let diff_seg_b = Segments::new(3, &opts, None);
    let mut diff_keys = Keyframes {
        numbers: Box::new([
            Numbers { channel: Channel::Opacity, values: vec![0.2, 1.0], segments: diff_seg_a, peak: 1.0 },
            Numbers { channel: Channel::Scale, values: vec![0.8, 1.2, 0.9], segments: diff_seg_b, peak: 1.2 },
        ]),
        options: opts,
        flags: KF_SIMPLE_TRACKS,
        ..Keyframes::default()
    };
    diff_keys.compute_flags();
    assert!(!diff_keys.has_flag(KF_SAME_SEGMENTS));
    let diff_playing = Playing::new(&Arc::new(diff_keys), false, false, 0.0, 0.0, |t| t);
    for progress in [0.0, 0.37, 0.81, 1.0] {
        let mut visited = Vec::new();
        assert!(diff_playing.visit_values(progress, |_| true, |c, v| visited.push((c, v))));
        for (channel, value) in visited {
            assert_eq!(value.to_bits(), diff_playing.value(channel, progress).unwrap().to_bits());
        }
    }
}

#[cfg(test)]
pub(super) fn settling_from_tracks(tracks: &[&str], settle: f64, maximum_duration: f64) -> Option<Settling> {
    use crate::session::Input;

    let samples = [Input::Int(0), Input::Int(1)];
    let mut fields = vec![("settle", Input::Double(settle)), ("duration", Input::Double(1.0))];
    for &track in tracks {
        fields.push((track, Input::List(&samples)));
    }
    let limits = MotionLimits { duration: maximum_duration, ..MotionLimits::TRUSTED };
    let frames = read_tracks(&fields, &limits);
    Settling::leaving(&frames, 0.0)
}

#[test]
fn only_transform_and_opacity_tracks_settle() {
    let tracks = ["y", "width", "opacity", "cornerRadius", "scaleX"];
    let settling = settling_from_tracks(&tracks, 0.5, f64::INFINITY).unwrap();
    let moving: Vec<_> = Settling::CHANNELS.into_iter().filter(|&channel| settling.moves(channel)).collect();
    assert_eq!(moving, [Channel::Opacity, Channel::ScaleX, Channel::Y]);
    assert!(settling.moves(Channel::ScaleX));
    assert!(!settling.moves(Channel::Width));
}

#[test]
fn nothing_settles_without_time_or_a_matching_track() {
    assert!(settling_from_tracks(&["x"], 0.0, f64::INFINITY).is_none());
    assert!(settling_from_tracks(&["x"], -1.0, f64::INFINITY).is_none());
    assert!(settling_from_tracks(&["width", "blur"], 1.0, f64::INFINITY).is_none());
    let limited = settling_from_tracks(&["x"], 1.0, 0.0);
    assert_eq!(limited.and_then(|settling| settling.share(0.0)), None);
}

#[test]
fn settling_takes_the_limited_time_and_returns_linearly() {
    let settling = settling_from_tracks(&["x"], 4.0, 2.0).unwrap();
    assert_eq!(settling.duration, 2.0);
    assert_eq!(settling.share(-1.0), Some(0.0));
    assert_eq!(settling.share(0.0), Some(0.0));
    assert_eq!(settling.share(0.5), Some(0.25));
    assert_eq!(settling.share(2.0), None);
}

#[test]
fn sizes_corners_and_the_end_of_a_stroke_are_read_as_given() {
    use crate::session::Input::{Double, Int, List};

    let frames = read_tracks(&[
        ("width", List(&[Int(10), Int(20)])),
        ("height", List(&[Int(5), Int(6)])),
        ("cornerRadius", List(&[Int(1), Int(2)])),
        ("opacity", List(&[Int(0), Double(1.5)])),
        ("strokeEnd", List(&[Double(-0.5), Double(0.25), Double(1.5)])),
        ("duration", Int(1)),
    ], &MotionLimits::TRUSTED);
    let values = |channel| frames.tracks().find(|track| track.0 == channel).map(|track| track.1);
    assert_eq!(values(Channel::Width).unwrap(), [10., 20.]);
    assert_eq!(values(Channel::Height).unwrap(), [5., 6.]);
    assert_eq!(values(Channel::CornerRadius).unwrap(), [1., 2.]);
    assert_eq!(values(Channel::Opacity).unwrap(), [0., 1.5]);
    assert_eq!(values(Channel::StrokeEnd).unwrap(), [0., 0.25, 1.]);
}

#[test]
fn the_host_limits_length_repeats_delay_and_blur() {
    use crate::session::Input::{Bool, Int, List};

    let limits = MotionLimits { duration: 3., repeats: 5., blur: 20., ..MotionLimits::TRUSTED };
    let read = |delay, repeat| {
        read_tracks(&[
            ("opacity", List(&[Int(0), Int(1)])),
            ("blur", List(&[Int(0), Int(90)])),
            ("duration", Int(4)),
            ("repeat", repeat),
            ("autoreverse", Bool(true)),
            ("delay", Int(delay)),
        ], &limits)
    };
    let frames = read(60, Bool(true));
    let options = &frames.options;
    assert_eq!((options.duration, options.repeat_count, options.delay), (3., 5., 3.));
    assert!(options.autoreverse && options.since.is_none());
    assert_eq!(frames.tracks().find(|track| track.0 == Channel::Blur).unwrap().1, [0., 20.]);
    let short = read(1, Int(1));
    assert_eq!((short.options.repeat_count, short.options.delay), (1., 1.));
}

#[test]
fn key_times_apply_only_to_tracks_with_as_many_values() {
    use crate::session::Input::{Double, Int, List};

    let frames = read_tracks(&[
        ("opacity", List(&[Int(0), Int(1), Int(0)])),
        ("cornerRadius", List(&[Int(0), Int(8)])),
        ("x", List(&[Int(0), Int(4), Int(8)])),
        ("times", List(&[Int(0), Double(0.2), Int(1)])),
    ], &MotionLimits::TRUSTED);
    let keys = |channel| frames.tracks().find(|track| track.0 == channel).unwrap().2.keys();
    assert_eq!(keys(Channel::Opacity), [0., 0.2, 1.]);
    assert_eq!(keys(Channel::X), [0., 0.2, 1.]);
    assert_eq!(keys(Channel::CornerRadius), [0., 1.]);
}

#[test]
fn only_tracks_of_a_mask_cut_the_view() {
    use crate::session::Input::{Int, List};

    let read = |name| read_tracks(&[(name, List(&[Int(0), Int(40)]))], &MotionLimits::TRUSTED);
    let masked = read("maskWidth");
    assert_eq!(masked.last_window([100., 60.]).unwrap().frame.width, 40.);
    assert_eq!(masked.tracks().count(), 0);
    for name in ["x", "opacity"] {
        assert!(read(name).last_window([100., 60.]).is_none());
    }
}
