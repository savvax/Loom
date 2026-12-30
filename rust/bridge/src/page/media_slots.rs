use super::{frame::Writer, host};
use loom_motion::{Rect, modal::intersection, transforms::Matrix};
use loom_runtime::{display::{Affine, LoopPart}, layout::{page::PageLayout, tree::Kind}, model::{Frame, Value}, page::{Page, Scroll, Snapshot}, session::{Input, Session}};
use loom_vectors::{geometry, keyframe_mask};

#[derive(Default)]
struct Ancestry {
    moves: bool,
    disabled: bool,
    restriction: Option<Value>,
    unsupported: bool,
    tracks: Vec<u32>,
    matrices: Vec<u32>,
    tilts: bool,
    window: bool,
    ancestors: Vec<u32>,
    raised: bool,
    own: [f64; 2],
    opacity: f64,
    media_scale: Option<f64>,
    path_scale: Option<f64>,
    path_opacity: Option<f64>,
    shift: [f64; 2],
    scrolls: Vec<u32>,
    clips: Vec<Clip>,
    host: Option<Host>,
}

struct Host {
    inside: [f64; 2],
    owner: u32,
    index: u32,
}

struct Clip {
    inside: [f64; 2],
    depth: u32,
    kind: u8,
    owner: u32,
    corners: Value,
    path: Value,
    radius: f64,
}

fn text<'a>(session: &'a Session<'_>, at: usize, key: u16) -> Option<&'a str> {
    session.instances().get(at)?.properties.slice(session.properties())?.iter().rev()
        .find(|p| p.key == key).and_then(|p| match p.value { Value::String(id) => session.values().string(id).ok(), _ => None })
}

pub(super) fn changed(page: &mut Page<'_>, names: &[Input<'_>]) -> Option<()> {
    let names = names.iter().map(|name| match name {
        Input::Text(value) => Some(*value),
        _ => None,
    }).collect::<Option<std::collections::HashSet<_>>>()?;
    page.invalidate_media_measurements(|session, at| text(session, at, 29).is_some_and(|name| names.contains(name)));
    Some(())
}

pub(super) fn skip(page: &Snapshot<'_, '_>, at: usize) -> bool {
    page.layout.element(at).is_some_and(|e| page.layout.is_hidden(e))
        || page.session.instances().get(at).is_some_and(|item| item.kind == Kind::Media as u8)
            && text(page.session, at, 29).is_some_and(|source| source.starts_with("layer:"))
}

pub(super) fn is_slot(page: &Snapshot<'_, '_>, at: usize) -> bool { ancestry(page, at).is_some() }

pub(super) fn visible_playback(page: &mut Page<'_>, players: &[Input<'_>], viewport: Rect, slide: Option<Scroll>, w: &mut Writer) -> Option<()> {
    let mut wanted = std::collections::HashMap::new();
    for player in players {
        let Input::List([Input::Int(key), Input::Text(name)]) = player else { return None };
        wanted.insert(*key as u64, *name);
    }
    let snapshot = page.snapshot().ok()?;
    let targets: Vec<_> = snapshot.session.instances().iter().enumerate().filter_map(|(at, item)| {
        if item.kind != Kind::Media as u8 { return None }
        Some((at as u32, item.identity.0, *wanted.get(&item.identity.0)?))
    }).collect();
    for (at, key, name) in targets {
        if !page.is_on_hidden_page(at, false) && shows_ancestor(page, at, name, viewport, slide) == Some(true) { w.u64(key)?; }
    }
    Some(())
}

fn shows_ancestor(page: &mut Page<'_>, at: u32, name: &str, mut visible: Rect, slide: Option<Scroll>) -> Option<bool> {
    let mut parent = page.snapshot().ok()?.session.instances().get(at as usize)?.parent;
    let mut found = false;
    while let Some(i) = parent {
        let snapshot = page.snapshot().ok()?;
        let layout = snapshot.layout;
        let el = layout.element(i as usize)?;
        let tree = &layout.layout.tree;
        parent = snapshot.session.instances().get(i as usize)?.parent;
        let matches = !found && layout.id(snapshot.session, el) == name;
        found |= matches;
        if !found { continue }
        if tree.style(el).has(loom_runtime::layout::style::flag::HIDDEN) { return Some(false) }
        if !matches && !matches!(tree.n(el).kind, Kind::Scroll | Kind::HScroll) { continue }
        let f = page.scroll_frame(i, slide).ok()??;
        visible = intersection(visible, Rect::new(f.x, f.y, f.width, f.height))?;
    }
    Some(found && visible.width() > 0. && visible.height() > 0.)
}

fn presenter(session: &Session<'_>, at: usize, presented: &[Input<'_>]) -> Option<(usize, u32)> {
    if presented.is_empty() { return None }
    let instances = session.instances();
    let index = |i: u32| {
        let id = instances.get(i as usize)?.identity.0;
        presented.iter().position(|key| matches!(key, Input::Int(key) if *key as u64 == id))
    };
    std::iter::successors(instances.get(at)?.parent, |&i| instances.get(i as usize)?.parent)
        .filter_map(|i| Some((i as usize, index(i)? as u32))).last()
}

fn ancestry(page: &Snapshot<'_, '_>, at: usize) -> Option<Ancestry> { ancestry_within(page, at, false, &[]) }

