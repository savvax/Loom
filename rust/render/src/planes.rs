use loom_runtime::display::{Scene, Step};
use loom_runtime::hashing::{Map, Set};
use loom_runtime::identity::InstanceId;
use loom_runtime::layout::page::PageLayout;
use loom_runtime::layout::style::flag;
use loom_runtime::layout::tree::{Kind, NIL, Tree};
use loom_runtime::model::{Frame, Value};
use loom_runtime::session::{EvaluatedProperty, Session};
use loom_runtime::values::Values;
use std::ops::Range;

pub const CONTENT: usize = 0;
pub const BELOW: usize = 1;
pub const ABOVE: usize = 2;
pub const COUNT: usize = 3;

pub type Hidden = u32;

const BELOW_NATIVES: u16 = 237;
const ABOVE_NATIVES: u16 = 201;
const PAGER: u16 = 192;
const OFFSETS: [u16; 2] = [44, 45];
const OPACITY: u16 = 22;
const SCALES: [u16; 4] = [46, 81, 146, 147];
const ROTATION: u16 = 47;
const TRANSFORMS: [u16; 3] = [78, 84, 183];

pub fn splits(key: u16) -> bool {
    matches!(key, BELOW_NATIVES | ABOVE_NATIVES)
}

#[derive(Clone, Copy, Default)]
pub enum Raised {
    InScrolls,
    OutsideScrolls,
    #[default]
    OutsideLists,
}

#[derive(Clone, Copy, Default, PartialEq, PartialOrd)]
enum Scrolls {
    #[default]
    No,
    Across,
    Down,
}

impl Scrolls {
    fn of(kind: u8, is_pager: bool, raised: Raised) -> Self {
        match (raised, Kind::from_code(kind)) {
            (Raised::OutsideLists, Some(Kind::HList)) => Self::Across,
            (Raised::OutsideLists, Some(Kind::HScroll)) if !is_pager => Self::Across,
            (Raised::OutsideLists, Some(Kind::List)) => Self::Down,
            (Raised::OutsideLists | Raised::OutsideScrolls, Some(Kind::Scroll | Kind::HScroll)) => Self::Down,
            _ => Self::No,
        }
    }
}

fn shown(values: Values<'_>, props: &[EvaluatedProperty], key: u16) -> Option<Value> {
    let last = props.iter().rev().find(|p| p.action.is_none() && p.key == key)?;
    (values.truth(last.value) == Ok(true)).then_some(last.value)
}

fn leaves_scrolls(values: Values<'_>, value: Value) -> bool {
    let Value::Record(id) = value else { return false };
    values.record(id).is_ok_and(|(keys, fields)| {
        let named = |key: &_| values.string(*key) == Ok("inScroll");
        keys.iter().position(named).is_some_and(|at| values.truth(fields[at]) == Ok(true))
    })
}

#[derive(Default)]
pub struct Planes {
    routes: Vec<u64>,
    known: Map<u32, (usize, Scrolls)>,
    raised: Raised,
    pub lifted: Set<u32>,
}

impl Planes {
    pub fn new(routes: Vec<u64>, raised: Raised) -> Self {
        Self { routes, raised, ..Self::default() }
    }

    pub fn of(&mut self, session: &Session<'_>, instance: u32, path: &mut Vec<u32>) -> usize {
        let mut next = Some(instance);
        let (mut plane, mut scrolls) = (CONTENT, Scrolls::No);
        while let Some(index) = next.filter(|_| path.len() <= session.instances().len()) {
            if let Some(&known) = self.known.get(&index) {
                (plane, scrolls) = known;
                break;
            }
            let Some(item) = session.instances().get(index as usize) else { break };
            path.push(index);
            next = item.parent;
        }
        while let Some(index) = path.pop() {
            let item = &session.instances()[index as usize];
            let route = self.routes.iter().position(|&identity| identity == item.identity.0);
            if plane < COUNT
                && let Some(route) = route
            {
                plane = COUNT + 2 * route;
            }
            let hosted = plane >= COUNT && (plane - COUNT).is_multiple_of(2);
            let props = item.properties.slice(session.properties()).unwrap_or_default();
            let shown = |key| shown(session.values(), props, key);
            if plane == CONTENT || hosted {
                let above = self.lifted.contains(&index) || shown(ABOVE_NATIVES).is_some_and(|value| match scrolls {
                    Scrolls::No => true,
                    Scrolls::Across => leaves_scrolls(session.values(), value),
                    Scrolls::Down => false,
                });
                if hosted {
                    plane += usize::from(above);
                } else {
                    plane = if above { ABOVE } else { usize::from(shown(BELOW_NATIVES).is_some()) };
                }
                let own = Scrolls::of(item.kind, shown(PAGER).is_some(), self.raised);
                scrolls = if own > scrolls { own } else { scrolls };
            }
            self.known.insert(index, (plane, scrolls));
        }
        plane
    }
}

