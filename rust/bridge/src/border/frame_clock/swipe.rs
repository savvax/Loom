mod run;

use crate::border::{Number, guard, lend, lend_written, overlaps};
use crate::{FAILED_ANSWER, LoomBridgeAnswer, REFUSED_ANSWER, find, keep};
use loom_motion::{
    Point, Size, SwipeLayout, SwipeMetrics, SwipeMotion, SwipeParameters,
    swipe_scene::{Attachment, Attachments, Change, Part, Property, Scene},
};
use loom_runtime::controls::{
    Point as HitPoint,
    reveal::{Delivery, Update as OptionUpdate},
    swipe,
    swipe_drawing::{Frame, Render, SwipeDrawing, Wake},
};
use std::sync::{Arc, Mutex};

#[repr(C)]
#[derive(Default)]
struct Delivered {
    action: u8,
    stop_tracking: bool,
    waiting: bool,
}

#[repr(C)]
#[derive(Default)]
struct Refresh {
    ended: bool,
    replace: bool,
    close: bool,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Draw {
    now: f64,
    x: f64,
    y: f64,
    translation: f64,
    settle: bool,
    surface: bool,
    strip_follows: bool,
    surface_follows: bool,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Update {
    x: f64,
    y: f64,
    index: usize,
    start: usize,
    count: usize,
    part: u8,
    property: u8,
    path: u8,
    remove: u8,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Key {
    time: f64,
    x: f64,
    y: f64,
    relative: f64,
}

impl Number for Update {}
impl Number for Key {}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct IconChange {
    time: f64,
    button: usize,
    playing: bool,
}

#[repr(C)]
struct Batch {
    rest: LoomBridgeAnswer,
    duration: f64,
    end: f64,
    wake: f64,
    offset: f64,
    updates: usize,
    keys: usize,
    icons: usize,
    generation: u64,
}

impl Batch {
    fn empty() -> Self {
        Self {
            rest: REFUSED_ANSWER,
            duration: 0.,
            end: 0.,
            wake: 0.,
            offset: 0.,
            updates: 0,
            keys: 0,
            icons: 0,
            generation: 0,
        }
    }
}

struct Stage {
    layout: Arc<SwipeLayout>,
    drawing: SwipeDrawing,
    keys: Vec<Key>,
    icons: Vec<IconChange>,
}

fn capacity(buttons: usize) -> usize {
    2 * Scene::max_tracks(buttons)
}

fn open(layout: u64) -> LoomBridgeAnswer {
    let Some(layout) = find::<SwipeLayout>(layout) else {
        return REFUSED_ANSWER;
    };
    let size = capacity(layout.buttons.len());
    keep(
        |_| size,
        || {
            Some(Mutex::new(Stage {
                layout,
                drawing: SwipeDrawing::default(),
                keys: Vec::new(),
                icons: Vec::new(),
            }))
        },
    )
}

impl Update {
    fn from_change(change: Change<'_>, keys: &mut Vec<Key>) -> Self {
        let mut update = Self::default();
        let (part, property) = match change {
            Change::Remove(part, property) => {
                update.remove = 1;
                (part, property)
            }
            Change::Set(part, property, value) => {
                [update.x, update.y, _] = value.components;
                (part, property)
            }
            Change::Animate(track) => {
                update.start = keys.len();
                let end = track.final_value().components[0];
                let steps = track.samples() - 1;
                keys.extend(track.timed_values(steps).map(|(time, v)| {
                    let [x, y, _] = v.components;
                    Key {
                        time,
                        x,
                        y,
                        relative: x - end,
                    }
                }));
                update.count = keys.len() - update.start;
                update.path = match track.key_path() {
                    "position.x" => 1,
                    "bounds.size.width" => 2,
                    "transform.translation.x" => 3,
                    _ => 0,
                };
                (track.part, track.property)
            }
        };
        (update.part, update.index) = match part {
            Part::Row => (0, 0),
            Part::Strip => (1, 0),
            Part::Surface => (2, 0),
            Part::Slot(i) => (3, i),
            Part::Background(i) => (4, i),
            Part::Icon(i) => (5, i),
            Part::Title(i) => (6, i),
        };
        update.property = match property {
            Property::Position => 0,
            Property::Bounds => 1,
            Property::Opacity => 2,
            Property::CornerRadius => 3,
            Property::Transform => 4,
            Property::ContentScale => 5,
        };
        update
    }
}

impl Stage {
    fn draw(
        &mut self,
        motion: &SwipeMotion,
        input: Draw,
        flags: &[u8],
        updates: &mut [Update],
    ) -> Option<Batch> {
        let buttons = self.layout.buttons.len();
        if updates.len() < capacity(buttons) || flags.len() != buttons && input.settle {
            return None;
        }
        let scene = Scene {
            layout: &self.layout,
            row: true,
            surface: input.surface,
            strip_follows: input.strip_follows,
            surface_follows: input.surface_follows,
            origin: Point {
                x: input.x,
                y: input.y,
            },
        };
        self.keys.clear();
        self.icons.clear();
        let mut batch = Batch::empty();
        batch.generation = self.drawing.generation();
        batch.offset = input.translation;
        let mut put = |change: Change<'_>| {
            if let Change::Animate(track) = change {
                batch.duration =
                    (track.samples() - 1) as f64 / loom_motion::swipe_scene::FRAME_RATE;
            }
            if let Change::Set(Part::Row, _, value) = change {
                batch.offset = value.components[0];
            }
            updates[batch.updates] = Update::from_change(change, &mut self.keys);
            batch.updates += 1;
        };
        if input.settle {
            let icons: Vec<_> = flags
                .iter()
                .enumerate()
                .filter_map(|(i, &flag)| (flag != 0).then_some(i))
                .collect();
            let playing: Vec<_> = flags.iter().map(|&flag| flag == 2).collect();
            let frame = Frame {
                now: input.now,
                row_translation: input.translation,
                icons: &icons,
                playing: &playing,
            };
            let (rest, end, wake) =
                self.drawing
                    .predict(motion, &scene, frame, put, |time, button, playing| {
                        self.icons.push(IconChange {
                            time,
                            button,
                            playing,
                        });
                    });
            batch.wake = wake;
            batch.end = end;
            batch.rest = keep(|_| 0, || Some(Mutex::new(rest)));
        } else {
            self.drawing
                .applied
                .current(&scene, motion, input.translation, &mut put);
        }
        batch.keys = self.keys.len();
        batch.icons = self.icons.len();
        Some(batch)
    }
}

#[repr(C)]
#[derive(Default)]
struct Schedule {
    deadline: f64,
    generation: u64,
    icons: usize,
    drag: bool,
    deferred: bool,
}

#[repr(C)]
#[derive(Default)]
struct Timer {
    time: f64,
    draw: bool,
    rest: bool,
}

fn with_drawing<T>(
    id: u64,
    motion: u64,
    call: impl FnOnce(&mut Stage, &SwipeMotion) -> T,
) -> Option<T> {
    let stage = find::<Mutex<Stage>>(id)?;
    let motion = find::<Mutex<SwipeMotion>>(motion)?;
    let active = motion.lock().ok()?;
    let mut stage = stage.lock().ok()?;
    Some(call(&mut stage, &active))
}

#[repr(C)]
#[derive(Default)]
struct Clock {
    frame_rate: f64,
    fill_hold: f64,
    update_timeout: f64,
}

#[repr(C)]
#[derive(Default)]
struct Distances {
    open: f64,
    confirmation: f64,
    armed: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Title {
    width: f64,
    icon: u8,
}

impl Number for Title {}

#[repr(C)]
#[derive(Default)]
struct Mount {
    scale: f64,
    width: f64,
    inset: f64,
    surface_z: f64,
    surface: Size,
    strip_follows: bool,
    surface_follows: bool,
}

control_calls! {
    fn loom_swipe_order(direction:f64,count:usize,index:usize) -> usize = 0,
        swipe::drawing_order(direction, count).nth(index).unwrap_or_default();
    fn loom_swipe_accepts(x:f64,y:f64,left:f64,top:f64,width:f64,height:f64,opacity:f64,scale:f64) -> bool = false, {
        let frame = loom_runtime::model::Frame { x: left, y: top, width, height };
        swipe::accepts_button(HitPoint { x, y }, (frame, opacity, scale))
    };
    fn loom_swipe_hit_button(layout:u64,motion:u64,x:f64,y:f64) -> isize = -1, {
        find::<SwipeLayout>(layout).and_then(|layout| {
            let motion = find::<Mutex<SwipeMotion>>(motion)?;
            let active = motion.lock().ok()?;
            swipe::hit_button(&layout, &active, HitPoint { x, y })
        }).map_or(-1, |index| index as isize)
    };
    fn loom_swipe_deliver(motion:u64,delivered:bool,waiting:bool,busy:bool,enabled:bool,fill:bool,close_on_update:bool) -> Delivered = Delivered::default(), {
        let filling = || find::<Mutex<SwipeMotion>>(motion)
            .is_some_and(|m| m.lock().is_ok_and(|m| swipe::Motion::filling(&*m)));
        let Some(choice) = Delivery::choose(delivered, waiting, filling, busy, enabled, fill, close_on_update) else {
            return Delivered::default();
        };
        let action = match choice {
            Delivery::Fill => 1,
            Delivery::Update => 2,
            Delivery::Close => 3,
        };
        Delivered { action, stop_tracking: choice.stop_tracking(), waiting: choice.wait_for_update() }
    };
    fn loom_swipe_refresh(compatible:bool,equal:bool,active:bool,waiting:bool) -> Refresh = Refresh::default(), {
        let update = OptionUpdate::decide(compatible, equal, active, waiting);
        Refresh {
            ended: update == OptionUpdate::Ended,
            replace: matches!(update, OptionUpdate::Replace { .. }),
            close: matches!(update, OptionUpdate::Close | OptionUpdate::Replace { close: true }),
        }
    };
    fn loom_swipe_clock() -> Clock = Clock::default(), Clock {
        frame_rate: swipe::FRAME_RATE,
        fill_hold: swipe::FILL_HOLD,
        update_timeout: swipe::UPDATE_TIMEOUT,
    };
    fn loom_swipe_sideways(dx:f64,dy:f64) -> bool = false, loom_motion::is_sideways(dx, dy);
    fn loom_swipe_distances(p:SwipeParameters) -> Distances = Distances::default(), Distances {
        open: p.open_distance(),
        confirmation: p.confirmation_distance(),
        armed: p.armed_distance(),
    };
    fn loom_swipe_metrics(height:f64,icons:bool,scale:f64,line:f64) -> SwipeMetrics = SwipeMetrics::new(0.,false,0.,0.),
        SwipeMetrics::new(height, icons, scale, line);
    fn loom_swipe_fit(height:f64,titles:*const Title,count:usize,pills:bool,line:f64) -> SwipeMetrics = SwipeMetrics::new(0.,false,0.,0.),
        lend(titles, count, |titles| {
            let titles = titles.unwrap_or_default().iter().map(|t| (t.width, t.icon != 0));
            SwipeMetrics::fit_titles(height, titles, pills, line)
        });
    fn loom_swipe_mount(width:f64,height:f64,trailing:f64,inset:f64,scale:f64,masked:bool,held:bool,contents:bool) -> Mount = Mount::default(), {
        let width = (width - trailing.max(0.)).max(0.);
        let attachments = Attachments::new(masked || held, contents, Point::default(), Size { width, height }, inset);
        let surface_follows = attachments.surface == Attachment::RowBack;
        Mount {
            scale: scale.max(1.),
            width,
            inset: attachments.surface_frame.origin.x,
            surface_z: if surface_follows { -2. } else { 0. },
            surface: attachments.surface_frame.size,
            strip_follows: attachments.strip == Attachment::RowFront,
            surface_follows,
        }
    };
    fn loom_swipe_render(id:u64,motion:u64,now:f64,idle_delay:f64,flags:*const u8,count:usize) -> Schedule = Schedule::default(),
        lend(flags, count, |flags| {
            let flags = flags.unwrap_or_default();
            with_drawing(id, motion, |stage, active| {
                if flags.len() != stage.layout.buttons.len() { return Schedule::default() }
                stage.icons.clear();
                for (button, &flag) in flags.iter().enumerate().filter(|(_, f)| **f != 0) {
                    let playing = loom_motion::icon_plays_in(active, button, &stage.layout, flag == 2);
                    if playing != (flag == 2) {
                        stage.icons.push(IconChange { time: now, button, playing });
                    }
                }
                let mut schedule = Schedule { icons: stage.icons.len(), ..Schedule::default() };
                match stage.drawing.request(active, now, idle_delay) {
                    Render::Now => (),
                    Render::Drag { deadline } => {
                        schedule.drag = true;
                        schedule.deadline = deadline;
                    }
                    Render::Deferred(generation) => {
                        schedule.deferred = true;
                        schedule.generation = generation;
                    }
                }
                schedule
            }).unwrap_or_default()
        });
    fn loom_swipe_current(id:u64,generation:u64) -> bool = false,
        find::<Mutex<Stage>>(id).is_some_and(|s| s.lock().is_ok_and(|s| s.drawing.is_current(generation)));
    fn loom_swipe_waiting(id:u64) -> bool = false,
        find::<Mutex<Stage>>(id).is_some_and(|s| s.lock().is_ok_and(|s| s.drawing.waiting()));
    fn loom_swipe_wake(id:u64,motion:u64,time:f64,now:f64,live:bool) -> Timer = Timer::default(), {
        with_drawing(id, motion, |stage, active| match stage.drawing.wake_at(active.state(), time, now, live) {
            Wake::Ignore => Timer::default(),
            Wake::Draw(time) => Timer { time, draw: true, rest: false },
            Wake::In(time) => Timer { time, ..Timer::default() },
            Wake::Rest => Timer { time: now.max(time), draw: false, rest: true },
        }).unwrap_or_default()
    };
    fn loom_swipe_stage(layout:u64) -> LoomBridgeAnswer = FAILED_ANSWER, open(layout);
    fn loom_swipe_draw(id:u64,motion:u64,frame:Draw,icons:*const u8,buttons:usize,updates:*mut Update,length:usize) -> Batch = Batch::empty(), {
        if overlaps(icons, buttons, updates, length) { return Batch::empty() }
        lend(icons, buttons, |flags| lend_written(updates, length, |out| {
            let flags = if buttons == 0 { &[] } else { flags? };
            let out = out?;
            with_drawing(id, motion, |stage, active| stage.draw(active, frame, flags, out))?
        })).unwrap_or_else(Batch::empty)
    };
    fn loom_swipe_keys(id:u64,output:*mut Key,count:usize) -> bool = false, {
        lend_written(output, count, |out| {
            let stage = find::<Mutex<Stage>>(id)?;
            let stage = stage.lock().ok()?;
            if count != stage.keys.len() { return None }
            out?.copy_from_slice(&stage.keys);
            Some(())
        }).is_some()
    };
    fn loom_swipe_icon_change(id:u64,index:usize) -> IconChange = IconChange::default(), {
        find::<Mutex<Stage>>(id).and_then(|stage| stage.lock().ok()?.icons.get(index).copied()).unwrap_or_default()
    };
}

#[test]
fn swipe_measurements_cover_titles_and_row_attachments() {
    let titles = [
        Title {
            width: 80.,
            icon: 1,
        },
        Title {
            width: 42.,
            icon: 0,
        },
    ];
    let fit = |pills| loom_swipe_fit(70., titles.as_ptr(), titles.len(), pills, 14.);
    let m = fit(false);
    assert_eq!(m.shape.width, 40.);
    assert_eq!(m.spacing, 26.);
    assert_eq!(m.edge_inset, 23.);
    assert_eq!(fit(true).shape.width, 87.);
    let empty = loom_swipe_fit(70., std::ptr::null(), 0, false, 14.);
    assert_eq!(empty, loom_swipe_metrics(70., false, 0.8, 14.));
    let attached = loom_swipe_mount(100., 60., 8., 2., 2., false, false, false);
    assert!(attached.strip_follows && attached.surface_follows);
    assert_eq!(
        attached.surface,
        Size {
            width: 88.,
            height: 56.
        }
    );
    let drawn = loom_swipe_mount(100., 60., 8., 2., 2., false, false, true);
    assert!(drawn.strip_follows && !drawn.surface_follows);
    let held = loom_swipe_mount(100., 60., 110., 2., 0., false, true, false);
    assert!(!held.strip_follows && !held.surface_follows);
    assert_eq!((held.surface.width, held.scale), (0., 1.));
}

#[test]
fn swipe_batch_keeps_the_drag_and_transfers_the_compressed_animation() {
    use loom_motion::{ButtonLabel, Size, SwipeIcon, SwipeMetrics};
    let size = Size {
        width: 24.,
        height: 24.,
    };
    let buttons = vec![ButtonLabel {
        title: size,
        icon: Some(SwipeIcon {
            size,
            offset: 0.,
            fits: true,
        }),
    }];
    let layout = SwipeLayout {
        metrics: SwipeMetrics::fitting(70., &buttons, false, 14.),
        buttons,
        direction: -1.,
        size: Size {
            width: 400.,
            height: 70.,
        },
        scale: 2.,
    };
    let mut motion = SwipeMotion::default();
    motion.configure(layout.parameters(false));
    let distance = motion.parameters().open_distance();
    motion.settle(distance, 0., true, false);
    let layout = keep(|_| 0, || Some(layout)).id;
    let stage = loom_swipe_stage(layout);
    assert!(crate::free(layout));
    let motion = keep(|_| 0, || Some(Mutex::new(motion))).id;
    let mut updates = vec![Update::default(); stage.length];
    let flags = [1];
    let draw = |settle, out: &mut [Update]| {
        let frame = Draw {
            now: 5.,
            surface: true,
            settle,
            ..Default::default()
        };
        loom_swipe_draw(
            stage.id,
            motion,
            frame,
            flags.as_ptr(),
            flags.len(),
            out.as_mut_ptr(),
            out.len(),
        )
    };
    assert_eq!(draw(true, &mut updates[..1]).rest, REFUSED_ANSWER);
    assert_eq!(draw(false, &mut updates).updates, 17);
    assert_eq!(draw(false, &mut updates).updates, 0);
    let delay = swipe::idle_delay(None);
    assert_eq!(delay, 0.025);
    let render =
        |time| loom_swipe_render(stage.id, motion, time, delay, flags.as_ptr(), flags.len());
    let request = render(5.);
    assert!(request.deferred && !request.drag);
    assert!(loom_swipe_current(stage.id, request.generation));
    let batch = draw(true, &mut updates);
    assert_eq!(batch.generation, request.generation);
    assert_eq!(batch.rest.state, crate::DONE);
    assert_eq!(batch.offset, -distance);
    assert_eq!(batch.end, 5. + batch.duration);
    assert_eq!(batch.wake, batch.end);
    assert_eq!(batch.icons, 1);
    let icon = loom_swipe_icon_change(stage.id, 0);
    assert!(icon.playing && (5. ..=batch.end).contains(&icon.time));
    assert!(
        find::<Mutex<SwipeMotion>>(batch.rest.id)
            .unwrap()
            .lock()
            .unwrap()
            .is_at_rest()
    );
    assert!(
        !find::<Mutex<SwipeMotion>>(motion)
            .unwrap()
            .lock()
            .unwrap()
            .is_at_rest()
    );
    let mut keys = vec![Key::default(); batch.keys];
    assert!(!loom_swipe_keys(
        stage.id,
        keys.as_mut_ptr(),
        batch.keys - 1
    ));
    assert!(loom_swipe_keys(stage.id, keys.as_mut_ptr(), batch.keys));
    let row = updates[..batch.updates]
        .iter()
        .find(|u| u.part == 0 && u.count > 0)
        .unwrap();
    assert_eq!(row.path, 3);
    let values = &keys[row.start..row.start + row.count];
    assert_eq!(values[0].time, 0.);
    assert_eq!(values[0].relative, distance);
    assert_eq!(values.last().unwrap().time, 1.);
    assert_eq!(values.last().unwrap().relative, 0.);
    assert!(values.windows(2).all(|pair| pair[0].time < pair[1].time));
    let back = draw(false, &mut updates);
    assert!(
        updates[..back.updates]
            .iter()
            .any(|u| u.part == 0 && u.remove == 1)
    );
    let wake = loom_swipe_wake(stage.id, motion, 5., batch.wake, true);
    assert!(wake.rest && !wake.draw);
    run::catch_up(motion, 5., wake.time + 0.01);
    let active = find::<Mutex<SwipeMotion>>(motion).unwrap();
    assert!(active.lock().unwrap().is_at_rest());
    active.lock().unwrap().begin(0.);
    let stopped = render(5.9);
    assert!(!stopped.drag && !stopped.deferred);
    assert_eq!(stopped.icons, 1);
    assert!(loom_swipe_icon_change(stage.id, 0).playing);
    let playing = [2];
    let same = loom_swipe_render(stage.id, motion, 5.9, delay, playing.as_ptr(), 1);
    assert_eq!(same.icons, 0);
    active.lock().unwrap().change(300., 0., f64::MAX, false);
    let drag = render(6.);
    assert!(!loom_swipe_current(stage.id, batch.generation));
    assert!(drag.drag && loom_swipe_waiting(stage.id));
    assert_eq!(drag.deadline, 6. + delay);
    let early = loom_swipe_wake(stage.id, motion, 6., 6.01, true);
    assert!(!early.rest && !early.draw && early.time == drag.deadline - 6.01);
    let idle = loom_swipe_wake(stage.id, motion, 6., drag.deadline, true);
    assert!(idle.draw && !idle.rest && idle.time == 6.);
    assert!(!loom_swipe_waiting(stage.id));
    assert!(render(7.).drag);
    let canceled = loom_swipe_wake(stage.id, motion, 7., 7.1, false);
    assert!(!canceled.draw && !canceled.rest && canceled.time == 0.);
    assert!(!loom_swipe_waiting(stage.id));
    for id in [motion, stage.id, batch.rest.id] {
        assert!(crate::free(id));
    }
}

#[test]
fn swipe_delivery_and_updates_share_the_row_transition() {
    let motion = keep(|_| 0, || Some(Mutex::new(SwipeMotion::default()))).id;
    let deliver = |busy, fill, close| {
        loom_swipe_deliver(motion, false, false, busy, true, fill, close)
    };
    assert_eq!(deliver(true, true, true).action, 0);
    let fill = deliver(false, true, true);
    assert_eq!(fill.action, 1);
    assert!(fill.stop_tracking && !fill.waiting);
    let update = deliver(false, false, true);
    assert_eq!(update.action, 2);
    assert!(!update.stop_tracking && update.waiting);
    let close = deliver(false, false, false);
    assert_eq!(close.action, 3);
    assert!(!close.stop_tracking && !close.waiting);
    find::<Mutex<SwipeMotion>>(motion)
        .unwrap()
        .lock()
        .unwrap()
        .settle(300., 0., true, true);
    assert_eq!(deliver(false, true, false).action, 0);
    assert!(crate::free(motion));
    for active in [false, true] {
        for waiting in [false, true] {
            let changed = loom_swipe_refresh(true, false, active, waiting);
            assert!(changed.replace && !changed.ended);
            let same = loom_swipe_refresh(true, true, active, waiting);
            assert!(!same.replace && !same.ended);
            assert_eq!(changed.close, active && waiting);
            assert_eq!(same.close, active && waiting);
            let ended = loom_swipe_refresh(false, false, active, waiting);
            assert!(ended.ended && !ended.replace && !ended.close);
        }
    }
}