fn ancestry_within(page: &Snapshot<'_, '_>, at: usize, controls: bool, presented: &[Input<'_>]) -> Option<Ancestry> {
    let session = page.session;
    let instances = session.instances();
    instances.get(at)?;
    let values = session.values();
    let stays = text(session, at, 29).is_some_and(|key| !key.is_empty() && text(session, at, 48) == Some(key));
    let mut found = Ancestry { opacity: 1., ..Default::default() };
    let presenter = presenter(session, at, presented);
    let mut next = Some(at);
    while let Some(i) = next {
        if let Some((_, index)) = presenter.filter(|p| p.0 == i) {
            found.host = Some(Host { inside: found.shift, owner: i as u32, index });
        }
        let parent = instances.get(i)?;
        let props = parent.properties.slice(session.properties())?;
        let (mut clips, mut corners, mut path, mut radius) = (false, Value::Null, Value::Null, 0.);
        let (mut opacity, mut scale) = (1., 1.);
        let mut moves_in_host = false;
        for p in props {
            if found.host.is_some() && !matches!(p.key, 58 | 69 | 73 | 78 | 97 | 201 | 237 | 259) { continue }
            let number = || values.double(p.value);
            match p.key {
                22 => opacity = number()?,
                51 if i == at => moves_in_host = matches!(p.value, Value::String(id) if values.string(id).is_ok_and(|s| s.contains('|'))),
                19 => radius = number().unwrap_or(0.),
                109 => corners = p.value,
                42 => clips = values.truth(p.value).ok()?,
                201 => found.raised |= values.truth(p.value).unwrap_or(true),
                69 => if let Value::String(id) = p.value {
                    match values.string(id).ok()? {
                        "none" => found.restriction = Some(p.value),
                        "sensitive" if found.restriction.is_none() => found.restriction = Some(p.value),
                        _ => {}
                    }
                },
                58 if i == at => (),
                58 | 259 => found.disabled |= values.truth(p.value).unwrap_or(true),
                97 | 237 if values.truth(p.value).unwrap_or(true) => return None,
                79 => {
                    path = values.lookup(p.value, "path").unwrap_or(Value::Null);
                    let is_drawn = |field| values.lookup(p.value, field).is_ok_and(|v| v != Value::Null);
                    if path != Value::Null && ["stroke", "outline"].into_iter().any(is_drawn) { return None }
                }
                78 if p.value != Value::Null => return None,
                46 => match number() {
                    Some(value) if value.is_finite() && value >= 0. => scale = value,
                    _ => found.unsupported = true,
                },
                146 | 147 => found.unsupported |= number() != Some(1.),
                47 | 77 => found.unsupported |= number() != Some(0.),
                host::KEYFRAMES_KEY => match p.value {
                    Value::Null => {}
                    Value::Record(id) => {
                        let (keys, samples) = values.record(id).ok()?;
                        for (&key, &sample) in keys.iter().zip(samples) {
                            match sample {
                                Value::List(range) if range.count != 0 => {
                                    match values.string(key).ok()? {
                                        "times" | "curves" => continue,
                                        "opacity" | "x" | "y" | "scale" | "scaleX" | "scaleY" => {}
                                        "matrix" => found.tilts = true,
                                        "maskRect" if i == at => (found.window, found.tilts) = (true, true),
                                        _ => found.unsupported = true,
                                    }
                                    found.moves = true;
                                    if found.tracks.last() != Some(&(i as u32)) { found.tracks.push(i as u32); }
                                }
                                Value::Record(_) | Value::Spans(_) => found.unsupported = true,
                                _ => {}
                            }
                        }
                    }
                    _ => found.unsupported = true,
                },
                84 if p.value != Value::Null => found.matrices.push(i as u32),
                250 if p.value != Value::Null => found.tilts = true,
                81 | 116 if !stays && i != at => found.unsupported |= p.value != Value::Null && number() != Some(1.),
                73 if !controls && !stays && i != at && p.value != Value::Null => return None,
                _ => {}
            }
        }
        if found.host.is_some() {
            next = parent.parent.map(|n| n as usize);
            continue;
        }
        found.ancestors.push(i as u32);
        if scale != 1. { *found.media_scale.get_or_insert(1.) *= scale; }
        let (inside, mut shown) = (found.shift, opacity);
        if let Some(e) = page.layout.element(i) {
            shown = page.layout.moving_opacity(e).unwrap_or(opacity);
            if let Some((scale, fade)) = page.layout.mounted_scroll_path(e) {
                *found.path_scale.get_or_insert(1.) *= scale;
                if let Some(level) = fade {
                    *found.path_opacity.get_or_insert(1.) *= level;
                    shown = level;
                    if i == at { opacity = level; }
                }
            }
            let moved = if moves_in_host || found.tracks.last() == Some(&(i as u32)) { [0.; 2] } else { page.layout.moving_offset_delta(e) };
            let flown = if controls && !moves_in_host { page.layout.matched_offset_delta(e) } else { [0.; 2] };
            for [dx, dy] in [moved, flown] {
                found.shift[0] += dx;
                found.shift[1] += dy;
            }
        }
        if i == at { found.own = [opacity, shown]; } else { found.opacity *= shown; }
        let kind = Kind::from_code(parent.kind);
        if clips && i != at { found.clips.push(Clip { inside, depth: found.scrolls.len() as u32, kind: 0, owner: i as u32, corners, path, radius }) }
        if let Some(scroll @ (Kind::Scroll | Kind::HScroll)) = kind {
            found.scrolls.push(i as u32);
            found.clips.push(Clip { inside, depth: found.scrolls.len() as u32, kind: 1 + u8::from(scroll == Kind::Scroll), owner: i as u32, corners: Value::Null, path: Value::Null, radius: 0. });
        }
        next = parent.parent.map(|n| n as usize);
    }
    Some(found)
}

fn motion(page: &mut Page<'_>, found: &Ancestry) -> Option<Affine> {
    let mut result = Affine::scaled(1., 1.);
    for &at in &found.tracks {
        let frame = page.resting_frame_in(at, None).ok()?;
        let layout = page.snapshot().ok()?.layout;
        let element = layout.element(at as usize)?;
        if let Some(current) = layout.moving_transform(element, frame) {
            result = result.then(current);
        }
    }
    Some(result)
}

fn pin(session: &Session<'_>, at: usize) -> u64 {
    let instances = session.instances();
    let mut next = Some(at);
    while let Some(instance) = next.and_then(|i| instances.get(i)) {
        let held = instance.properties.slice(session.properties()).and_then(|props| props.iter().rev().find(|p| p.key == 292 && p.action.is_none()));
        if held.is_some_and(|p| p.value != Value::Null) { return instance.identity.0 }
        next = instance.parent.map(|n| n as usize);
    }
    0
}

pub(super) fn requested(kinds: &[Input<'_>]) -> Option<[bool; 256]> {
    let mut wanted = [false; 256];
    for kind in kinds {
        let Input::Int(code) = kind else { return None };
        *wanted.get_mut(usize::try_from(*code).ok()?)? = true;
    }
    Some(wanted)
}

fn ordered(page: &mut Page<'_>, kinds: &[Input<'_>], controls: bool) -> Option<Vec<u32>> {
    let mut wanted = requested(kinds)?;
    if !controls { wanted[Kind::TextField as usize] = true; }
    let snapshot = page.snapshot().ok()?;
    let mut order: Vec<u32> = snapshot.session.instances().iter().enumerate()
        .filter(|(_, item)| wanted[item.kind as usize]).map(|(at, _)| at as u32).take(2).collect();
    if order.len() > 1 {
        order.clear();
        snapshot.layout.visit_paint_order(|kind, at| {
            if wanted[kind as usize] { order.push(at) }
        });
    }
    order.retain(|&at| !loom_runtime::controls::field_capture::protected_ancestor(snapshot.session, at as usize));
    order.retain(|&at| if controls {
        snapshot.layout.element(at as usize).is_some_and(|e| !snapshot.layout.is_hidden(e))
            && ancestry_within(&snapshot, at as usize, true, &[]).is_some()
    } else { !skip(&snapshot, at as usize) });
    order.retain(|&at| {
        let keep = controls && page.snapshot().is_ok_and(|s| s.session.instances()[at as usize].kind == Kind::Media as u8);
        !page.is_on_hidden_page(at, keep)
    });
    Some(order)
}

#[derive(Default)]
pub(super) struct Changes {
    cursor: u64,
    records: std::collections::HashMap<u64, Vec<u8>>,
    scratch: Vec<u8>,
}

impl Changes {
    pub(super) fn write(&mut self, page: &mut Page<'_>, kinds: &[Input<'_>], since: u64, controls: bool, presented: &[Input<'_>], moves: bool, w: &mut Writer) -> Option<()> {
        let order = ordered(page, kinds, controls)?;
        let snapshot = page.snapshot().ok()?;
        let instances = snapshot.session.instances();
        let mut live = std::collections::HashSet::with_capacity(order.len());
        for &at in &order {
            if !live.insert(instances.get(at as usize)?.identity.0) { return None }
        }
        let reset = since != self.cursor;
        let mut removed = 0;
        w.put(&[0; 16])?;
        if !reset {
            for key in self.records.keys().filter(|key| !live.contains(key)) {
                w.u64(*key)?;
                removed += 1u32;
            }
        }
        let mut scratch = Writer(std::mem::take(&mut self.scratch));
        let mut updated = Vec::new();
        let mut total = 0usize;
        for (rank, at) in order.into_iter().enumerate() {
            let id = page.snapshot().ok()?.session.instances().get(at as usize)?.identity.0;
            scratch.0.clear();
            scratch.count(rank)?;
            let frame = record(page, at, controls, presented, &mut scratch)?;
            total = total.checked_add(scratch.0.len())?;
            if total > 32 << 20 { return None }
            let previous = if reset { None } else { self.records.get(&id) };
            if previous == Some(&scratch.0) { continue }
            if moves && let Some(frame) = frame && let Some(old) = previous
                && old.len() == scratch.0.len()
                && old[..frame.start] == scratch.0[..frame.start]
                && old[frame.end..] == scratch.0[frame.end..] {
                w.count(13 + frame.len())?;
                w.u32(u32::MAX)?;
                w.byte(Kind::Media as u8)?;
                w.u64(id)?;
                let start = w.0.len();
                w.put(&scratch.0[frame.clone()])?;
                updated.push((id, start..w.0.len(), Some(frame)));
            } else {
                w.count(scratch.0.len())?;
                let start = w.0.len();
                w.put(&scratch.0)?;
                updated.push((id, start..w.0.len(), None));
            }
        }
        self.scratch = scratch.0;
        let count = u32::try_from(updated.len()).ok()?;
        if reset || count + removed > 0 || self.cursor == 0 {
            self.cursor = self.cursor.checked_add(1)?;
            self.records.retain(|k, _| live.contains(k));
            for (id, range, frame) in updated {
                let data = self.records.entry(id).or_default();
                if let Some(frame) = frame {
                    data.get_mut(frame)?.copy_from_slice(&w.0[range]);
                } else {
                    data.clear();
                    data.extend_from_slice(&w.0[range]);
                }
            }
        }
        w.0[..8].copy_from_slice(&self.cursor.to_le_bytes());
        w.0[8..12].copy_from_slice(&count.to_le_bytes());
        w.0[12..16].copy_from_slice(&if reset { u32::MAX } else { removed }.to_le_bytes());
        Some(())
    }
}

pub(super) fn write(page: &mut Page<'_>, kinds: &[Input<'_>], w: &mut Writer) -> Option<()> {
    let order = ordered(page, kinds, false)?;
    w.count(order.len())?;
    for at in order { record(page, at, false, &[], w)?; }
    Some(())
}

fn within(rect: Frame, bounds: Frame) -> Frame { Frame { x: bounds.x + rect.x, y: bounds.y + rect.y, ..rect } }

fn window_points(window: Frame, bounds: Frame, own: Matrix) -> ([[f64; 2]; keyframe_mask::MAX_POLYGON], usize) {
    let [m11, m12, _, m14, m21, m22, _, m24, _, _, _, _, m41, m42, _, m44] = own.0;
    let rect = |r: Frame| geometry::Rect { x: r.x, y: r.y, width: r.width, height: r.height };
    let own = keyframe_mask::Planar { m11, m12, m14, m21, m22, m24, m41, m42, m44 };
    own.polygon_points(&rect(Frame { x: window.x - bounds.x, y: window.y - bounds.y, ..window }), &rect(bounds), [0.; 2])
}

fn pulled_back(window: Frame, bounds: Frame, own: Matrix) -> (Frame, String) {
    use std::fmt::Write;
    let (points, count) = window_points(window, bounds, own);
    let points = &points[..count];
    let [low, high] = [f64::min as fn(f64, f64) -> f64, f64::max].map(|pick| {
        points.iter().copied().reduce(|a, b| [pick(a[0], b[0]), pick(a[1], b[1])]).unwrap_or([bounds.x, bounds.y])
    });
    let mut path = String::new();
    for (i, [x, y]) in points.iter().enumerate() {
        let _ = write!(path, "{}{} {} ", if i == 0 { 'M' } else { 'L' }, x - low[0], y - low[1]);
    }
    if count > 0 { path.push('Z'); }
    (Frame { x: low[0], y: low[1], width: high[0] - low[0], height: high[1] - low[1] }, path)
}

struct Link {
    element: u32,
    bounds: Frame,
    still: Option<Matrix>,
    required: bool,
    keyed: bool,
}

struct Handed {
    kind: u8,
    span: [f64; 5],
    rows: Vec<(f64, Vec<f64>)>,
}

impl Handed {
    fn write(&self, w: &mut Writer) -> Option<()> {
        w.byte(self.kind)?;
        w.floats(&self.span)?;
        w.count(self.rows.len())?;
        w.count(self.rows.first()?.1.len())?;
        for (time, values) in &self.rows { w.floats(&[*time])?; w.floats(values)?; }
        Some(())
    }
}

const SAMPLES_A_SECOND: f64 = 120.;
const MOST_SAMPLES: f64 = 2048.;

fn handed(layout: &PageLayout, chain: &[Link], has_window: bool, frame: &Frame) -> Option<Vec<Handed>> {
    let own_window = |i: usize| has_window && i == 0;
    let loops: Vec<_> = chain.iter().enumerate().map(|(i, link)| {
        layout.handed_track(link.element).filter(|track| track.has(LoopPart::Matrix) || own_window(i))
    }).collect();
    let spans = loops.iter().flatten().map(|track| track.span()).collect::<Option<Vec<_>>>()?;
    let Some(&first) = spans.first() else { return Some(Vec::new()) };
    let ends = |s: &[f64; 4]| s[0] + s[1] * s[3] * (1. + s[2]);
    let shared = spans.iter().all(|span| *span == first);
    let span = if shared { first } else {
        let start = spans.iter().fold(f64::INFINITY, |a, s| a.min(s[0]));
        [start, spans.iter().map(ends).fold(start, f64::max) - start, 0., 1.]
    };
    if !span[1].is_finite() || span[1] <= 0. { return None }
    let pieces = (span[1] * SAMPLES_A_SECOND).ceil().clamp(1., MOST_SAMPLES);
    let mut times: Vec<f64> = (0..=pieces as usize).map(|i| i as f64 / pieces).collect();
    for (track, own) in loops.iter().flatten().zip(&spans) {
        if shared { times.extend(track.placing_times()); continue }
        for cycle in 0..(own[3] * (1. + own[2])).ceil().min(MOST_SAMPLES) as usize {
            let back = own[2] != 0. && cycle % 2 == 1;
            times.extend(track.placing_times().map(|key| {
                (own[0] - span[0] + (cycle as f64 + if back { 1. - key } else { key }) * own[1]) / span[1]
            }));
        }
    }
    times.retain(|time| (0. ..=1.).contains(time));
    times.sort_by(f64::total_cmp);
    times.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    if let Some(last) = times.last_mut() { *last = 1.; }
    let start = loops.iter().flatten().next().filter(|_| shared).and_then(|track| track.media_start());
    let timing = [span[0], span[1], span[2], span[3], start.unwrap_or(-1.)];
    let mut poses = Handed { kind: 6, span: timing, rows: Vec::with_capacity(times.len()) };
    let mut windows = Vec::new();
    let turns = loops.iter().flatten().any(|track| track.has(LoopPart::Matrix));
    for time in times {
        let mut total = Matrix::IDENTITY;
        for (i, (link, track)) in chain.iter().zip(&loops).enumerate() {
            let moment = track.and_then(|track| {
                let now = span[0] + time * span[1];
                if shared { Some(time) } else { track.progress(now).or((now < track.span()?[0]).then_some(0.)) }.map(|at| (track, at))
            });
            let plane = moment.and_then(|(track, at)| track.plane(at));
            let own = match plane {
                Some(_) => layout.mounted_pose(link.element, link.bounds, link.required, link.keyed, plane)?.0,
                None => link.still,
            }.unwrap_or(Matrix::IDENTITY);
            if own_window(i) && let Some((track, at)) = moment && let Some(shown) = track.window(at, [link.bounds.width, link.bounds.height]) {
                windows.push((time, within(shown.frame, link.bounds), link.bounds, own));
            }
            total = total.concat(own);
        }
        if turns { poses.rows.push((time, total.0.to_vec())); }
    }
    let plain = windows.iter().all(|(_, _, _, own)| *own == Matrix::IDENTITY);
    let windows = windows.into_iter().map(|(time, rect, bounds, own)| (time, if plain {
        vec![rect.x - frame.x, rect.y - frame.y, rect.width, rect.height]
    } else {
        let (points, count) = window_points(rect, bounds, own);
        let last = count.saturating_sub(1);
        (0..keyframe_mask::MAX_VERTICES).flat_map(|i| [points[i.min(last)][0] - frame.x, points[i.min(last)][1] - frame.y]).collect()
    })).collect();
    let windows = Handed { kind: if plain { 7 } else { 8 }, span: timing, rows: windows };
    Some([poses, windows].into_iter().filter(|track| track.rows.len() > 1).collect())
}