pub fn over_media(session: &Session<'_>, layout: &PageLayout, media: impl Fn(u32) -> bool) -> Set<u32> {
    let mut lifted = Set::default();
    let tree = &layout.layout.tree;
    let all = session.instances().iter().zip(0..).filter(|(item, _)| item.kind == Kind::Media as u8);
    let all: Vec<_> = all.filter_map(|(_, at)| Some((at, layout.element(at as usize).filter(|&e| e != NIL)?))).collect();
    let mut holders = Set::default();
    for &(_, element) in &all {
        let mut at = element;
        while at != NIL && holders.insert(at) {
            at = tree.n(at).parent;
        }
    }
    let places = holders.iter().flat_map(|&parent| tree.children(parent).iter().copied().zip(0..)).filter(|(e, _)| holders.contains(e)).collect();
    let row = Row { session, layout, tree, places };
    for (at, element) in all {
        if media(at) {
            lifted.extend(row.over(element).into_iter().filter_map(|e| layout.instance(e)));
        }
    }
    lifted
}

struct Row<'a> {
    session: &'a Session<'a>,
    layout: &'a PageLayout,
    tree: &'a Tree,
    places: Map<u32, usize>,
}

impl Row<'_> {
    fn over(&self, media: u32) -> Vec<u32> {
        let mut found = Vec::new();
        let mut blocker = self.above(media).filter(|&e| !self.keeps_lifted(e)).last();
        let (mut area, mut current) = (self.placed(media), media);
        for parent in self.above(media) {
            let kind = self.tree.n(parent).kind;
            let later = self.places.get(&current).map_or(&[][..], |at| &self.tree.children(parent)[at + 1..]);
            let start = later.iter().rposition(|e| !self.is_hidden(*e) && self.places.contains_key(e)).map_or(0, |at| at + 1);
            if start > 0 {
                found.clear();
            }
            if blocker.is_none() {
                later[start..].iter().for_each(|&e| self.collect(e, area, &mut found));
            }
            if !kind.transparent() {
                let outer = self.placed(parent);
                (area.x, area.y) = (area.x + outer.x, area.y + outer.y);
            }
            blocker = blocker.filter(|&e| e != parent);
            current = parent;
        }
        if !found.is_empty() && !self.scrolls_down(media) {
            found.clear();
        }
        found.retain(|&e| self.ancestors(e).all(|e| !self.shows(e, BELOW_NATIVES)));
        found
    }

    fn collect(&self, e: u32, area: Frame, found: &mut Vec<u32>) {
        let kind = self.tree.n(e).kind;
        if kind == Kind::Spacer {
            return;
        }
        if kind.transparent() && !self.tree.is_lazy(e) {
            self.tree.children(e).iter().for_each(|&child| self.collect(child, area, found));
            return;
        }
        let own = self.placed(e);
        let meets = |at: f64, size: f64, other: f64, others: f64| size > 0. && others > 0. && at < other + others && other < at + size;
        if meets(own.x, own.width, area.x, area.width) && meets(own.y, own.height, area.y, area.height) {
            found.push(e);
        }
    }

    fn above(&self, e: u32) -> impl Iterator<Item = u32> {
        let stops = |&e: &u32| !self.tree.is_lazy(e) && !matches!(self.tree.n(e).kind, Kind::Scroll | Kind::HScroll | Kind::List | Kind::HList);
        self.ancestors(e).take_while(stops)
    }

    fn ancestors(&self, e: u32) -> impl Iterator<Item = u32> {
        let parent = |e: u32| Some(self.tree.n(e).parent).filter(|&parent| parent != NIL);
        std::iter::successors(parent(e), move |&e| parent(e))
    }

    fn scrolls_down(&self, media: u32) -> bool {
        let mut around = self.ancestors(media).skip_while(|&e| !matches!(self.tree.n(e).kind, Kind::Scroll | Kind::HScroll | Kind::HList)).peekable();
        around.peek().is_some_and(|&e| self.tree.n(e).kind == Kind::Scroll)
            && around.all(|e| !self.shows(e, ABOVE_NATIVES))
    }

    fn shows(&self, e: u32, key: u16) -> bool {
        shown(self.session.values(), self.props(e), key).is_some()
    }

    fn placed(&self, e: u32) -> Frame {
        let frame = self.tree.n(e).frame;
        let [x, y] = OFFSETS.map(|key| self.number(e, key, 0.));
        Frame { x: frame.x + x, y: frame.y + y, ..frame }
    }

    fn keeps_lifted(&self, e: u32) -> bool {
        let is_null = |key| self.value(e, key).is_none_or(|value| value == Value::Null);
        self.number(e, OPACITY, 1.) >= 1. && SCALES.iter().all(|&key| self.number(e, key, 1.) == 1.)
            && self.number(e, ROTATION, 0.) == 0. && TRANSFORMS.into_iter().all(is_null)
    }

    fn is_hidden(&self, e: u32) -> bool {
        self.tree.style(e).has(flag::HIDDEN)
    }

    fn number(&self, e: u32, key: u16, default: f64) -> f64 {
        self.value(e, key).and_then(|value| self.session.values().double(value)).filter(|n| n.is_finite()).unwrap_or(default)
    }

    fn value(&self, e: u32, key: u16) -> Option<Value> {
        self.props(e).iter().rev().find(|p| p.action.is_none() && p.key == key).map(|p| p.value)
    }

    fn props(&self, e: u32) -> &[EvaluatedProperty] {
        let item = self.layout.instance(e).and_then(|at| self.session.instances().get(at as usize));
        item.and_then(|item| item.properties.slice(self.session.properties())).unwrap_or_default()
    }
}

