use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    access::AccessHost,
    controls::{
        Point,
        actions::Tap,
        batch::{Change, Input as Touch, TimedInput},
        wheel::Phase,
    },
    host::Effect,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem, TextPress, TextSpot},
    },
    model::{Frame, SlotId, Trust, Value},
    page::{Page, Surface},
    session::{Event, Input, Session},
};

const LINE: f64 = 40.;

pub struct Host;

impl AccessHost for Host {}
impl TextHost for Host {
    fn text(&mut self, item: TextItem<'_>, _: f64) -> TextAnswer {
        let width = item.text.chars().count() as f64 * 8.;
        TextAnswer {
            size: Size { width, height: 16. },
            reusable: true,
        }
    }

    fn segment_width(&mut self, text: &str, size: f32) -> Option<f64> {
        Some(text.chars().count() as f64 * f64::from(size) / 2.)
    }

    fn line_size(&mut self, text: &str, _: f32, _: f32, _: Option<f64>) -> Option<Size> {
        Some(Size { width: text.chars().count() as f64 * 8., height: 16. })
    }

    fn text_press(&mut self, spot: TextSpot, _: &Session<'_>) -> Option<TextPress> {
        (matches!(spot.spans, Value::List(_)) && spot.uncovered == 0.).then_some(TextPress::Hidden)
    }

    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

pub struct Wheel {
    pub point: Point,
    pub delta: Point,
    pub precise: bool,
    pub phase: Phase,
    pub momentum: Phase,
}

pub struct Screen {
    pub page: Page<'static>,
    pub surface: Surface,
    pub now: f64,
    pub events: Vec<String>,
    pub calls: Vec<(String, Vec<i64>)>,
    pub hears_wheel: bool,
    pub rolls: bool,
    pub moves: bool,
    pub glide_from: Option<Option<Point>>,
    pub touched: Option<Point>,
}

pub fn at(x: f64, y: f64) -> Point {
    Point { x, y }
}

pub fn square(side: f64) -> Surface {
    Surface {
        viewport: Size {
            width: side,
            height: side,
        },
        ..Surface::default()
    }
}

pub fn compiled(source: &str) -> Vec<u8> {
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(source, &options)
        .unwrap()
        .document
        .encoded()
        .unwrap()
}

impl Screen {
    pub fn open(source: &str, surface: Surface) -> Self {
        let mut screen = Self {
            page: Page::open_owned(&compiled(source), Trust::App, &[], &[], surface, &mut Host)
                .unwrap(),
            surface,
            now: 0.,
            events: Vec::new(),
            calls: Vec::new(),
            hears_wheel: source.contains(".onScroll"),
            rolls: false,
            moves: false,
            glide_from: None,
            touched: None,
        };
        screen.frame();
        screen
    }

    pub fn hear(&mut self) {
        let session = self.page.snapshot().unwrap().session;
        let values = session.values();
        for effect in session.effects() {
            if let Effect::Emit { name, args, .. } = effect {
                let words = args.iter().map(|&value| values.text(value).unwrap());
                let name = values.string(*name).unwrap().to_owned();
                self.events.push(
                    std::iter::once(name)
                        .chain(words)
                        .collect::<Vec<_>>()
                        .join(" "),
                );
            }
        }
    }

    pub fn take(&mut self) -> Vec<String> {
        std::mem::take(&mut self.events)
    }

    pub fn settle(&mut self) {
        self.surface.now = self.now;
        let calls = std::mem::take(&mut self.calls);
        let arguments: Vec<Vec<_>> = calls
            .iter()
            .map(|(_, arguments)| arguments.iter().map(|&value| Input::Int(value)).collect())
            .collect();
        let events: Vec<_> = calls
            .iter()
            .zip(&arguments)
            .map(|((name, _), arguments)| Event::Handler(name, arguments))
            .collect();
        self.page
            .step(&events, &[], self.surface, &mut Host)
            .unwrap();
        self.hear();
    }

