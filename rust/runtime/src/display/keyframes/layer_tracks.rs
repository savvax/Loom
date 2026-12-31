use super::host::{Plan, with_plan};
use super::*;
use crate::session::Input;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LayerSurface {
    pub colors: usize,
    pub pictures: usize,
    pub is_shape: bool,
    pub is_gradient: bool,
    pub is_contents: bool,
    pub mixes_color: bool,
}

#[derive(Default)]
pub struct LayerTrack {
    pub name: &'static str,
    pub path: &'static str,
    pub width: usize,
    pub values: Vec<f64>,
    pub times: Vec<f64>,
    pub curves: Vec<[f64; 4]>,
    pub whole: Option<[f64; 4]>,
    pub duration: f64,
    pub since: Option<f64>,
    pub delay: f64,
    pub offset: f64,
    pub additive: bool,
    pub fills_before: bool,
    pub fills_after: bool,
    pub stays: bool,
    pub repeats: bool,
    pub discrete: bool,
}

fn read<T>(input: Input<'_>, name: &str, read: impl FnOnce(Values<'_>, Value) -> Option<T>) -> Option<T> {
    let Input::Record(fields) = input else { return None };
    let constants = crate::binary::Constants::default();
    let mut arena = crate::values::Arena::default();
    let value = fields.iter().find(|field| field.0 == name)?.1.value(&constants, &mut arena).ok()?;
    read(Values { constants: &constants, arena: &arena }, value)
}

fn number(input: Input<'_>, name: &str) -> Option<f64> {
    read(input, name, |values, value| values.double(value))
}

fn flag(input: Input<'_>, name: &str) -> bool {
    read(input, name, |values, value| Some(truthy(values, value))).unwrap_or(false)
}

fn points(timing: Timing) -> [f64; 4] {
    timing.control_points().map(|point| f64::from(point as f32))
}

fn least(value: f64) -> f64 {
    if value >= 0. { value } else { 0. }
}

fn pairs(a: Option<&Vec<f64>>, b: Option<&Vec<f64>>) -> Option<Vec<f64>> {
    let (a, b) = (a?, b?);
    (a.len() == b.len()).then(|| a.iter().zip(b).flat_map(|(&a, &b)| [a, b]).collect())
}

fn channels(values: Values<'_>, plan: &Plan<'_>, surface: LayerSurface, is_absolute: bool) -> Vec<LayerTrack> {
    let numbers = |name| plan.numbers.iter().find(|track| track.0 == name).map(|track| &track.1);
    let params = |name| plan.params.iter().find(|track| track.0 == name).map(|track| &track.1);
    let lists = |name| plan.lists.iter().find(|track| track.0 == name).map(|track| track.1.iter());
    let track = |name, path, width, values| LayerTrack { name, path, width, values, ..Default::default() };
    let mut channels = Vec::new();
    if is_absolute {
        channels.extend(pairs(numbers("x"), numbers("y")).map(|places| track("position", "position", 2, places)));
        channels.extend(pairs(numbers("width"), numbers("height")).map(|sizes| {
            track("bounds", "bounds", 2, sizes.into_iter().map(least).collect())
        }));
    }
    let turns = lists("matrix")
        .map(|frames| frames.filter_map(|&frame| matrix(values, frame)).flat_map(|turn| turn.0).collect())
        .or_else(|| Some(numbers("scale")?.iter().flat_map(|&s| Matrix::affine(Affine([s, 0., 0., s, 0., 0.])).0).collect()));
    channels.extend(turns.map(|turns| track("transform", "transform", 16, turns)));
    if !is_absolute {
        for (name, is_across) in [("x", true), ("y", false)] {
            channels.extend(numbers(name).map(|offsets| LayerTrack {
                additive: true,
                ..track(name, "position", 2, offsets.iter().flat_map(|&by| if is_across { [by, 0.] } else { [0., by] }).collect())
            }));
        }
        for (name, path) in [("width", "bounds.size.width"), ("height", "bounds.size.height")] {
            channels.extend(numbers(name).map(|sizes| track(name, path, 1, sizes.clone())));
        }
    }
    for name in ["cornerRadius", "opacity"] {
        channels.extend(numbers(name).map(|items| track(name, name, 1, items.clone())));
    }
    if surface.mixes_color {
        let path = if surface.is_shape { "fillColor" } else { "backgroundColor" };
        channels.extend(params("color").map(|parts| track("color", path, 1, parts.clone())));
    }
    if !surface.is_gradient { return channels }
    channels.extend(pairs(params("endX"), params("endY")).map(|ends| track("endPoint", "endPoint", 2, ends)));
    let stops = lists("gradientStops").filter(|_| surface.colors > 0).and_then(|frames| {
        let mut stops = Vec::new();
        for (index, &frame) in frames.enumerate() {
            let row = letters::list(values, Some(frame)).unwrap_or_default().iter();
            stops.extend(row.filter_map(|&stop| values.double(stop)).map(|stop| least(stop).min(1.)));
            if stops.len() != (index + 1) * surface.colors { return None }
        }
        Some(stops)
    });
    channels.extend(stops.map(|stops| track("gradientStops", "locations", surface.colors, stops)));
    channels
}