#[derive(Default)]
pub struct Runs(Vec<(Range<usize>, usize)>);

impl Runs {
    pub fn read(&mut self, session: &Session<'_>, scene: Option<&Scene>, scrolled: &[(InstanceId, usize)]) {
        self.read_presented(session, scene, scrolled, &[]);
    }

    pub fn read_presented(&mut self, session: &Session<'_>, scene: Option<&Scene>, scrolled: &[(InstanceId, usize)], presented: &[(u64, bool, usize)]) {
        self.0.clear();
        let Some(scene) = scene else { return };
        if scrolled.is_empty() && presented.is_empty() && !session.document().tree.properties.iter().any(|property| splits(property.key)) {
            return;
        }
        let mut routes: Vec<_> = scrolled.iter().map(|part| part.0.0).collect();
        let scrolled_plane = |i: usize| (COUNT + scrolled[i].1).min(Hidden::BITS as usize - 1);
        let mut targets = Vec::new();
        if !presented.is_empty() {
            targets.extend((0..scrolled.len()).map(|i| [scrolled_plane(i); 2]));
        }
        for &(root, foreground, plane) in presented {
            if let Some(index) = routes.iter().position(|id| *id == root) {
                targets[index][usize::from(foreground)] = plane;
            } else {
                routes.push(root);
                targets.push([plane; 2]);
            }
        }
        let (mut planes, mut path) = (Planes::new(routes, Raised::default()), Vec::new());
        for (at, command) in scene.commands.iter().enumerate() {
            let plane = planes.of(session, command.instance, &mut path);
            let plane = if plane < COUNT {
                plane
            } else if presented.is_empty() {
                scrolled_plane((plane - COUNT) / 2)
            } else {
                targets[(plane - COUNT) / 2][(plane - COUNT) % 2]
            };
            match self.0.last_mut() {
                _ if plane == CONTENT => {}
                Some((run, last)) if run.end == at && *last == plane && !matches!(command.step, Step::Group { .. }) => run.end += 1,
                _ => self.0.push((at..at + 1, plane)),
            }
        }
    }

    pub fn has(&self, plane: usize) -> bool {
        self.0.iter().any(|run| run.1 == plane)
    }

    pub fn part(&self, hides: Hidden) -> Option<Part<'_>> {
        let part = Part { runs: &self.0, hides, origin: [0.; 2] };
        (part.hides(CONTENT) || self.0.iter().any(|run| part.hides(run.1))).then_some(part)
    }
}

#[derive(Clone, Copy)]
pub struct Part<'a> {
    runs: &'a [(Range<usize>, usize)],
    hides: Hidden,
    pub origin: [f64; 2],
}

impl Part<'_> {
    pub fn hides(&self, plane: usize) -> bool {
        self.hides >> plane & 1 != 0
    }

    pub fn cuts(&self, range: Range<usize>) -> bool {
        let next = self.runs.partition_point(|run| run.0.end <= range.start);
        self.runs.get(next).is_some_and(|run| run.0.start < range.end)
    }

    pub fn passes(&self, at: usize, step: Step) -> Option<usize> {
        let next = self.runs.partition_point(|run| run.0.end <= at);
        if let Some((run, plane)) = self.runs.get(next).filter(|run| run.0.start <= at) {
            if !self.hides(*plane) { return None; }
            if let Step::Group { end, .. } = step {
                let mut inside = self.runs[next + 1..].iter().take_while(|run| run.0.start < end as usize);
                if inside.any(|run| !self.hides(run.1)) { return None; }
            }
            return Some(run.end);
        }
        if !self.hides(CONTENT) {
            return None;
        }
        let end = if let Step::Group { end, .. } = step { (end as usize).max(at + 1) } else { at + 1 };
        let mut inside = self.runs[next..].iter().take_while(|run| run.0.start < end);
        inside.all(|run| self.hides(run.1)).then_some(end)
    }
}