    pub fn input(&mut self, events: &[Touch<'_>]) -> bool {
        self.input_with(events, 0)
    }

    pub fn input_with(&mut self, events: &[Touch<'_>], modifiers: u32) -> bool {
        if !self.calls.is_empty() {
            self.settle();
        }
        self.surface.now = self.now;
        let inputs: Vec<_> = events
            .iter()
            .map(|&event| TimedInput {
                time: self.now,
                event,
            })
            .collect();
        let tap = |_, local: Option<Point>, _| Tap { local: local.unwrap_or_default(), modifiers, ..Tap::default() };
        let (_, changes) = self
            .page
            .step_inputs(&[], &inputs, self.surface, &mut Host, tap)
            .unwrap();
        let taken = changes.contains(&Change::Consumed);
        self.hear();
        taken
    }

    pub fn frame(&mut self) {
        self.settle();
        if self.moves {
            self.moves = self.input(&[
                Touch::HostBounces(true),
                Touch::HostRests(true),
                Touch::WheelFrame,
            ]);
        }
    }

    pub fn frame_at(&mut self, now: f64) {
        self.now = now;
        self.frame();
    }

    pub fn send(&mut self, name: &str, arguments: &[i64]) {
        self.calls.push((name.to_owned(), arguments.to_vec()));
    }

    pub fn slot(&self, name: &str) -> SlotId {
        let session = self.page.session();
        let mut slots = session.document().slots.iter();
        SlotId(
            slots
                .position(|slot| session.values().string(slot.name).unwrap() == name)
                .unwrap() as u32,
        )
    }

    pub fn set(&mut self, name: &str, value: Input<'_>) {
        let event = Event::Set(self.slot(name), value);
        self.page
            .step(&[event], &[], self.surface, &mut Host)
            .unwrap();
        self.hear();
    }

    pub fn value(&self, name: &str) -> Value {
        self.page.session().state()[self.slot(name).0 as usize]
    }

    pub fn turn(&mut self, wheel: Wheel) -> bool {
        let line = if wheel.precise { 1. } else { LINE };
        self.moves = true;
        self.input(&[
            Touch::WheelRules {
                rolls: self.rolls,
                embedded: false,
            },
            Touch::HostRests(true),
            Touch::HostBounces(true),
            Touch::Wheel {
                point: wheel.point,
                dx: wheel.delta.x / line,
                dy: wheel.delta.y / line,
                phase: wheel.phase,
                momentum: wheel.momentum,
                precise: wheel.precise,
                modifiers: 0,
                inverted: false,
            },
        ])
    }

    pub fn end_glide(&mut self) {
        if let Some(Some(point)) = self.glide_from.take()
            && self.hears_wheel
        {
            let (phase, momentum) = (Phase::None, Phase::Ended);
            self.turn(Wheel {
                point,
                delta: Point::default(),
                precise: true,
                phase,
                momentum,
            });
        }
    }

    pub fn scroll(&mut self, point: Point, dx: f64, dy: f64, precise: bool) {
        self.scrolls(point, dx, dy, precise);
    }

    pub fn scrolls(&mut self, point: Point, dx: f64, dy: f64, precise: bool) -> bool {
        self.end_glide();
        let taken = self.turn(Wheel {
            point,
            delta: at(dx, dy),
            precise,
            phase: Phase::None,
            momentum: Phase::None,
        });
        self.glide_from = Some(None);
        self.touched = precise.then_some(point);
        taken
    }

    pub fn lift(&mut self) -> bool {
        let taken = self.touched.take().is_some_and(|point| {
            let (phase, momentum) = (Phase::Ended, Phase::None);
            self.turn(Wheel {
                point,
                delta: Point::default(),
                precise: true,
                phase,
                momentum,
            }) || self.is_pulled()
        });
        let still = self.surface.reduces_motion && self.glide_from.take().is_some();
        taken || still
    }

    pub fn glide(&mut self, point: Point, dx: f64, dy: f64) -> bool {
        if dx == 0. && dy == 0. {
            self.end_glide();
            return false;
        }
        let (phase, momentum) = (Phase::None, Phase::Changed);
        let taken = self.glide_from.is_some()
            && self.turn(Wheel {
                point,
                delta: at(dx, dy),
                precise: true,
                phase,
                momentum,
            });
        self.glide_from = taken.then_some(Some(point));
        taken
    }

    pub fn roll(&mut self) -> bool {
        self.moves = self.input(&[Touch::WheelFrame]);
        self.moves
    }

    pub fn stop_wheel(&mut self) {
        self.input(&[Touch::WheelRules {
            rolls: false,
            embedded: false,
        }]);
    }

    pub fn element(&self, id: &str) -> u32 {
        let instance = self.page.named_instance(id).unwrap();
        self.page
            .snapshot()
            .unwrap()
            .layout
            .element(instance as usize)
            .unwrap()
    }

    pub fn offset(&self, id: &str) -> Point {
        let shown = self
            .page
            .snapshot()
            .unwrap()
            .layout
            .layout
            .offset(self.element(id));
        at(shown.x, shown.y)
    }

    pub fn end(&self, id: &str) -> f64 {
        self.page
            .snapshot()
            .unwrap()
            .layout
            .layout
            .tree
            .max_offset(self.element(id))
    }

    pub fn place(&mut self, id: &str) -> Frame {
        let instance = self.page.named_instance(id).unwrap();
        self.page.inspected_frame(instance).unwrap()
    }

    pub fn is_pulled(&self) -> bool {
        let tree = &self.page.snapshot().unwrap().layout.layout.tree;
        let beyond =
            |offset: f64, content: f64, size: f64| offset < 0. || offset > (content - size).max(0.);
        (0..tree.nodes.len() as u32).any(|e| {
            let (offset, content, frame) = (tree.offset(e), tree.content(e), tree.n(e).frame);
            tree.is_live(e)
                && (beyond(offset.x, content.width, frame.width)
                    || beyond(offset.y, content.height, frame.height))
        })
    }
}

pub fn near(value: f64, expected: f64, accuracy: f64) -> bool {
    (value - expected).abs() <= accuracy
}