fn record(page: &mut Page<'_>, at: u32, controls: bool, presented: &[Input<'_>], w: &mut Writer) -> Option<Option<std::ops::Range<usize>>> {
    let at = at as usize;
    let item = page.snapshot().ok()?.session.instances().get(at)?;
    w.byte(item.kind)?; w.put(&item.identity.0.to_le_bytes())?;
    if !controls && item.kind == Kind::TextField as u8 { return Some(None) }
    let mut found = ancestry_within(&page.snapshot().ok()?, at, controls, presented)?;
    let is_media = item.kind == Kind::Media as u8;
    let media = controls && is_media;
    if media && found.clips.iter().any(|clip| clip.kind == 1) {
        let detached = page.is_on_hidden_page(at as u32, false);
        let layout = page.snapshot().ok()?.layout;
        for clip in &mut found.clips {
            if clip.kind == 1 && layout.element(clip.owner as usize).is_some_and(|e| layout.layout.tree.is_pager(e)) {
                clip.kind = if detached { 5 } else { 4 };
            }
        }
    }
    let layout = page.snapshot().ok()?.layout;
    let cube = if is_media && !found.raised && found.scrolls.is_empty() {
        layout.cube_container(layout.element(at)?).and_then(|(container, side)| Some((layout.instance(container)?, side)))
    } else {
        None
    };
    let cube = match cube {
        Some((owner, side)) => Some((owner, side, page.unposed_frame(owner).ok()?)),
        None => None,
    };
    let has_projection = !found.matrices.is_empty() || found.tilts;
    let local = found.host.as_ref().filter(|_| !has_projection && cube.is_none() && found.path_scale.is_none()).map(|host| host.owner);
    let inspect = |page: &mut Page<'_>, index| {
        if has_projection || cube.is_some() && index == at as u32 { page.unposed_frame(index).ok() }
        else if found.path_scale.is_some() { page.scroll_frame(index, None).ok()? }
        else { page.resting_frame_in(index, local).ok() }
    };
    let mut frame = inspect(page, at as u32)?;
    let layout = page.snapshot().ok()?.layout;
    let element = layout.element(at)?;
    let pad = layout.insets(element);
    let lift = layout.lifted_offset(element);
    if let Some(offset) = lift {
        found.shift[0] += offset.x;
        found.shift[1] += offset.y;
    }
    let path_scale = found.path_scale.filter(|_| !has_projection).unwrap_or(1.);
    let keeps_bounds = media && !found.unsupported && !found.moves && !has_projection && cube.is_none() && path_scale >= 0.;
    let scale = if keeps_bounds { path_scale * found.media_scale.unwrap_or(1.) } else { path_scale };
    found.unsupported |= found.media_scale.is_some();
    frame.x += found.shift[0] + pad.leading * scale;
    frame.y += found.shift[1] + pad.top * scale;
    frame.width = (frame.width - pad.horizontal() * scale).max(0.);
    frame.height = (frame.height - pad.vertical() * scale).max(0.);
    let layer_scale = if keeps_bounds || controls && scale > 0. { scale } else { 1. };
    if layer_scale != 1. {
        let (width, height) = if keeps_bounds {
            let content = pad.placed(layout.layout.tree.n(element).frame);
            (content.width, content.height)
        } else {
            (frame.width / layer_scale, frame.height / layer_scale)
        };
        frame.x += (frame.width - width) * 0.5;
        frame.y += (frame.height - height) * 0.5;
        (frame.width, frame.height) = (width, height);
    }
    let transform = if found.moves && !found.unsupported && !has_projection { Some(motion(page, &found)?) } else { None };
    let mut matrix = None;
    let mut window = None;
    let mut tracks = Vec::new();
    if has_projection && !found.unsupported {
        let mut total = Matrix::IDENTITY;
        let mut chain = Vec::with_capacity(found.ancestors.len());
        for &index in &found.ancestors {
            let bounds = page.unposed_frame(index).ok()?;
            let layout = page.snapshot().ok()?.layout;
            let element = layout.element(index as usize)?;
            let (required, keyed) = (found.matrices.contains(&index), found.tracks.contains(&index));
            let Some((own, visible)) = layout.mounted_pose(element, bounds, required, keyed, None) else {
                found.unsupported = true;
                break;
            };
            if !visible {
                found.opacity = 0.;
            }
            if found.window && index == at as u32 {
                window = layout.moving_mask(element).map(|shown| (within(shown.frame, bounds), bounds, own.unwrap_or(Matrix::IDENTITY)));
            }
            if let Some(own) = own {
                total = total.concat(own);
            }
            chain.push(Link { element, bounds, still: own, required, keyed });
        }
        if !found.unsupported && !controls {
            let layout = page.snapshot().ok()?.layout;
            match handed(layout, &chain, found.window, &frame) {
                Some(found) => tracks = found,
                None => found.unsupported = true,
            }
        }
        if tracks.iter().any(|track| track.kind == 7) && let Some((rect, bounds, own)) = &mut window {
            (*rect, *bounds, *own) = (frame, frame, Matrix::IDENTITY);
        }
        if !found.unsupported && total != Matrix::IDENTITY {
            matrix = Some(total);
        }
    }
    let mut clips = found.clips.iter().map(|clip| inspect(page, clip.owner)).collect::<Option<Vec<_>>>()?;
    let mut origin = match &found.host {
        Some(host) => {
            let frame = if local.is_some() { Default::default() } else { inspect(page, host.owner)? };
            [frame.x + found.shift[0] - host.inside[0], frame.y + found.shift[1] - host.inside[1]]
        }
        None => [0., 0.],
    };
    for (clip, rect) in found.clips.iter().zip(&mut clips).rev() {
        rect.x += found.shift[0] - clip.inside[0];
        rect.y += found.shift[1] - clip.inside[1];
        if controls {
            let parent = origin;
            origin = [rect.x, rect.y];
            rect.x -= parent[0];
            rect.y -= parent[1];
        }
    }
    let window = window.map(|(mut rect, bounds, own)| {
        let mut path = String::new();
        if controls {
            rect.x -= origin[0];
            rect.y -= origin[1];
            origin = [origin[0] + rect.x, origin[1] + rect.y];
        } else {
            (rect, path) = pulled_back(rect, bounds, own);
        }
        (rect, path)
    });
    frame.x -= origin[0];
    frame.y -= origin[1];
    let session = page.snapshot().ok()?.session;
    let item = &session.instances()[at];
    w.u32(item.node.0)?;
    w.put(&pin(session, at).to_le_bytes())?;
    let start = w.0.len();
    w.floats(&[frame.x, frame.y, frame.width, frame.height])?;
    let placement = (media && presented.is_empty() && found.own[0].to_bits() == found.own[1].to_bits()).then_some(start..w.0.len());
    w.floats(&[found.opacity])?;
    let slides = controls && found.shift != [0.; 2];
    let path = layer_scale != 1. || found.path_opacity.is_some();
    w.byte(
        u8::from(found.unsupported)
        | u8::from(found.raised) << 1
        | u8::from(transform.is_some()) << 2
        | u8::from(lift.is_some()) << 3
        | u8::from(found.disabled) << 4
        | u8::from(matrix.is_some()) << 5
        | u8::from(slides) << 6
        | u8::from(path) << 7,
    )?;
    w.count(found.scrolls.len())?;
    for scroll in found.scrolls { w.u32(scroll)?; }
    w.count(clips.len() + usize::from(found.host.is_some()) + usize::from(window.is_some()) + tracks.len())?;
    for track in tracks { track.write(w)?; }
    if let Some((rect, path)) = window {
        w.byte(0)?; w.u32(0)?;
        w.floats(&[rect.x, rect.y, rect.width, rect.height, 0.])?;
        w.value(session.values(), Value::Null, 0)?;
        if path.is_empty() { w.byte(0)?; } else { w.byte(5)?; w.string(&path)?; }
    }
    for (clip, frame) in found.clips.iter().zip(clips) {
        w.byte(clip.kind)?; w.u32(clip.depth)?;
        w.floats(&[frame.x, frame.y, frame.width, frame.height, clip.radius])?;
        w.value(session.values(), clip.corners, 0)?;
        w.value(session.values(), clip.path, 0)?;
    }
    if let Some(host) = found.host { w.byte(3)?; w.u32(host.index)?; }
    if let Some(t) = transform { w.floats(&[t.tx, t.ty, t.a, t.d])?; }
    if let Some(m) = matrix { w.floats(&m.0)?; }
    if slides { w.floats(&found.shift)?; }
    if path { w.floats(&[found.path_opacity.unwrap_or(1.), layer_scale])?; }
    w.floats(&found.own)?;
    let locals = session.instance_locals(at as u32)?;
    let used = item.kind != Kind::Media as u8 || item.properties.slice(session.properties())?.iter().any(|p| p.action.is_some());
    w.count(locals.len())?;
    for &v in locals { w.value(session.values(), if used { v } else { Value::Null }, 0)?; }
    let mut style = Vec::new();
    host::append_slot(session, at as u32, found.restriction, &mut style)?;
    w.count(style.len())?;
    w.put(&style)?;
    if let Some((owner, side, bounds)) = cube {
        let parent = session.instances().get(owner as usize)?;
        let props = parent.properties.slice(session.properties())?;
        let state = props.iter().rev().find(|p| p.key == 183)?.value;
        w.u64(parent.identity.0)?;
        w.count(side)?;
        w.floats(&[bounds.x, bounds.y, bounds.width, bounds.height])?;
        w.value(session.values(), state, 0)?;
    }
    Some(placement)
}

