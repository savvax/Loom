pub use super::letters::grid;
use super::*;
use crate::session::Input;
use loom_motion::KeyframeTimeline;

type Fields<'a> = Vec<(&'a str, Value)>;

pub struct Event<'a> {
    pub at: f64,
    pub name: &'a str,
    pub arguments: &'a [Value],
}

#[derive(Default)]
pub struct Plan<'a> {
    pub numeric: bool,
    pub numbers: Vec<(&'a str, Vec<f64>)>,
    pub colors: Vec<(&'a str, Vec<Value>)>,
    pub lists: Vec<(&'a str, Vec<Value>)>,
    pub texts: Vec<Arc<str>>,
    pub params: Vec<(&'a str, Vec<f64>)>,
    pub events: Vec<Event<'a>>,
    pub restart: Option<Value>,
    pub timeline: Option<(f64, KeyframeTimeline)>,
    pub copies: Option<letters::CopySettings>,
    pub options: KeyframeOptions,
    pub timing: Vec<(&'a str, Timing)>,
    pub settle: f64,
    pub continuous: bool,
    pub circular: bool,
    pub invert: bool,
    pub sampled: bool,
}

fn alias(name: &'static str) -> &'static str {
    match name {
        "lineDashPhase" => "dashPhase",
        "foreground" => "color",
        _ => name,
    }
}

pub(super) fn frames<'a>(
    values: Values<'a>,
    found: &Fields<'a>,
    name: &'static str,
) -> Option<&'a [Value]> {
    letters::list(
        values,
        field(found, name).or_else(|| {
            let alternate = alias(name);
            if alternate == name {
                None
            } else {
                field(found, alternate)
            }
        }),
    )
}

pub(super) fn numbers(
    values: Values<'_>,
    found: &Fields<'_>,
    name: &'static str,
    fall: &mut Option<Fall>,
) -> Option<Vec<f64>> {
    let fallen = fall.as_mut().and_then(|f| match name {
        "opacity" => Some(std::mem::take(&mut f.opacity)),
        "y" => Some(std::mem::take(&mut f.y)),
        _ => None,
    });
    fallen.or_else(|| {
        Some(
            frames(values, found, name)?
                .iter()
                .take(MOST_FRAMES)
                .filter_map(|&v| values.double(v))
                .collect(),
        )
    })
}

pub(super) fn own_curve(
    values: Values<'_>,
    found: &Fields<'_>,
    name: &'static str,
) -> Option<Timing> {
    let key = format!("{name}Curve");
    let value = match field(found, &key) {
        None | Some(Value::Null) if alias(name) != name => {
            field(found, &format!("{}Curve", alias(name)))
        }
        value => value,
    };
    value.and_then(|item| timing(values, item))
}

pub(super) fn options(
    values: Values<'_>,
    found: &Fields<'_>,
    fall: &mut Option<Fall>,
    count: usize,
) -> (KeyframeOptions, f64) {
    let list = |name: &str| letters::list(values, field(found, name));
    let number = |name: &str| field(found, name).and_then(|value| values.double(value));
    let finite = |name: &str| number(name).filter(|v| v.is_finite() && *v > 0.0);
    let curve = |name: &str| field(found, name).and_then(|value| timing(values, value));
    let times = fall
        .as_mut()
        .map(|fall| std::mem::take(&mut fall.times))
        .or_else(|| {
            list("times").map(|list| {
                list.iter()
                    .filter_map(|&v| values.double(v))
                    .collect::<Vec<_>>()
            })
        });
    let since = finite("since");
    let phase = field(found, "phase").and_then(|value| text(values, value));
    let options = KeyframeOptions {
        times: positions(times, count),
        duration: bound(number("duration").unwrap_or(1.0), 0.01, 60.0),
        repeat_count: match field(found, "repeat") {
            Some(Value::Bool(true)) => f32::INFINITY,
            Some(Value::Bool(false)) | None => 0.0,
            Some(value) => values.double(value).unwrap_or(0.0).clamp(0.0, 1e6) as f32,
        },
        autoreverse: field(found, "autoreverse").is_some_and(|value| truthy(values, value)),
        delay: number("delay").filter(|delay| *delay > 0.0).unwrap_or(0.0),
        timing: curve("curve").unwrap_or(Timing::LINEAR),
        curves: list("curves").map_or(Vec::new(), |list| {
            let each = list.iter().take(MOST_FRAMES);
            each.map(|&value| timing(values, value).unwrap_or(Timing::LINEAR))
                .collect()
        }),
        since,
        is_global: since.is_none() && phase == Some("global"),
        offset: finite("offset").map_or(0.0, |offset| offset.min(3600.0)),
    };
    (
        options,
        finite("settle").map_or(0.0, |settle| settle.min(60.0)),
    )
}

pub(super) fn parameters(values: Values<'_>, value: Value) -> impl Iterator<Item = f64> + '_ {
    letters::list(values, Some(value))
        .unwrap_or_default()
        .iter()
        .take(MOST_FRAMES)
        .filter_map(move |&v| values.double(v))
        .filter(|v| v.is_finite())
}

pub(super) fn event(values: Values<'_>, item: Value) -> Option<Event<'_>> {
    let e = fields(values, item)?;
    let name = text(values, field(&e, "name")?)?;
    let at = field(&e, "at")
        .and_then(|v| values.double(v))
        .unwrap_or(0.)
        .max(0.)
        .min(1.);
    let arguments = letters::list(values, field(&e, "args"))
        .or_else(|| letters::list(values, field(&e, "arguments")))
        .unwrap_or_default();
    Some(Event {
        at,
        name,
        arguments,
    })
}

fn bound(value: f64, low: f64, high: f64) -> f64 {
    if value.is_nan() {
        high
    } else {
        value.clamp(low, high)
    }
}

fn positions(times: Option<Vec<f64>>, count: usize) -> Option<Vec<f64>> {
    times.filter(|t| t.len() == count).map(|mut times| {
        for t in &mut times {
            *t = bound(*t, 0., 1.);
        }
        times
    })
}

fn numeric(input: Input<'_>) -> Option<Plan<'_>> {
    let Input::Record(fields) = input else {
        return None;
    };
    let mut plan = Plan::default();
    let mut count = 0;
    let mut times = None;
    let number = |v: &Input<'_>| match v {
        Input::Int(n) => Some(*n as f64),
        Input::Double(n) => Some(*n),
        _ => None,
    };
    for &(name, value) in fields {
        match (name, value) {
            ("duration", n) => plan.options.duration = bound(number(&n)?, 0.01, 60.),
            ("curve", Input::Text(s)) => {
                plan.options.timing = super::super::timing::named_timing(s)?
            }
            ("delay", n) => plan.options.delay = number(&n)?.max(0.),
            ("autoreverse", Input::Bool(reverse)) => plan.options.autoreverse = reverse,
            ("times", Input::List(items)) => {
                times = Some(items.iter().map(number).collect::<Option<Vec<_>>>()?)
            }
            (key, Input::List(items)) if NAMES.contains(&key) => {
                let track = items
                    .iter()
                    .take(MOST_FRAMES)
                    .map(number)
                    .collect::<Option<Vec<_>>>()?;
                if track.len() >= 2 {
                    count = count.max(track.len());
                    plan.numbers.push((key, track));
                }
            }
            _ => return None,
        }
    }
    if count == 0 {
        return None;
    }
    plan.numeric = true;
    plan.options.times = positions(times, count);
    Some(plan)
}

pub fn with_plan<T>(
    input: Input<'_>,
    only_copies: bool,
    run: impl FnOnce(Values<'_>, Plan<'_>) -> T,
) -> Option<T> {
    let constants = crate::binary::Constants::default();
    let mut arena = crate::values::Arena::default();
    if !only_copies && let Some(plan) = numeric(input) {
        return Some(run(
            Values {
                constants: &constants,
                arena: &arena,
            },
            plan,
        ));
    }
    let value = input.value(&constants, &mut arena).ok()?;
    let values = Values {
        constants: &constants,
        arena: &arena,
    };
    let mut plan = Plan::default();
    if only_copies {
        plan.copies = Some(letters::CopySettings::read(values, value, None, None)?);
        return Some(run(values, plan));
    }
    let found = fields(values, value)?;
    let get = |name: &str| field(&found, name);
    let list = |name| {
        letters::list(values, get(name))
            .unwrap_or_default()
            .iter()
            .take(MOST_FRAMES)
            .copied()
    };
    let mut fall = get("fall").and_then(|v| Fall::read(values, v));
    let mut count = 0;
    let mut note = |name, n| {
        if n < 2 {
            return false;
        }
        count = count.max(n);
        if let Some(timing) = own_curve(values, &found, name) {
            plan.timing.push((name, timing));
        }
        true
    };
    for name in NAMES {
        if let Some(track) =
            numbers(values, &found, name, &mut fall).filter(|v| note(name, v.len()))
        {
            plan.numbers.push((name, track));
        }
    }
    for name in ["background", "foreground"] {
        let Some(items) = frames(values, &found, name) else {
            continue;
        };
        let kept: Vec<_> = items
            .iter()
            .take(MOST_FRAMES)
            .copied()
            .filter(|&v| text(values, v).is_some())
            .collect();
        if note(name, kept.len()) {
            plan.colors.push((name, kept));
        }
    }
    for name in LISTS {
        let kept: Vec<_> = list(name)
            .filter(|&v| match name {
                "path" => text(values, v).is_some(),
                "matrix" | "maskRect" => letters::list(values, Some(v)).is_some_and(|items| {
                    let valid = if name == "maskRect" {
                        items.len() == 4
                    } else {
                        matches!(items.len(), 6 | 16)
                    };
                    valid
                        && items
                            .iter()
                            .all(|&n| values.double(n).is_some_and(f64::is_finite))
                }),
                _ => matches!(v, Value::List(_)),
            })
            .collect();
        if note(name, kept.len()) {
            plan.lists.push((name, kept));
        }
    }
    if let Some(fall) = fall.as_mut() {
        if note("text", fall.texts.len()) {
            plan.texts = std::mem::take(&mut fall.texts);
        }
    } else {
        let items: Vec<_> = list("text")
            .filter(|&v| text(values, v).is_some())
            .collect();
        if note("text", items.len()) {
            plan.lists.push(("text", items));
        }
    }
    if let Some(params) = get("params").and_then(|p| fields(values, p)) {
        for (name, v) in params {
            let kept: Vec<_> = parameters(values, v).collect();
            if kept.len() >= 2 {
                count = count.max(kept.len());
                plan.params.push((name, kept));
            }
        }
    }
    plan.events = list("events").filter_map(|v| event(values, v)).collect();
    plan.events.sort_by(|a, b| a.at.total_cmp(&b.at));
    plan.timeline = get("timeline")
        .and_then(|v| Timeline::read(values, v))
        .map(|v| (v.since, v.plan));
    if count == 0 && plan.events.is_empty() && plan.timeline.is_none() {
        return None;
    }
    plan.copies =
        get("copies").and_then(|v| letters::CopySettings::read(values, v, fall.as_ref(), None));
    (plan.options, plan.settle) = options(values, &found, &mut fall, count);
    let mask = get("maskCurve").and_then(|v| text(values, v));
    plan.continuous = mask == Some("continuous");
    plan.circular = mask == Some("circular");
    plan.invert = get("maskInvert").is_some_and(|v| truthy(values, v));
    plan.sampled = get("sampled").is_some_and(|v| truthy(values, v));
    plan.restart = get("restart");
    Some(run(values, plan))
}

#[cfg(test)]
mod tests {
    use super::*;
    use loom_motion::Preset;

    fn parsed_options(x: &[Input<'_>], curves: &[Input<'_>]) -> KeyframeOptions {
        let fields = [("x", Input::List(x)), ("curves", Input::List(curves))];
        with_plan(Input::Record(&fields), false, |_, plan| plan.options).unwrap()
    }

    #[test]
    fn track_overrides_and_last_segment_fallback() {
        let mut options = parsed_options(
            &[Input::Int(0), Input::Int(10)],
            &[Input::Text("linear"), Input::Text("easeIn")],
        );
        let own = Some(Timing::Preset(Preset::EaseOut));
        let ease_out = Some([0., 0., f64::from(0.58_f32), 1.]);
        let ease_in = Some([f64::from(0.42_f32), 0., 1., 1.]);
        let x = Segments::new(3, &options, own);
        let y = Segments::new(4, &options, None);
        assert_eq!([x.curve(0), x.curve(1)], [ease_out; 2]);
        assert_eq!([y.curve(0), y.curve(1), y.curve(2)], [None, ease_in, ease_in]);
        assert_eq!(Segments::new(2, &options, None).curve(0), None);
        let segments = Segments::new(2, &options, own);
        let track = Track { values: &[0., 10.], segments: &segments };
        assert!(track.value(0.5) > 5.);
        options.curves.clear();
        assert_eq!(options.timing, Timing::LINEAR);
        assert_eq!(Segments::new(1, &options, None).curve(0), None);
    }

    #[test]
    fn every_segment_keeps_its_own_curve() {
        let x: Vec<_> = (0..=100).map(Input::Int).collect();
        let mut curves = [Input::Text("linear"); 100];
        curves[99] = Input::Text("easeIn");
        let options = parsed_options(&x, &curves);
        assert_eq!(options.curves.len(), 100);
        assert_eq!(options.curves[..99], [Timing::LINEAR; 99]);
        assert_eq!(options.curves[99], Timing::Preset(Preset::EaseIn));
    }

    #[test]
    fn curves_stop_at_the_keyframe_limit() {
        let options = parsed_options(
            &[Input::Int(0), Input::Int(1)],
            &[Input::Text("easeIn"); MOST_FRAMES + 1],
        );
        assert_eq!(options.curves.len(), MOST_FRAMES);
    }

    #[test]
    fn a_record_of_the_host_keeps_its_tracks_and_times() {
        use Input::{Double, Int, List};
        let numbers = |fields: &[(&str, Input<'_>)]| {
            with_plan(Input::Record(fields), false, |_, plan| {
                plan.numbers.into_iter().map(|(name, values)| (name.to_owned(), values)).collect::<Vec<_>>()
            })
        };
        let named = |tracks: &[(&str, &[f64])]| Some(tracks.iter().map(|&(name, values)| (name.to_owned(), values.to_vec())).collect());
        let fade = ("opacity", List(&[Int(0), Int(1)]));
        assert_eq!(numbers(&[fade, ("duration", Double(0.2))]), named(&[("opacity", &[0., 1.])]));
        assert!(numbers(&[("opacity", List(&[Int(1)])), ("duration", Int(1))]).is_none());
        assert!(with_plan(List(&[Int(0), Int(1)]), false, |_, _| ()).is_none());
        assert_eq!(
            numbers(&[("x", List(&[Int(3), Int(0)])), ("y", List(&[Int(30), Int(-4)])), ("duration", Double(0.2))]),
            named(&[("x", &[3., 0.]), ("y", &[30., -4.])])
        );
        let sizes = [
            ("width", List(&[Int(10), Int(20)])),
            ("height", List(&[Int(5), Int(6)])),
            ("cornerRadius", List(&[Int(1), Int(2)])),
            ("opacity", List(&[Int(0), Double(1.5)])),
            ("duration", Int(1)),
        ];
        assert_eq!(
            numbers(&sizes),
            named(&[("width", &[10., 20.]), ("height", &[5., 6.]), ("cornerRadius", &[1., 2.]), ("opacity", &[0., 1.5])])
        );
        let timed = [
            ("opacity", List(&[Int(0), Int(1), Int(0)])),
            ("x", List(&[Int(0), Int(1)])),
            ("times", List(&[Int(0), Double(0.3), Int(1)])),
            ("duration", Int(1)),
        ];
        let options = with_plan(Input::Record(&timed), false, |_, plan| plan.options).unwrap();
        assert_eq!(options.times.as_deref(), Some(&[0., 0.3, 1.][..]));
        assert_eq!(Segments::new(3, &options, None).keys(), [0., 0.3, 1.]);
        assert_eq!(Segments::new(2, &options, None).keys(), [0., 1.]);
    }

    #[test]
    fn a_record_of_the_host_keeps_its_lists_and_its_parameters() {
        use Input::{Double, Int, List};
        let params = [("color", List(&[Int(0), Double(0.5), Int(1)])), ("endX", List(&[Int(0), Int(1)])), ("endY", List(&[Int(0), Int(2)]))];
        let fields = [
            ("matrix", List(&[List(&[Int(1), Int(0), Int(0), Int(1), Int(0), Int(0)]), List(&[Int(2), Int(0), Int(0), Int(2), Int(3), Int(4)])])),
            ("scale", List(&[Int(5), Int(6)])),
            ("params", Input::Record(&params)),
            ("gradientStops", List(&[List(&[Int(0), Int(-1)]), List(&[Double(0.5), Int(3)])])),
            ("duration", Double(0.9)),
        ];
        with_plan(Input::Record(&fields), false, |values, plan| {
            let rows = |name| -> Vec<Vec<f64>> {
                let (_, rows) = plan.lists.iter().find(|list| list.0 == name).unwrap();
                rows.iter().map(|&row| letters::list(values, Some(row)).unwrap().iter().map(|&v| values.double(v).unwrap()).collect()).collect()
            };
            assert_eq!(rows("matrix"), [[1., 0., 0., 1., 0., 0.], [2., 0., 0., 2., 3., 4.]]);
            assert_eq!(rows("gradientStops"), [[0., -1.], [0.5, 3.]]);
            assert_eq!(plan.numbers, [("scale", vec![5., 6.])]);
            assert_eq!(plan.params, [("color", vec![0., 0.5, 1.]), ("endX", vec![0., 1.]), ("endY", vec![0., 2.])]);
            assert_eq!(plan.options.duration, 0.9);
        })
        .unwrap();
        let unwanted = [("matrix", List(&[List(&[Int(1), Int(0), Int(0), Int(1), Int(0), Int(0)]), List(&[Int(1)])])), ("duration", Int(1))];
        assert!(with_plan(Input::Record(&unwanted), false, |_, _| ()).is_none());
    }

    #[test]
    fn a_record_of_the_host_starts_when_it_says_so() {
        let begin = |extra: &[(&'static str, Input<'static>)]| {
            let mut fields = vec![("opacity", Input::List(&[Input::Int(0), Input::Int(1)])), ("duration", Input::Int(1))];
            fields.extend_from_slice(extra);
            with_plan(Input::Record(&fields), false, |_, plan| (plan.options.delay, plan.options.since)).unwrap()
        };
        assert_eq!(begin(&[]), (0., None));
        assert_eq!(begin(&[("delay", Input::Double(0.1))]), (0.1, None));
        assert_eq!(begin(&[("since", Input::Int(12))]), (0., Some(12.)));
    }
}
