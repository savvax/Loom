#![forbid(unsafe_code)]

use loom_compiler::{Record, Value};
use loom_runtime::display::layer_tracks::{LayerSurface, LayerTrack, tracks};
use loom_tools::runner::values::with_inputs;

fn numbers(items: &[f64]) -> Value {
    Value::list(items.iter().copied().map(Value::Double).collect())
}

fn same(found: &Value, wanted: &Value) -> bool {
    match (found, wanted) {
        (Value::Double(a), b) => {
            let b = match b {
                Value::Double(b) => *b,
                Value::Int(b) => *b as f64,
                Value::String(text) => text.parse().unwrap(),
                _ => return false,
            };
            *a == b || a.is_nan() && b.is_nan() || (a - b).abs() < 1e-6
        }
        (Value::List(a), Value::List(b)) => a.len() == b.len() && a.iter().zip(b.iter()).all(|(a, b)| same(a, b)),
        (Value::Record(a), Value::Record(b)) => {
            a.len() == b.len() && a.iter().all(|(name, a)| b.get(name).is_some_and(|b| same(a, b)))
        }
        _ => found == wanted,
    }
}

fn row(track: &LayerTrack, pictures: usize) -> Value {
    let key = match (track.path, track.name) {
        ("transition", _) => "transition".to_owned(),
        (_, "") => "k".to_owned(),
        (_, name) => format!("k.{name}"),
    };
    let mut row = vec![("key", Value::String(key.into())), ("path", Value::String(track.path.into())), ("duration", Value::Double(track.duration))];
    match track.since {
        Some(since) => row.push(("begin", Value::Double(since + track.delay))),
        None if track.delay > 0. => row.push(("delay", Value::Double(track.delay))),
        None => {}
    }
    if track.offset != 0. { row.push(("offset", Value::Double(track.offset))) }
    for (name, is_set) in [
        ("additive", track.additive), ("before", track.fills_before), ("after", track.fills_after),
        ("stays", track.stays), ("repeats", track.repeats), ("discrete", track.discrete),
    ] {
        if is_set { row.push((name, Value::Bool(true))) }
    }
    if let Some(curve) = track.whole { row.push(("curve", numbers(&curve))) }
    if !track.times.is_empty() { row.push(("times", numbers(&track.times))) }
    if let Some(first) = track.curves.first() {
        let count = track.values.len() / track.width;
        assert!(track.curves.len() == 1 || track.curves.len() == count - 1);
        let kept = if track.curves.iter().all(|curve| curve == first) { &track.curves[..1] } else { &track.curves[..] };
        row.push(("curves", Value::list(kept.iter().map(|curve| numbers(curve)).collect())));
    }
    if track.path == "contents" {
        row.push(("values", numbers(&(0..pictures).map(|at| at as f64).collect::<Vec<_>>())));
    } else if track.path != "transition" {
        row.push(("values", Value::list(track.values.chunks(track.width).map(|value| {
            if track.width == 1 { Value::Double(value[0]) } else { numbers(value) }
        }).collect())));
    }
    Value::Record(Record::from_pairs(row.into_iter().map(|(name, value)| (name.into(), value))))
}

#[test]
fn a_record_gives_the_tracks_of_the_table() {
    let table = loom_tools::json::read(include_bytes!("../../../Tests/Fixtures/layer-tracks.json"), 65_536, 24, true).unwrap();
    let table = table.as_list().unwrap();
    assert!(table.len() > 90);
    for case in table.iter() {
        let Value::Record(case) = case else { panic!("{case:?}") };
        let text = |name| case.get(name).and_then(Value::as_str).unwrap_or_default();
        let count = |name| match case.get(name) { Some(Value::Int(count)) => *count as usize, _ => 0 };
        let surface = LayerSurface {
            colors: count("stops"),
            pictures: count("pictures"),
            is_shape: text("on") == "shape",
            is_gradient: text("on") == "gradient",
            is_contents: text("call") != "run",
            mixes_color: case.get("colored").is_some(),
        };
        let found = with_inputs(&[case.get("record").unwrap()], |inputs| Ok(tracks(inputs[0], surface))).unwrap();
        let (at, result) = found.unwrap_or_default();
        let shown = (surface.pictures > 0).then_some(at);
        let rest = |path| result.iter().find(|track| track.path == path).map(|track| numbers(&track.values[track.values.len() - track.width..]));
        let found = [
            ("shown", shown.map(|at| Value::Double(at as f64))), ("end", rest("endPoint")), ("stops", rest("locations")),
            ("tracks", Some(Value::list(result.iter().map(|track| row(track, count("pictures"))).collect()))),
        ];
        let found = Value::Record(Record::from_pairs(found.into_iter().filter_map(|(name, value)| Some((name.into(), value?)))));
        assert!(same(&found, case.get("result").unwrap()), "{}: {found:?}", text("name"));
    }
}