#[test]
fn hidden_controls_leave_the_other_platform_slots_live() {
    use super::{Output, motion_tests::{packet, test_page}, queries, step};
    for sibling in ["", r#"Media("history").id("history")"#] {
        let id = test_page(&format!(r#"state active = false
            ZStack {{
                {sibling}
                ZStack {{ Media("editor").id("field") }}.hidden(active)
            }}"#));
        for hidden in [true, false, true] {
            assert_eq!(step(id, Some(&packet(Some(hidden), None)), Output::Advance).state, crate::DONE);
            let count = u32::from(!sibling.is_empty()) + u32::from(!hidden);
            let native = queries::query(id, &[Input::Text("native"), Input::List(&[Input::Int(Kind::Media as i64)])]);
            assert_eq!(native, Some(vec![if count == 0 { 0 } else { 3 }]));
            let slots = queries::query(id, &[Input::Text("mediaSlots")]).unwrap();
            assert_eq!(u32::from_le_bytes(slots[..4].try_into().unwrap()), count);
        }
        assert!(crate::free(id));
    }
}

#[test]
fn a_slot_in_a_presented_element_is_placed_inside_it() {
    use super::{motion_tests::test_page, queries};
    let id = test_page(r#"ZStack(alignment: .topLeading) {
        ZStack(alignment: .topLeading) {
            ZStack(alignment: .topLeading) {
                Media("page").frame(width: 100, height: 60).margin(leading: 20, top: 30)
            }.frame(width: 200, height: 120).opacity(0.5).id("inner")
        }.frame(width: 200, height: 120).margin(leading: 50, top: 40).id("window")
    }.opacity(0.5).clip()"#);
    let key = |name| {
        let handle = super::find::<super::PageHandle>(id).unwrap();
        let mut guard = handle.lock().unwrap();
        let page = &mut guard.as_mut().unwrap().page;
        let at = page.named_instance(name).unwrap();
        Input::Int(page.snapshot().unwrap().session.instances()[at as usize].identity.0 as i64)
    };
    let (window, inner) = (key("window"), key("inner"));
    let kinds = [Input::Int(Kind::Media as i64)];
    let slot = |presented: &[Input<'_>], place: [f64; 5], chain: &[u8]| {
        let request = [Input::Text("mediaSlots"), Input::List(&kinds), Input::Int(0), Input::Bool(true), Input::List(presented)];
        let sent = queries::query(id, &request).unwrap();
        let place = place.map(f64::to_le_bytes).concat();
        let at = sent.windows(place.len()).position(|bytes| bytes == place).unwrap() + place.len() + 1 + 4;
        assert_eq!(&sent[at..][..chain.len()], chain);
    };
    slot(&[], [70., 70., 100., 60., 0.25], &[1, 0, 0, 0, 0]);
    slot(&[window], [20., 30., 100., 60., 0.5], &[1, 0, 0, 0, 3, 0, 0, 0, 0]);
    slot(&[inner], [20., 30., 100., 60., 1.], &[1, 0, 0, 0, 3, 0, 0, 0, 0]);
    slot(&[inner, window], [20., 30., 100., 60., 0.5], &[1, 0, 0, 0, 3, 1, 0, 0, 0]);
    assert!(crate::free(id));
}

#[test]
fn every_host_learns_which_side_of_a_cube_its_view_is_on() {
    use super::{motion_tests::test_page, queries};
    let id = test_page(r#"ZStack(alignment: .topLeading) {
        ZStack(alignment: .topLeading) {
            for side in ["a", "b"] key side { Media(side).frame(width: 200, height: 120).id(side) }
        }.frame(width: 200, height: 120).cube(["progress": 0.3, "direction": "left", "settle": true]).margin(leading: 50, top: 40).id("cube")
    }"#);
    let cube = {
        let handle = super::find::<super::PageHandle>(id).unwrap();
        let mut guard = handle.lock().unwrap();
        let page = &mut guard.as_mut().unwrap().page;
        let at = page.named_instance("cube").unwrap();
        page.snapshot().unwrap().session.instances()[at as usize].identity.0
    };
    let kinds = [Input::Int(Kind::Media as i64)];
    for controls in [false, true] {
        let sent = queries::query(id, &[Input::Text("mediaSlots"), Input::List(&kinds), Input::Int(0), Input::Bool(controls)]).unwrap();
        for side in [0u32, 1] {
            let face = [&cube.to_le_bytes()[..], &side.to_le_bytes(), &[50., 40., 200., 120.].map(f64::to_le_bytes).concat()].concat();
            assert_eq!(sent.windows(face.len()).filter(|bytes| *bytes == face).count(), 1, "{controls} {side}");
        }
    }
    assert!(crate::free(id));
}

#[test]
fn a_slot_tells_its_own_opacity_apart_from_the_one_of_its_parents() {
    use super::{Output, motion_tests::{packet, test_page}, queries, step};
    for (fade, middle) in [("", 0.), (r#".animation(duration: 1, curve: "linear")"#, 0.5)] {
        let id = test_page(&format!(r#"state silent = false
            ZStack {{ ZStack {{
                Media("on").opacity(silent ? 0 : 1){fade}.id("on")
                Media("off").opacity(silent ? 1 : 0).id("off")
            }}.opacity(0.5) }}.opacity(0.4)"#));
        let opacities = || {
            let handle = super::find::<super::PageHandle>(id).unwrap();
            let mut guard = handle.lock().unwrap();
            let page = &mut guard.as_mut().unwrap().page;
            ["on", "off"].map(|name| {
                let at = page.named_instance(name).unwrap();
                let found = ancestry(&page.snapshot().unwrap(), at as usize).unwrap();
                assert!((found.opacity - 0.2).abs() < 1e-9);
                found.own
            })
        };
        let sent = || {
            let slots = queries::query(id, &[Input::Text("mediaSlots")]).unwrap();
            opacities().iter().all(|own| slots.windows(16).any(|bytes| bytes == own.map(f64::to_le_bytes).concat()))
        };
        assert_eq!(opacities(), [[1., 1.], [0., 0.]]);
        assert!(sent());
        assert_eq!(step(id, Some(&packet(Some(true), None)), Output::Advance).state, crate::DONE);
        for (time, level) in [(0., if fade.is_empty() { 0. } else { 1. }), (0.5, middle), (1.5, 0.)] {
            let time = [b"LPI0".as_slice(), &f64::to_le_bytes(time)].concat();
            assert_eq!(step(id, Some(&time), Output::Advance).state, crate::DONE);
            assert_eq!(opacities(), [[0., level], [1., 1.]], "{fade}");
            assert!(sent());
        }
        assert!(crate::free(id));
    }
}

#[test]
fn a_page_without_a_layout_has_no_slots_until_its_first_step() {
    use super::{Output, motion_tests::{packet, test_document}, queries, step};
    let document = test_document(r#"ZStack { Media("a").id("a") Media("b").id("b") }"#);
    let id = super::host::tests::deferred_document(&document, 1);
    let count = || {
        let slots = queries::query(id, &[Input::Text("mediaSlots")]).unwrap();
        u32::from_le_bytes(slots[..4].try_into().unwrap())
    };
    assert_eq!(count(), 0);
    assert_eq!(step(id, Some(&packet(None, None)), Output::Advance).state, crate::DONE);
    assert_eq!(count(), 2);
    assert!(crate::free(id));
}

#[test]
fn an_editor_in_a_transitioning_bar_mounts_and_leaves_with_the_bar() {
    use super::{Output, motion_tests::{packet, test_page}, queries, step};
    for transition in ["|slideBottom/0.15/easeOutCirc", "fade/0.2|fade/0.2"] {
        let id = test_page(&format!(r#"state active = false
            ZStack {{
                if active {{
                    ZStack {{ Media("editor").frame(width: 240, height: 30).id("field") }}
                        .transition("{transition}").id("bar")
                }}
            }}"#));
        for active in [true, false, true] {
            assert_eq!(step(id, Some(&packet(Some(active), None)), Output::Advance).state, crate::DONE);
            let native = queries::query(id, &[Input::Text("native"), Input::List(&[Input::Int(Kind::Media as i64)])]);
            assert_eq!(native, Some(vec![if active { 3 } else { 0 }]), "{transition}");
            let slots = queries::query(id, &[Input::Text("mediaSlots")]).unwrap();
            assert_eq!(u32::from_le_bytes(slots[..4].try_into().unwrap()), u32::from(active));
        }
        assert!(crate::free(id));
    }
}

#[test]
fn an_editor_only_follows_keyframes_with_samples() {
    for (opacity, moving) in [("[]", false), ("[0, 1]", true)] {
        let id = super::motion_tests::test_page(&format!(r#"ZStack {{
            Media("editor").frame(width: 90, height: 28).id("editor")
        }}.keyframes(opacity: {opacity}, duration: 0.2, curve: "easeOut", restart: 0)"#));
        {
            let page = super::find::<super::PageHandle>(id).unwrap();
            let guard = page.lock().unwrap();
            let page = guard.as_ref().unwrap().page.snapshot().unwrap();
            let at = page.session.instances().iter().position(|item| item.kind == Kind::Media as u8).unwrap();
            assert_eq!(ancestry(&page, at).unwrap().moves, moving);
        }
        assert!(crate::free(id));
    }
}

#[test]
fn a_slot_follows_the_scroll_path_of_its_parent_between_page_updates() {
    use super::{Output, motion_tests::{packet, test_page}, queries, step};
    let id = test_page(r#"ZStack(alignment: .topLeading) {
        ZStack(alignment: .topLeading) { Media("part").frame(width: 20, height: 40).offset(x: 10) }
            .frame(width: 40, height: 40).offset(y: 100)
            .scrollPath(offset: 0, at: [0, 200], y: [100, 20], scale: [1, 0.5], opacity: [1, 0.25])
    }.fillWidth().fillHeight()"#);
    for (offset, expected) in [(0, [10., 100., 20., 40., 1.]), (200, [5., 20., 10., 20., 0.25]), (0, [10., 100., 20., 40., 1.])] {
        queries::query(id, &[Input::Text("scrollPathPage"), Input::Int(offset)]).unwrap();
        assert_eq!(step(id, Some(&packet(None, None)), Output::Advance).state, crate::DONE);
        let bytes = queries::query(id, &[Input::Text("mediaSlots")]).unwrap();
        let component = |i: usize| f64::from_le_bytes(bytes[i..i + 8].try_into().unwrap());
        assert_eq!([25, 33, 41, 49, 57].map(component), expected);
        assert_eq!(bytes[65] & 128 != 0, offset != 0);
        if offset != 0 { assert_eq!(component(74), 0.25); }
    }
    assert!(crate::free(id));
}

#[test]
fn a_scaled_media_layer_keeps_its_drawing_bounds_even_at_zero() {
    use super::{Output, motion_tests::{packet, test_page}, queries, step};
    let id = test_page(r#"state half = true
        ZStack(alignment: .topLeading) {
            Media("card").frame(width: 40, height: 24).padding(h: 4)
                .scale(half ? 0.5 : 0.0).anchor(.topLeading)
        }.fillWidth().fillHeight()"#);
    let kinds = [Input::Int(Kind::Media as i64)];
    let changes = |since| queries::query(id, &[Input::Text("mediaSlots"), Input::List(&kinds), Input::Int(since), Input::Bool(true)]).unwrap();
    let mut cursor = 0;
    for (half, scale, x, y) in [(true, 0.5, -4., -6.), (false, 0., -12., -12.), (true, 0.5, -4., -6.)] {
        assert_eq!(step(id, Some(&packet(Some(half), None)), Output::Advance).state, crate::DONE);
        let b = changes(cursor);
        cursor = i64::from_le_bytes(b[..8].try_into().unwrap());
        assert_eq!(changes(cursor).len(), 16);
        let slot = &b[24..];
        let number = |i: usize| f64::from_le_bytes(slot[i..i + 8].try_into().unwrap());
        assert_eq!([21, 29, 37, 45].map(number), [x, y, 32., 24.]);
        assert_ne!(slot[61] & 128, 0);
        assert_eq!(number(78), scale);
    }
    assert!(crate::free(id));
}

#[test]
fn a_media_scale_composes_with_the_parent_scroll_path() {
    use super::{Output, motion_tests::{packet, test_page}, queries, step};
    let id = test_page(r#"ZStack(alignment: .topLeading) {
        ZStack(alignment: .topLeading) {
            Media("part").frame(width: 20, height: 40).scale(0.5).anchor(.topLeading)
        }.frame(width: 40, height: 40).offset(y: 100)
            .scrollPath(offset: 0, at: [0, 200], y: [100, 20], scale: [1, 0.5], opacity: [1, 0.25])
    }.fillWidth().fillHeight()"#);
    queries::query(id, &[Input::Text("scrollPathPage"), Input::Int(200)]).unwrap();
    assert_eq!(step(id, Some(&packet(None, None)), Output::Advance).state, crate::DONE);
    let kinds = [Input::Int(Kind::Media as i64)];
    let slot = queries::query(id, &[Input::Text("mediaSlots"), Input::List(&kinds), Input::Int(0), Input::Bool(true)]).unwrap();
    let number = |i: usize| f64::from_le_bytes(slot[i..i + 8].try_into().unwrap());
    assert_eq!([45, 53, 61, 69, 94, 102].map(number), [-7.5, 5., 20., 40., 0.25, 0.25]);
    let flat = queries::query(id, &[Input::Text("mediaSlots")]).unwrap();
    let number = |i: usize| f64::from_le_bytes(flat[i..i + 8].try_into().unwrap());
    assert_eq!([25, 33, 41, 49].map(number), [0., 20., 5., 10.]);
    assert!(crate::free(id));
}

#[test]
fn a_hosted_matrix_anchors_at_the_parent_and_composes_inside_out() {
    use super::{motion_tests::test_page, queries};
    let id = test_page(r#"ZStack {
        VStack { Media("card").frame(width: 100, height: 60) }
            .transform(matrix: [1, 0, 0, 1, 30, 0])
    }.transform(matrix: [1, 0, 0, 1, 0, 14])"#);
    let packet = queries::query(id, &[Input::Text("mediaSlots")]).unwrap();
    assert_eq!(packet[65] & 33, 32);
    let component = |index: usize| f64::from_le_bytes(packet[74 + index * 8..82 + index * 8].try_into().unwrap());
    assert_eq!((component(12), component(13)), (30., 14.));
    assert!(crate::free(id));
}

#[test]
fn a_hosted_editor_gets_the_target_once_while_the_drawn_slot_follows_the_offset() {
    use super::{Output, motion_tests::{hosted, packet, test_page}, queries, step};
    for transition in ["", r#".transition("none|none")"#] {
        let id = hosted(test_page(&format!(r#"state focused = false
            ZStack(alignment: .topLeading) {{
                Media("editor").frame(width: 219, height: 21).offset(x: focused ? 33 : 111, y: 7).id("editor")
                    {transition}.animation(duration: focused ? 0.2 : 0, curve: "easeOut")
            }}.fillWidth().fillHeight()"#)));
        let position = || {
            let slot = queries::query(id, &[Input::Text("mediaSlots")]).unwrap();
            f64::from_le_bytes(slot[25..33].try_into().unwrap())
        };
        assert_eq!(position(), 111.);
        assert_eq!(step(id, Some(&packet(Some(true), None)), Output::Advance).state, crate::DONE);
        let mut previous = if transition.is_empty() { 111. } else { 33. };
        assert_eq!(position(), previous);
        for tick in 0..=25 {
            let time = [b"LPI0".as_slice(), &(tick as f64 / 120.).to_le_bytes()].concat();
            assert_eq!(step(id, Some(&time), Output::Advance).state, crate::DONE);
            let x = position();
            assert!((33.0..=previous).contains(&x), "tick {tick}: {previous} to {x}");
            if transition.is_empty() && tick == 12 { assert!(x > 33. && x < 111.); }
            previous = x;
        }
        assert_eq!(previous, 33.);
        assert!(crate::free(id));
    }
}

#[test]
fn a_hosted_offset_moves_inside_a_stationary_rounded_clip() {
    use super::{Output, motion_tests::{packet, test_page}, queries, step};
    let id = test_page(r#"state lifted = false
        ZStack {
            Media("a").fillWidth().fillHeight().offset(y: lifted ? 60 : 0).animation(duration: 0.4, curve: "easeOut").id("a")
        }.fillWidth().fillHeight().cornerRadius(18).clip()"#);
    let sample = |time: f64| {
        let bytes = [b"LPI0".as_slice(), &time.to_le_bytes()].concat();
        assert_eq!(step(id, Some(&bytes), Output::Advance).state, crate::DONE);
        let slot = queries::query(id, &[Input::Text("mediaSlots")]).unwrap();
        let y = |frame: usize| f64::from_le_bytes(slot[frame + 8..frame + 16].try_into().unwrap());
        (y(25), y(79))
    };
    assert_eq!(step(id, Some(&packet(Some(true), None)), Output::Advance).state, crate::DONE);
    let (first, mid, end) = (sample(0.), sample(0.1), sample(0.5));
    assert_eq!(first, (0., 0.));
    assert!(mid.0 > 0. && mid.0 < 60. && mid.1 == 0., "{mid:?}");
    assert_eq!(end, (60., 0.));
    assert!(crate::free(id));
}

#[test]
fn every_clipping_ancestor_narrows_a_hosted_view_in_a_scroll_view() {
    let id = super::motion_tests::test_page(r#"ZStack(alignment: .topLeading) {
        ZStack(alignment: .topLeading) {
            ZStack(alignment: .topLeading) {
                ScrollView { Media("list").frame(width: 200, height: 300) }.frame(width: 200, height: 100)
            }.frame(width: 400, height: 40).clip().margin(leading: 20, top: 30)
        }.frame(width: 150, height: 300).clip()
    }.fillWidth().fillHeight()"#);
    let slot = super::queries::query(id, &[Input::Text("mediaSlots")]).unwrap();
    let [mut left, mut top, mut right, mut bottom] = [f64::NEG_INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::INFINITY];
    for rect in [[0., 0., 150., 300.], [20., 30., 400., 40.], [20., 30., 200., 100.]] {
        let bytes = rect.map(f64::to_le_bytes).concat();
        assert_eq!(slot[66..].windows(32).filter(|part| *part == bytes).count(), 1, "{rect:?}");
        [left, top] = [left.max(rect[0]), top.max(rect[1])];
        [right, bottom] = [right.min(rect[0] + rect[2]), bottom.min(rect[1] + rect[3])];
    }
    assert_eq!([left, top, right - left, bottom - top], [20., 30., 130., 40.]);
    assert_eq!(slot[25..57], [20f64, 30., 200., 300.].map(f64::to_le_bytes).concat());
    assert!(crate::free(id));
}

#[test]
fn native_results_follow_the_displayed_keyframe_geometry_and_opacity() {
    let id = super::motion_tests::test_page(r#"VStack(spacing: 0) {
        Rect().fillWidth().frame(height: 30)
        Media("results").fillWidth().grow().id("list")
    }.fillWidth().opacity(1).keyframes(opacity: [0.2, 1], scale: [1.1, 1], y: [15, 0], duration: 0.4, curve: "linear")"#);
    let sample = |seconds: f64| {
        let time = [b"LPI0".as_slice(), &seconds.to_le_bytes()].concat();
        assert_eq!(super::step(id, Some(&time), super::Output::Advance).state, crate::DONE);
        let handle = super::find::<super::PageHandle>(id).unwrap();
        let mut guard = handle.lock().unwrap();
        let page = &mut guard.as_mut().unwrap().page;
        let at = page.named_instance("list").unwrap();
        let found = ancestry(&page.snapshot().unwrap(), at as usize).unwrap();
        let frame = page.inspected_frame(at).unwrap();
        assert!(!found.unsupported);
        (motion(page, &found).unwrap().bounds(frame), found.opacity, found.moves)
    };
    let start = sample(0.);
    let mid = sample(0.2);
    let end = sample(0.5);
    assert!(start.0.width > mid.0.width && mid.0.width > end.0.width, "{start:?} {mid:?} {end:?}");
    assert!(start.1 < mid.1 && mid.1 < end.1, "{start:?} {mid:?} {end:?}");
    assert_eq!(end.0.y, 30.);
    assert!(crate::free(id));
}

#[test]
fn requested_platform_controls_share_the_media_order_and_content_bounds() {
    use super::{motion_tests::test_page, queries};
    let id = test_page(r#"VStack { Media("card").frame(width: 100, height: 50).padding(h: 10).id("card")
        Segments(titles: ["A", "B"], selected: 0).padding(h: 10).fillWidth().id("tabs") }"#);
    let kinds = [Input::Int(Kind::Media as i64), Input::Int(Kind::Segments as i64)];
    assert_eq!(queries::query(id, &[Input::Text("native"), Input::List(&kinds)]), Some(vec![3]));
    for (name, kind) in [("card", kinds[0]), ("tabs", kinds[1])] {
        let frame = queries::query(id, &[Input::Text("frame"), Input::Text(name)]).unwrap();
        let slot = queries::query(id, &[Input::Text("mediaSlots"), Input::List(&[kind])]).unwrap();
        assert_eq!(slot[..4], 1u32.to_le_bytes());
        let coord = |b: &[u8], index: usize| f64::from_le_bytes(b[index..index + 8].try_into().unwrap());
        assert_eq!(coord(&slot, 25), coord(&frame, 0) + 10.);
        assert_eq!(coord(&slot, 41), coord(&frame, 16) - 20.);
    }
    let slots = queries::query(id, &[Input::Text("mediaSlots"), Input::List(&kinds)]).unwrap();
    assert_eq!(slots[..4], 2u32.to_le_bytes());
    assert_eq!(slots[4], Kind::Media as u8);
    assert!(crate::free(id));
}

#[test]
fn disabled_rows_keep_their_icons_and_the_other_native_slots() {
    use super::{Output, motion_tests::{packet, test_page}, queries, step};
    let id = test_page(r#"state active = false
        VStack {
            Button { Media("copy") }.disabled(active)
            Media("other")
        }"#);
    for disabled in [true, false, true] {
        assert_eq!(step(id, Some(&packet(Some(disabled), None)), Output::Advance).state, crate::DONE);
        let native = queries::query(id, &[Input::Text("native"), Input::List(&[Input::Int(Kind::Media as i64)])]);
        assert_eq!(native, Some(vec![3]));
        let slots = queries::query(id, &[Input::Text("mediaSlots")]).unwrap();
        assert_eq!(slots[..4], 2u32.to_le_bytes());
        assert_eq!(slots[65] & 16 != 0, disabled);
    }
    assert!(crate::free(id));
}

#[test]
fn a_row_change_sends_only_the_slots_that_use_it() {
    use super::{Output, motion_tests::{packet, test_page}, queries, step};
    for (tap, sent) in [("", 0), (".onTap { edited = !on }", 2)] {
        let id = test_page(&format!(r#"state edited = false
            ZStack {{
                for on in [edited] key 1 {{
                    ZStack {{
                        Media("photo").frame(width: 80, height: 60){tap}
                        Media("avatar").frame(width: 40, height: 40){tap}
                    }}
                }}
            }}"#));
        let changes = |since| queries::query(id, &[Input::Text("mediaSlots"), Input::List(&[Input::Int(Kind::Media as i64)]), Input::Int(since), Input::Bool(true)]).unwrap();
        let count = |b: &[u8]| u32::from_le_bytes(b[8..12].try_into().unwrap());
        let first = changes(0);
        assert_eq!(count(&first), 2);
        assert_eq!(step(id, Some(&packet(Some(true), None)), Output::Advance).state, crate::DONE);
        assert_eq!(count(&changes(i64::from_le_bytes(first[..8].try_into().unwrap()))), sent);
        assert!(crate::free(id));
    }
}

#[test]
fn changed_slots_follow_occurrences_and_release_once() {
    use super::{Output, motion_tests::{packet, test_page}, queries, step};
    let id = test_page(r#"state swap = false
        ZStack {
            ZStack {
                for key in (swap ? [2, 1] : [1, 2]) key key {
                    Media("child").frame(width: 80 + key, height: 60).id("same")
                }
            }.clip()
            if !swap { Media("composer:field").frame(width: 100, height: 24) }
        }"#);
    let nodes = super::with_page_snapshot(id, |s| s.session.instances().iter().take(5).map(|r| Input::Int(r.node.0.into())).collect::<Vec<_>>()).unwrap();
    let frame = |key| queries::query(id, &[Input::Text("frame"), Input::List(&[
        nodes[0], Input::Int(0), Input::Null, nodes[1], Input::Int(0), Input::Null,
        nodes[2], Input::Int(0), Input::Null, nodes[3], Input::Int(-1), Input::Int(key), nodes[4], Input::Int(0), Input::Null,
    ])]);
    let width = |key| f64::from_le_bytes(frame(key).unwrap()[16..24].try_into().unwrap());
    assert_eq!((width(1), width(2)), (81., 82.));
    assert_eq!(frame(3), None);
    let kinds = [Input::Int(Kind::Media as i64)];
    let changes = |since| queries::query(id, &[Input::Text("mediaSlots"), Input::List(&kinds), Input::Int(since), Input::Bool(false)]).expect("slot changes");
    let read = |b: &[u8], i: usize| u32::from_le_bytes(b[i..i+4].try_into().unwrap()) as usize;
    let cursor = |b: &[u8]| i64::from_le_bytes(b[..8].try_into().unwrap());
    let ids = |b: &[u8]| {
        let mut pos = 16 + read(b, 12) * 8;
        let mut result = vec![];
        for _ in 0..read(b, 8) {
            let size = read(b, pos);
            result.push((read(b, pos + 4), u64::from_le_bytes(b[pos+9..pos+17].try_into().unwrap())));
            pos += 4 + size;
        }
        assert_eq!(pos, b.len());
        result
    };
    let first = changes(0);
    let a = ids(&first);
    assert_eq!(a.len(), 3);
    assert_ne!(a[0].1, a[1].1);
    assert_eq!(changes(cursor(&first)).len(), 16);
    assert_eq!(step(id, Some(&packet(Some(true), None)), Output::Advance).state, crate::DONE);
    assert_eq!((width(1), width(2)), (81., 82.));
    let second = changes(cursor(&first));
    assert_eq!(read(&second, 12), 1);
    assert_eq!(second[16..24], a[2].1.to_le_bytes());
    assert_eq!(ids(&second), [(0, a[1].1), (1, a[0].1)]);
    assert_eq!(changes(cursor(&second)).len(), 16);
    assert_eq!(step(id, Some(&packet(Some(false), None)), Output::Advance).state, crate::DONE);
    let last = changes(cursor(&second));
    let b = ids(&last);
    assert_eq!(b[..2], a[..2]);
    assert_eq!(b[2].0, 2);
    assert_ne!(b[2].1, a[2].1);
    assert_eq!(read(&last, 12), 0);
    let stale = changes(cursor(&second));
    assert_eq!(read(&stale, 12), u32::MAX as usize);
    assert_eq!(read(&stale, 8), b.len());
    assert!(crate::free(id));
}

#[test]
fn the_host_never_gets_an_unshielded_child_of_a_closed_group() {
    use super::{Output, motion_tests::{packet, test_page}, queries, step};
    let id = test_page(r#"state closed = false
        ZStack {
            ZStack { Media("private:child").preventsCapture(false) }.preventsCapture(closed)
            Media("composer:field")
        }"#);
    let kinds = [Input::Int(Kind::Media as i64)];
    for controls in [true, false] {
        let mut cursor = 0;
        for (closed, mounted, removed) in [(false, 2, 0), (true, 1, 1), (true, 0, 0), (false, 2, 0)] {
            assert_eq!(step(id, Some(&packet(Some(closed), None)), Output::Advance).state, crate::DONE);
            let b = queries::query(id, &[Input::Text("mediaSlots"), Input::List(&kinds), Input::Int(cursor), Input::Bool(controls)]).unwrap();
            assert_eq!(u32::from_le_bytes(b[8..12].try_into().unwrap()), mounted);
            if cursor != 0 { assert_eq!(u32::from_le_bytes(b[12..16].try_into().unwrap()), removed); }
            if closed { assert!(!b.windows(13).any(|s| s == b"private:child")); }
            cursor = i64::from_le_bytes(b[..8].try_into().unwrap());
        }
    }
    assert!(crate::free(id));
}

#[test]
fn hosted_controls_stay_mounted_while_an_ancestor_is_busy() {
    use super::{Output, motion_tests::{packet, test_page}, queries, step};
    let kinds = [Input::Int(Kind::Media as i64), Input::Int(Kind::TextField as i64)];
    let id = test_page(r#"state active = false
        state name = "Work"
        VStack {
            Media("folder").frame(width: 60, height: 60)
            TextField(text: $name).frame(width: 90, height: 24)
        }.busy(active)"#);
    let mut frames = Vec::new();
    for busy in [false, true, false] {
        assert_eq!(step(id, Some(&packet(Some(busy), None)), Output::Advance).state, crate::DONE);
        let native = queries::query(id, &[Input::Text("native"), Input::List(&[Input::Int(Kind::Media as i64)])]);
        assert_eq!(native, Some(vec![3]));
        let slots = queries::query(id, &[Input::Text("mediaSlots"), Input::List(&kinds), Input::Int(0), Input::Bool(true), Input::List(&[])]).unwrap();
        assert_eq!(slots[8..12], 2u32.to_le_bytes(), "busy {busy}");
        let mut at = 16;
        for _ in 0..2 {
            let size = u32::from_le_bytes(slots[at..at + 4].try_into().unwrap()) as usize;
            let record = &slots[at + 4..at + 4 + size];
            assert_eq!(record[65] & 16 != 0, busy);
            frames.push(record[25..57].to_vec());
            at += 4 + size;
        }
    }
    assert_eq!(frames[..2], frames[2..4]);
    assert_eq!(frames[..2], frames[4..]);
}

#[test]
fn a_view_in_a_matched_card_is_placed_and_flies_with_the_card() {
    use super::{Output, motion_tests::{packet, test_page}, queries, step};
    let kinds = Input::List(&[Input::Int(Kind::Media as i64)]);
    let flight = r#".matchedGeometry("card").animation(duration: 1, curve: "linear").margin(leading: on ? 60 : 10, top: on ? 120 : 20)"#;
    let twins = r#"Rect().fill("blue").frame(width: 100, height: 40).id("twin"); Media("panel").frame(width: 100, height: 40)"#;
    for (native, card) in [
        (1, format!("ZStack(alignment: .topLeading) {{ {twins} }}.frame(width: on ? 160 : 120, height: on ? 80 : 60){flight}")),
        (3, format!(r#"ZStack(alignment: .topLeading) {{ Rect().fill("blue").frame(width: 100, height: 40).id("twin") }}.matchedGeometry("twin").animation(duration: 1, curve: "linear").margin(leading: on ? 60 : 10, top: on ? 120 : 20); Media("panel").frame(width: 100, height: 40){flight}"#)),
    ] {
        let id = test_page(&format!("state moved = false\nZStack(alignment: .topLeading) {{ for on in [moved] key on {{ {card} }} }}.fillWidth().fillHeight()"));
        let place = || {
            let slots = queries::query(id, &[Input::Text("mediaSlots"), kinds, Input::Int(0), Input::Bool(true)]).unwrap();
            assert_eq!(slots[8..12], 1u32.to_le_bytes(), "{card}");
            [45, 53, 61, 69].map(|at| f64::from_le_bytes(slots[at..at + 8].try_into().unwrap()))
        };
        assert_eq!(place(), [10., 20., 100., 40.]);
        assert_eq!(step(id, Some(&packet(Some(true), None)), Output::Advance).state, crate::DONE);
        for (time, [x, y]) in [(0., [10., 20.]), (0.25, [22.5, 45.]), (0.5, [35., 70.]), (1.5, [60., 120.])] {
            let bytes = [b"LPI0".as_slice(), &f64::to_le_bytes(time)].concat();
            assert_eq!(step(id, Some(&bytes), Output::Advance).state, crate::DONE);
            assert_eq!(place(), [x, y, 100., 40.], "{card} at {time}");
            assert_corners_near(project_corners(place(), Matrix::IDENTITY), drawn_twin_corners(id), &format!("{card} at {time}"));
        }
        assert_eq!(queries::query(id, &[Input::Text("native"), kinds]), Some(vec![native]));
        assert!(crate::free(id));
    }
}

#[cfg(test)]
fn project_corners(frame: [f64; 4], m: Matrix) -> [[f64; 2]; 4] {
    let [x, y, w, h] = frame;
    let m = m.0;
    [[x, y], [x + w, y], [x, y + h], [x + w, y + h]].map(|[px, py]| {
        let pw = px * m[3] + py * m[7] + m[15];
        [(px * m[0] + py * m[4] + m[12]) / pw, (px * m[1] + py * m[5] + m[13]) / pw]
    })
}

#[cfg(test)]
fn drawn_twin_corners(id: u64) -> [[f64; 2]; 4] {
    use loom_runtime::display::{Effect, Step};
    super::with_page_snapshot(id, |s| {
        let scene = s.display.drawing().unwrap();
        let mut stack: Vec<(usize, Matrix)> = Vec::new();
        for (i, cmd) in scene.commands.iter().enumerate() {
            while stack.last().is_some_and(|&(end, _)| i >= end) { stack.pop(); }
            match cmd.step {
                Step::Group { effect: Effect::Transform(t), end } => stack.push((
                    end as usize,
                    Matrix([t.a, t.b, 0., 0., t.c, t.d, 0., 0., 0., 0., 1., 0., t.tx, t.ty, 0., 1.]),
                )),
                Step::Group { effect: Effect::Project { matrix, anchor: [ax, ay] }, end } => {
                    let m = scene.matrices[matrix as usize];
                    stack.push((end as usize, m.translated(-ax, -ay, 0.).concat(Matrix::IDENTITY.translated(ax, ay, 0.))));
                }
                Step::Fill { shell, .. } if s.layout.id(s.session, cmd.element) == "twin" => {
                    let total = stack.iter().rev().fold(Matrix::IDENTITY, |acc, &(_, m)| acc.concat(m));
                    let f = shell.frame;
                    return project_corners([f.x, f.y, f.width, f.height], total);
                }
                _ => {}
            }
        }
        panic!("twin not drawn");
    }).unwrap()
}

#[cfg(test)]
fn slot_probe_corners(id: u64) -> ([[f64; 2]; 4], u8) {
    let packet = super::queries::query(id, &[Input::Text("mediaSlots")]).unwrap();
    assert_eq!(u32::from_le_bytes(packet[..4].try_into().unwrap()), 1);
    let f = |at: usize| f64::from_le_bytes(packet[at..at + 8].try_into().unwrap());
    let frame = [f(25), f(33), f(41), f(49)];
    let flags = packet[65];
    let matrix = if flags & 32 != 0 {
        Matrix(std::array::from_fn(|i| f(74 + i * 8)))
    } else {
        Matrix::IDENTITY
    };
    (project_corners(frame, matrix), flags)
}

#[cfg(test)]
fn assert_corners_near(got: [[f64; 2]; 4], want: [[f64; 2]; 4], label: &str) {
    for (g, w) in got.iter().zip(&want) {
        assert!((g[0] - w[0]).abs() < 1e-6 && (g[1] - w[1]).abs() < 1e-6, "{label}: got {got:?} want {want:?}");
    }
}

#[cfg(test)]
fn pointer_at(id: u64, time: f64, point: Option<[f64; 2]>) {
    use loom_runtime::controls::{Point, actions::Tap, batch::{Input as Control, TimedInput}};
    let handle = super::find::<super::PageHandle>(id).unwrap();
    let mut guard = handle.lock().unwrap();
    let live = guard.as_mut().unwrap();
    live.surface.now = time;
    let event = match point {
        Some([x, y]) => Control::Hover { point: Point { x, y }, leave_local: None, content_changed: false },
        None => Control::LeaveLook,
    };
    live.page.step_inputs(&[], &[TimedInput { time, event }], live.surface, &mut live.metrics, |_, _, _| Tap::default()).unwrap();
    super::perform(live, live.surface, &[], &[], super::Output::Advance).unwrap();
}

#[cfg(test)]
fn max_corner_shift(a: [[f64; 2]; 4], b: [[f64; 2]; 4]) -> f64 {
    a.iter().zip(&b).fold(0_f64, |best, (p, q)| best.max((p[0] - q[0]).hypot(p[1] - q[1])))
}

#[test]
fn a_hosted_media_slot_matches_the_drawn_twin_under_pointer_tilt() {
    use super::{Output, motion_tests::{schedule, test_page}, step};
    let id = test_page(r#"ZStack(alignment: .topLeading) {
        ZStack(alignment: .topLeading) {
            ZStack { Rect().fill("blue").frame(width: 30, height: 20).id("twin") }.frame(width: 30, height: 20)
                .offset(x: 40, y: 30).pointerTransform(reference: "card", parallaxX: 4, parallaxY: 4, returnSpring: 0.2)
            ZStack { Media("probe").frame(width: 30, height: 20) }.frame(width: 30, height: 20)
                .offset(x: 40, y: 30).pointerTransform(reference: "card", parallaxX: 4, parallaxY: 4, returnSpring: 0.2)
        }.frame(width: 200, height: 120)
            .pointerTransform(reference: "card", pitch: 6.5, yaw: 6.5, perspective: 800, origin: [0, 0], returnSpring: 0.2)
            .transform(matrix: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, -0.0005, 0, 0, 0, 1]).id("face")
    }.frame(width: 200, height: 120).id("card")"#);
    let advance = |time: f64| {
        let bytes = [b"LPI0".as_slice(), &time.to_le_bytes()].concat();
        assert_eq!(step(id, Some(&bytes), Output::Advance).state, crate::DONE);
    };
    advance(1.0);
    let (rest, rest_flags) = slot_probe_corners(id);
    assert_eq!(rest_flags & 1, 0);
    assert!(!schedule(id).0);
    assert_corners_near(rest, drawn_twin_corners(id), "rest");
    pointer_at(id, 1.0, Some([180., 10.]));
    let mut peak = 0_f64;
    for frame in 1..=30 {
        advance(1.0 + f64::from(frame) / 60.);
        let (slot, flags) = slot_probe_corners(id);
        assert_eq!(flags & 1, 0);
        assert_corners_near(slot, drawn_twin_corners(id), &format!("tilt frame={frame}"));
        peak = peak.max(max_corner_shift(slot, rest));
    }
    assert!(peak > 2., "peak shift was {peak}");
    pointer_at(id, 1.6, None);
    for frame in 1..=90 {
        advance(1.6 + f64::from(frame) / 60.);
        let (slot, flags) = slot_probe_corners(id);
        assert_eq!(flags & 1, 0);
        assert_corners_near(slot, drawn_twin_corners(id), &format!("return frame={frame}"));
    }
    assert!(!schedule(id).0);
    assert_corners_near(slot_probe_corners(id).0, rest, "settled");
    assert!(crate::free(id));
}

#[test]
fn a_hosted_media_slot_matches_fit_thickness_shift_rotate_raw_and_roll() {
    use super::{Output, motion_tests::{schedule, test_page}, queries, step};
    let id = test_page(r#"ZStack(alignment: .topLeading) {
        ZStack(alignment: .topLeading) {
            Rect().fill("blue").frame(width: 40, height: 24).id("twin")
            Media("probe").frame(width: 40, height: 24)
        }.frame(width: 160, height: 100)
            .pointerTransform(reference: "card", pitch: 14, yaw: 18, perspective: 300, fit: true, thickness: 12, shift: true, parallaxX: 5, parallaxY: -3, rotate: 12, raw: true, returnSpring: 0).id("face")
    }.frame(width: 160, height: 100).id("card")"#);
    let advance = |time: f64| {
        let bytes = [b"LPI0".as_slice(), &time.to_le_bytes()].concat();
        assert_eq!(step(id, Some(&bytes), Output::Advance).state, crate::DONE);
    };
    advance(1.0);
    let (rest, rest_flags) = slot_probe_corners(id);
    assert_eq!(rest_flags & 33, 0);
    assert!(!schedule(id).0);
    assert_corners_near(rest, drawn_twin_corners(id), "rest");
    assert_eq!(queries::query(id, &[Input::Text("pointerTransform"), Input::Text("roll"), Input::Text("card"), Input::Double(0.25)]), Some(vec![3]));
    pointer_at(id, 1.0, Some([140., 15.]));
    let mut peak = 0_f64;
    for frame in 1..=30 {
        advance(1.0 + f64::from(frame) / 60.);
        let (slot, flags) = slot_probe_corners(id);
        assert_eq!(flags & 1, 0);
        assert_corners_near(slot, drawn_twin_corners(id), &format!("rich frame={frame}"));
        peak = peak.max(max_corner_shift(slot, rest));
    }
    assert!(peak > 2., "rich peak shift was {peak}");
    assert_eq!(queries::query(id, &[Input::Text("pointerTransform"), Input::Text("roll"), Input::Text("card"), Input::Double(0.)]), Some(vec![3]));
    pointer_at(id, 1.6, None);
    for frame in 1..=90 {
        advance(1.6 + f64::from(frame) / 60.);
        let (slot, flags) = slot_probe_corners(id);
        assert_eq!(flags & 1, 0);
        assert_corners_near(slot, drawn_twin_corners(id), &format!("rich return frame={frame}"));
    }
    let (settled, settled_flags) = slot_probe_corners(id);
    assert_eq!(settled_flags & 33, 0);
    assert!(!schedule(id).0);
    assert_corners_near(settled, rest, "rich settled");
    assert!(crate::free(id));
}

#[test]
fn a_motion_that_a_layer_plays_leaves_the_slot_where_the_layout_puts_it() {
    use super::{host, motion_tests::{change, hosted, test_document, test_page}, queries};
    let media = r#"Media("m").frame(width: 50, height: 40)"#;
    let seconds = r#"animation(duration: 0.4, curve: "linear")"#;
    for (content, start) in [
        (format!(r#"if on {{ {media}.transition("grow@0.2/0.4/linear") }}"#), [0., 0., 50., 40.]),
        (format!(r#"if on {{ {media}.transition("slideBottom/0.4/linear") }}"#), [0., 0., 50., 40.]),
        (format!(r#"if on {{ ZStack {{ {media} }}.transition("grow@0.2/0.4/linear") }}"#), [0., 0., 50., 40.]),
        (format!("{media}.margin(leading: on ? 80 : 0).{seconds}"), [80., 0., 50., 40.]),
        (format!("{media}.offset(x: on ? 80 : 0).{seconds}"), [0., 0., 50., 40.]),
        (format!(r#"if on {{ {media}.margin(leading: 80).matchedGeometry("m").{seconds} }} else {{ {media}.matchedGeometry("m").{seconds} }}"#), [80., 0., 50., 40.]),
    ] {
        let source = format!("state on = false\nZStack(alignment: .topLeading) {{ {content} }}.fillWidth().fillHeight()");
        let pages = [test_page(&source), hosted(host::tests::hosted_document(&test_document(&source), 1))];
        for page in pages { change(page, 0.5, false); }
        for time in [1., 1.2, 1.5] {
            let [drawn, layered] = pages.map(|page| {
                change(page, time, true);
                let bytes = queries::query(page, &[Input::Text("mediaSlots")]).unwrap();
                [25, 33, 41, 49].map(|i| f64::from_le_bytes(bytes[i..i + 8].try_into().unwrap()))
            });
            if time == 1. { assert_eq!(drawn, start, "{content}"); }
            for (a, b) in drawn.into_iter().zip(layered) { assert!((a - b).abs() < 0.001, "{content} at {time}: {drawn:?} {layered:?}"); }
        }
        for page in pages { assert!(crate::free(page)); }
    }
}

#[cfg(test)]
type Track = (u8, [f64; 5], Vec<Vec<f64>>);

#[cfg(test)]
fn slot_tracks(id: u64) -> Vec<Track> {
    let packet = super::queries::query(id, &[Input::Text("mediaSlots")]).unwrap();
    let float = |at: usize| f64::from_le_bytes(packet[at..at + 8].try_into().unwrap());
    let count = |at: usize| u32::from_le_bytes(packet[at..at + 4].try_into().unwrap()) as usize;
    let (mut at, mut found) = (74, Vec::new());
    for _ in 0..count(70) {
        if packet[at] < 6 { break }
        let (rows, width) = (count(at + 41), count(at + 45) + 1);
        let row = |i: usize| (0..width).map(|j| float(at + 49 + (i * width + j) * 8)).collect();
        found.push((packet[at], std::array::from_fn(|i| float(at + 1 + i * 8)), (0..rows).map(row).collect()));
        at += 49 + rows * width * 8;
    }
    found
}

#[cfg(test)]
fn moment(rows: &[Vec<f64>], progress: f64) -> Vec<f64> {
    let after = rows.iter().position(|row| row[0] >= progress).unwrap().max(1);
    let (a, b) = (&rows[after - 1], &rows[after]);
    let by = (progress - a[0]) / (b[0] - a[0]);
    a[1..].iter().zip(&b[1..]).map(|(a, b)| a + (b - a) * by).collect()
}

#[cfg(test)]
fn rest_frame(corners: [[f64; 2]; 4]) -> [f64; 4] {
    let [a, _, _, d] = corners;
    [a[0], a[1], d[0] - a[0], d[1] - a[1]]
}

#[test]
fn hosted_media_follows_the_matrix_keyframes_of_its_own_and_of_its_ancestors() {
    use super::{host, motion_tests::{change, hosted, schedule, test_document, test_page}, queries};
    let still = "[1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]";
    for frames in [
        format!("matrix: on ? [[0.8, 0, 0, 0, 0, 0.6, 0.8, -0.002, 0, -0.8, 0.6, 0, 15, 25, 0, 1], {still}] : []"),
        format!("matrix: on ? [[1, 0, 0, 0.001, 0, 0.8, 0, -0.002, 0, 0, 1, 0, 15, 25, 0, 1], {still}] : [], opacity: on ? [0.5, 1] : []"),
        format!("matrix: on ? [[1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, -0.002, 0, 0, 0, 1], {still}] : [], x: on ? [20, 0] : [], y: on ? [10, 0] : []"),
        format!("matrix: on ? [[1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 40, 0, 0, 1], {still}, {still}] : [], times: [0, 0.25, 1]"),
    ] {
        let keys = format!(r#".keyframes({frames}, duration: 0.4, curve: "linear")"#);
        let own = format!(r#"Media("probe").frame(width: 40, height: 24){keys}"#);
        let outer = format!(r#"ZStack {{ Media("probe").frame(width: 40, height: 24) }}.frame(width: 40, height: 24){keys}"#);
        for media in [own, outer] {
            let source = format!(r#"state on = false
                ZStack(alignment: .topLeading) {{
                    ZStack {{ Rect().fill("blue").frame(width: 40, height: 24).id("twin") }}.frame(width: 40, height: 24){keys}
                    {media}
                }}.fillWidth().fillHeight()"#);
            let pages = [test_page(&source), hosted(host::tests::hosted_document(&test_document(&source), 1))];
            for page in pages { change(page, 0.5, false); }
            let rest = slot_probe_corners(pages[0]).0;
            for time in [1., 1.05, 1.2, 1.3, 1.5] {
                for page in pages { change(page, time, true); }
                let [(drawn, flags), (still, mac)] = pages.map(slot_probe_corners);
                assert_eq!((flags & 5, mac & 37), (0, 0));
                assert_corners_near(still, rest, "the hosted view rests under its animation");
                assert_corners_near(drawn, drawn_twin_corners(pages[0]), &format!("{frames} at {time}"));
                if time == 1. || time == 1.5 { assert_eq!(max_corner_shift(drawn, rest) > 1., time == 1.); }
                if time == 1. && frames.contains(", x: on") {
                    let slot = queries::query(pages[0], &[Input::Text("mediaSlots")]).unwrap();
                    let number = |i: usize| f64::from_le_bytes(slot[74 + i * 8..82 + i * 8].try_into().unwrap());
                    assert_eq!((number(11), number(12), number(13)), (-0.002, 20., 10.));
                }
                let tracks = slot_tracks(pages[1]);
                let next = schedule(pages[1]);
                if time == 1.5 { assert_eq!((tracks.len(), next), (0, (false, f64::INFINITY))); continue }
                assert!(!next.0 && (next.1 - 1.4).abs() < 1e-9, "{frames} at {time}: {next:?}");
                let [(6, span, rows)] = &tracks[..] else { panic!("{frames}: {}", tracks.len()) };
                assert_eq!(*span, [1., 0.4, 0., 1., 0.]);
                let shown = project_corners(rest_frame(rest), Matrix(moment(rows, (time - 1.) / 0.4).try_into().unwrap()));
                assert_corners_near(shown, drawn, &format!("hosted {frames} at {time}"));
            }
            for page in pages { assert!(crate::free(page)); }
        }
    }
}

#[test]
fn hosted_media_shows_only_what_its_moving_window_lets_through() {
    use super::{Output, motion_tests::{packet, test_page}, queries, step};
    let id = test_page(r#"state on = false
        ZStack(alignment: .topLeading) {
            Media("probe").frame(width: 100, height: 60).keyframes(
                matrix: on ? [[1, 0, 0, 0, 0, 0.7071, 0.7071, -0.0014, 0, -0.7071, 0.7071, 0, 0, 0, 0, 1], [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]] : [],
                maskRect: on ? [[-1000, 30, 2000, 1000], [-1000, -1000, 2000, 2000]] : [], duration: 0.5, curve: "linear")
        }.fillWidth().fillHeight()"#);
    let slot = |controls| {
        let bytes = queries::query(id, &[Input::Text("mediaSlots"), Input::List(&[Input::Int(Kind::Media as i64)]), Input::Int(0), Input::Bool(controls)]).unwrap();
        bytes[24..].to_vec()
    };
    assert_eq!(step(id, Some(&packet(Some(true), None)), Output::Advance).state, crate::DONE);
    let float = |p: &[u8], at: usize| f64::from_le_bytes(p[at..at + 8].try_into().unwrap());
    let rect = |p: &[u8]| [0, 1, 2, 3].map(|i| float(p, 75 + i * 8));
    let own = Matrix([1., 0., 0., 0., 0., 0.7071, 0.7071, -0.0014, 0., -0.7071, 0.7071, 0., 0., 0., 0., 1.]);
    let window = slot(false);
    assert_eq!((window[61] & 1, u32::from_le_bytes(window[66..70].try_into().unwrap())), (0, 1));
    let start = rect(&window);
    let size = u32::from_le_bytes(window[117..121].try_into().unwrap()) as usize;
    let path = std::str::from_utf8(&window[121..121 + size]).unwrap();
    let points: Vec<f64> = path.split(|c: char| !(c.is_ascii_digit() || ".-e".contains(c))).filter_map(|n| n.parse().ok()).collect();
    let shown: Vec<_> = points.chunks(2).map(|q| {
        let (x, y) = (q[0] + start[0] - 50., q[1] + start[1] - 30.);
        30. + (x * own.0[1] + y * own.0[5]) / (x * own.0[3] + y * own.0[7] + own.0[15])
    }).collect();
    assert!(shown.iter().all(|&y| y >= 30. - 1e-6) && shown.iter().any(|y| (y - 30.).abs() < 1e-6) && shown.iter().any(|&y| y > 40.), "{shown:?}");
    assert_eq!(rect(&slot(true)), [-1000., 30., 2000., 1000.]);
    assert!(crate::free(id));
}

#[test]
fn a_hosted_view_gets_its_tilt_and_its_window_once() {
    use super::{host, motion_tests::{change, hosted, schedule, test_document, test_page}};
    let tilt = "[1, 0, 0, 0, 0, 0.7071, 0.7071, -0.0014, 0, -0.7071, 0.7071, 0, 0, 0, 0, 1], [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]";
    for (tilts, more) in [(true, ""), (false, ""), (true, "opacity: on ? [0.2, 1] : [], times: [0, 1], since: on ? 1 : 0, ")] {
        let matrix = if tilts { format!("{more}matrix: on ? [{tilt}] : [], ") } else { String::new() };
        let source = format!(r#"state on = false
            ZStack(alignment: .topLeading) {{
                Rect().fill("blue").frame(width: 100, height: 60).keyframes({matrix}duration: 0.4, curve: "linear").id("twin")
                Media("probe").frame(width: 100, height: 60)
                    .keyframes({matrix}maskRect: on ? [[-1000, 30, 2000, 1000], [-1000, -10, 2000, 1040]] : [], duration: 0.4, curve: "linear")
            }}.fillWidth().fillHeight()"#);
        let pages = [test_page(&source), hosted(host::tests::hosted_document(&test_document(&source), 1))];
        for page in pages { change(page, 0.5, false); }
        let rest = rest_frame(slot_probe_corners(pages[1]).0);
        for time in [1., 1.1, 1.3] {
            for page in pages { change(page, time, true); }
            let progress = (time - 1.) / 0.4;
            let next = schedule(pages[1]);
            assert!(!next.0 && (next.1 - 1.4).abs() < 1e-9, "{next:?}");
            let tracks = slot_tracks(pages[1]);
            assert_eq!(tracks.iter().map(|track| track.0).collect::<Vec<_>>(), if tilts { vec![6, 8] } else { vec![7] });
            assert!(tracks.iter().all(|track| track.1 == [1., 0.4, 0., 1., f64::from(more.contains("since"))]));
            let edge = rest[1] + 30. - 40. * progress;
            let shown = moment(&tracks[tracks.len() - 1].2, progress);
            if !tilts {
                assert!((rest[0] + shown[0] + 1000.).abs() < 1e-6 && (rest[1] + shown[1] - edge).abs() < 1e-6 && shown[2] == 2000.);
                continue;
            }
            let pose = Matrix(moment(&tracks[0].2, progress).try_into().unwrap());
            assert_corners_near(project_corners(rest, pose), drawn_twin_corners(pages[0]), "tilted");
            let points = shown.chunks(2).map(|p| project_corners([rest[0] + p[0], rest[1] + p[1], 0., 0.], pose)[0][1]);
            let top = points.fold(f64::INFINITY, f64::min);
            assert!((top - edge).abs() < 0.2, "{time}: {top} {edge}");
        }
        for page in pages { change(page, 1.5, true); }
        assert_eq!((slot_tracks(pages[1]).len(), schedule(pages[1])), (0, (false, f64::INFINITY)));
        for page in pages { assert!(crate::free(page)); }
    }
}