pub fn tracks(input: Input<'_>, surface: LayerSurface) -> Option<(usize, Vec<LayerTrack>)> {
    match surface {
        LayerSurface { is_contents: false, .. } => Some((0, run(input, surface)?)),
        LayerSurface { pictures: 0, .. } => Some((0, vec![fade(input)?])),
        _ => Some(pictures(input, surface.pictures - 1)),
    }
}

fn run(input: Input<'_>, surface: LayerSurface) -> Option<Vec<LayerTrack>> {
    number(input, "duration").filter(|&duration| duration > 0.)?;
    let (is_absolute, keeps) = (flag(input, "absolute"), flag(input, "keep"));
    let whole = read(input, "timelineCurve", timing).map(points);
    with_plan(input, |values, plan| {
        let mut tracks = channels(values, &plan, surface, is_absolute);
        tracks.retain(|track| track.values.len() >= 2 * track.width);
        let Plan { options, timing, .. } = plan;
        let is_alone = !is_absolute && tracks.len() == 1;
        let is_late = options.delay > 0. || options.since.is_some();
        for track in &mut tracks {
            let count = track.values.len() / track.width;
            let own = timing.iter().rfind(|own| own.0 == track.name).map(|own| own.1);
            track.curves = match (whole, own, options.curves.last()) {
                (Some(_), ..) => Vec::new(),
                (None, None, Some(&last)) => {
                    (0..count - 1).map(|at| points(*options.curves.get(at).unwrap_or(&last))).collect()
                }
                (None, own, _) => vec![points(own.unwrap_or(options.timing))],
            };
            track.times = options.times.clone().filter(|times| times.len() == count).unwrap_or_default();
            if is_alone { track.name = "" }
            (track.whole, track.duration) = (whole, options.duration);
            (track.since, track.delay) = (options.since, options.delay);
            (track.fills_before, track.fills_after, track.stays) = (is_late, keeps, keeps);
        }
        tracks
    })
}

fn fade(input: Input<'_>) -> Option<LayerTrack> {
    read(input, "transition", |values, value| (text(values, value) == Some("fade")).then_some(()))?;
    let duration = number(input, "duration").filter(|&duration| duration > 0.)?.min(60.);
    let whole = read(input, "curve", timing).map(points);
    Some(LayerTrack { path: "transition", width: 1, values: vec![0., 1.], whole, duration, ..Default::default() })
}

fn pictures(input: Input<'_>, last: usize) -> (usize, Vec<LayerTrack>) {
    let frame = read(input, "frame", |values, value| values.integer(value)).unwrap_or(0);
    let shown = usize::try_from(frame.max(0)).map_or(last, |frame| frame.min(last));
    let finite = |name| number(input, name).filter(|number| number.is_finite());
    let duration = finite("duration").filter(|&duration| last > 0 && duration > 0.);
    let track = duration.map(|duration| {
        let repeats = flag(input, "repeat");
        LayerTrack {
            path: "contents",
            width: 1,
            duration,
            since: finite("since"),
            offset: finite("offset").unwrap_or(0.),
            stays: repeats,
            repeats,
            discrete: true,
            ..Default::default()
        }
    });
    (shown, Vec::from_iter(track))
}
