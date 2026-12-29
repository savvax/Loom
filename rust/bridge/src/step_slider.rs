use crate::{scroll::ControlRect, vectors::LoomVectorPoint};
use loom_runtime::{
    controls::{
        step_slider::{Geometry, Settle, StepSlider},
    },
    layout::box_model::{Insets, Size},
};

#[derive(Clone, Copy, Default, PartialEq)]
#[repr(C)]
pub struct Track {
    width: f64,
    height: f64,
    count: isize,
    min_x: f64,
    line_width: f64,
    per: f64,
    leading: f64,
    trailing: f64,
    top: f64,
    shift: f64,
    start: f64,
    end: f64,
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct Edges {
    leading: f64,
    trailing: f64,
    top: f64,
    bottom: f64,
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct Title {
    title: ControlRect,
    image: ControlRect,
}

const NOWHERE: ControlRect = ControlRect { x: f64::INFINITY, y: f64::INFINITY, width: 0., height: 0. };

pub fn step(index: isize) -> usize {
    index.max(0) as usize
}

fn size(p: LoomVectorPoint) -> Size {
    Size { width: p.x, height: p.y }
}

impl Track {
    pub fn new(extent: LoomVectorPoint, count: isize, edges: Edges, titled: bool, markers: &[f64], scale: f64) -> Self {
        let insets = Insets { top: edges.top, leading: edges.leading, bottom: edges.bottom, trailing: edges.trailing };
        let g = Geometry::new(size(extent), step(count), insets, titled, markers, scale);
        Self {
            width: g.size.width,
            height: g.size.height,
            count: g.count as isize,
            min_x: g.min_x,
            line_width: g.line_width,
            per: g.per,
            leading: g.insets.leading,
            trailing: g.insets.trailing,
            top: g.insets.top,
            shift: g.shift,
            start: g.start,
            end: g.end,
        }
    }

    pub fn geometry(self) -> Geometry {
        Geometry {
            size: Size { width: self.width, height: self.height },
            count: step(self.count),
            min_x: self.min_x,
            line_width: self.line_width,
            per: self.per,
            insets: Insets { top: self.top, leading: self.leading, bottom: 0., trailing: self.trailing },
            shift: self.shift,
            start: self.start,
            end: self.end,
        }
    }

    pub fn marker(self, index: isize, extent: LoomVectorPoint) -> ControlRect {
        self.geometry().marker(step(index), size(extent)).into()
    }

    pub fn caption(self, extent: LoomVectorPoint) -> ControlRect {
        self.geometry().caption(size(extent)).into()
    }

    pub fn title(self, index: isize, title: LoomVectorPoint, image: Option<LoomVectorPoint>, room: Option<LoomVectorPoint>) -> Title {
        let (title, image) = self.geometry().title(step(index), size(title), image.map(size), room.map(|p| (p.x, p.y)));
        Title { title: title.into(), image: image.map_or_else(ControlRect::default, Into::into) }
    }

    pub fn step_rect(self, index: isize) -> ControlRect {
        self.geometry().step_rects().nth(step(index)).map_or(NOWHERE, Into::into)
    }
}

pub fn title_room(previous: ControlRect, title: ControlRect, image: Option<ControlRect>) -> LoomVectorPoint {
    let (x, y) = Geometry::title_room(previous.into(), (title.into(), image.map(Into::into)));
    LoomVectorPoint { x, y }
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct State {
    current: isize,
    host_current: isize,
    count: isize,
    committed: isize,
    reported: isize,
    from: f64,
    to: f64,
    begin: f64,
    position: f64,
    until: f64,
    settles: bool,
    pressed: bool,
    lifted: bool,
    commits: bool,
    reports: bool,
    shown: bool,
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct Change {
    state: State,
    accepted: bool,
    index: isize,
}

impl From<&StepSlider> for State {
    fn from(s: &StepSlider) -> Self {
        let settle = s.settle.unwrap_or(Settle { from: 0., to: 0., begin: 0. });
        let (position, lifted) = s.press.unwrap_or_default();
        let (committed, until) = s.committed.unwrap_or_default();
        Self {
            current: s.current as isize,
            host_current: s.host_current as isize,
            count: s.count as isize,
            committed: committed as isize,
            reported: s.reported.unwrap_or_default() as isize,
            from: settle.from,
            to: settle.to,
            begin: settle.begin,
            position,
            until,
            settles: s.settle.is_some(),
            pressed: s.press.is_some(),
            lifted,
            commits: s.committed.is_some(),
            reports: s.reported.is_some(),
            shown: s.shown,
        }
    }
}

impl State {
    pub fn slider(self) -> StepSlider {
        StepSlider {
            current: step(self.current),
            settle: self.settles.then_some(Settle { from: self.from, to: self.to, begin: self.begin }),
            press: self.pressed.then_some((self.position, self.lifted)),
            committed: self.commits.then_some((step(self.committed), self.until)),
            reported: self.reports.then_some(self.reported as usize),
            host_current: step(self.host_current),
            count: step(self.count),
            shown: self.shown,
        }
    }

    pub fn rejected(self) -> Change {
        Change { state: self, ..Change::default() }
    }

    fn change(self, work: impl FnOnce(&mut StepSlider, &mut Change) -> bool) -> Change {
        let mut slider = self.slider();
        let mut change = Change::default();
        change.accepted = work(&mut slider, &mut change);
        change.state = State::from(&slider);
        change
    }

    pub fn show(self, value: f64, count: isize, changed: bool, time: f64) -> Change {
        self.change(|s, _| s.show(value, step(count), changed, time))
    }

    pub fn nudge(self, delta: isize) -> Change {
        self.change(|s, change| {
            let next = s.step(delta);
            change.index = next.unwrap_or_default() as isize;
            next.is_some()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use loom_runtime::controls::Point;

    fn shown(value: f64, count: isize) -> State {
        let change = State::default().show(value, count, false, 0.);
        assert!(change.accepted);
        change.state
    }

    #[test]
    fn a_new_state_is_an_untouched_slider() {
        let s = State::default().slider();
        assert_eq!((s.current, s.count, s.shown), (0, 0, false));
        assert!(s.settle.is_none() && s.press.is_none() && s.committed.is_none() && s.reported.is_none());
        assert!(!State::default().rejected().accepted);
    }

    #[test]
    fn a_state_keeps_every_part_of_the_slider_through_the_border() {
        let g = track(4, &[]).geometry();
        let mut slider = shown(0., 4).slider();
        let point = Point { x: g.center(2), y: g.thumb(2.).y + 10. };
        assert_eq!(slider.press(point, &g, true, false, 10.), Some(0.));
        let s = State::from(&slider);
        assert!(s.pressed && s.lifted && s.settles && !s.commits && !s.reports && s.shown);
        assert_eq!((s.current, s.host_current, s.count, s.position), (2, 0, 4, 2.));
        assert_eq!((s.from, s.to, s.begin), (0., 2., 10.));
        let again = State::from(&s.slider());
        assert_eq!((again.current, again.position, again.from, again.to, again.begin), (2, 2., 0., 2., 10.));
        let mut slider = again.slider();
        let released = slider.release(false, 11.).unwrap();
        assert_eq!((released.from, released.index, released.changes), (2., 2, true));
        slider.report(2);
        let s = State::from(&slider);
        assert!(s.commits && s.reports && !s.pressed && !s.lifted);
        assert_eq!((s.committed, s.reported, s.until), (2, 2, 11. + 0.42 + 1.));
        assert_eq!(s.slider().held_until(), Some(12.42));
    }

    #[test]
    fn a_nudge_stops_at_both_ends() {
        let s = shown(2., 4);
        let up = s.nudge(1);
        assert!(up.accepted);
        assert_eq!((up.index, up.state.current), (3, 3));
        assert!(!up.state.nudge(1).accepted);
        let down = s.nudge(-9);
        assert_eq!((down.accepted, down.index), (true, 0));
        assert!(!State::default().nudge(1).accepted);
    }

    fn track(count: isize, markers: &[f64]) -> Track {
        let edges = Edges { leading: 16., trailing: 16., top: 8., bottom: 8. };
        Track::new(LoomVectorPoint { x: 400., y: 60. }, count, edges, false, markers, 2.)
    }

    #[test]
    fn a_track_keeps_every_number_of_its_geometry() {
        let t = track(4, &[10., 20.]);
        let g = t.geometry();
        let again = Geometry::new(
            Size { width: 400., height: 60. },
            4,
            Insets { top: 8., leading: 16., bottom: 8., trailing: 16. },
            false,
            &[10., 20.],
            2.,
        );
        assert_eq!((g.min_x, g.line_width, g.per, g.shift, g.start, g.end), (again.min_x, again.line_width, again.per, again.shift, again.start, again.end));
        assert_eq!(g.count, 4);
        for index in 0..4 {
            assert_eq!(g.square(index), again.square(index));
            assert_eq!(g.thumb(index as f64 + 0.25), again.thumb(index as f64 + 0.25));
        }
        assert_eq!(g.marker(1, Size { width: 20., height: 14. }), again.marker(1, Size { width: 20., height: 14. }));
        assert_eq!(g.caption(Size { width: 30., height: 14. }), again.caption(Size { width: 30., height: 14. }));
        assert_eq!(g.press_area(), again.press_area());
        assert!(t == track(4, &[10., 20.]));
        assert!(t != track(5, &[10., 20.]));
    }

    #[test]
    fn a_titled_track_keeps_its_shift_without_the_bottom_inset() {
        let edges = Edges { leading: 0., trailing: 0., top: 4., bottom: 10. };
        let t = Track::new(LoomVectorPoint { x: 300., y: 80. }, 3, edges, true, &[], 1.);
        assert_eq!(t.shift, 14.);
        assert_eq!(t.geometry().line().y, ((80f64 - 2.) / 2.).round() + 14.);
    }

    #[test]
    fn a_count_below_zero_is_an_empty_track() {
        let t = track(-3, &[]);
        assert_eq!(t.count, 0);
        assert!(t.geometry().press_area().is_none());
        let area = t.step_rect(0);
        assert!(area.x.is_infinite() && area.y.is_infinite() && area.width == 0. && area.height == 0.);
        assert_eq!(t.geometry().marks(), 0..0);
    }

    #[test]
    fn a_step_below_zero_reads_as_the_first_step() {
        let t = track(4, &[]);
        assert_eq!(step(-2), 0);
        assert_eq!(t.marker(-1, LoomVectorPoint { x: 10., y: 10. }).x, 16.);
        let rect = t.step_rect(3);
        assert_eq!((rect.width, rect.height), (20., 20.));
        assert!(t.step_rect(4).x.is_infinite());
    }

    #[test]
    fn a_title_without_room_gets_no_width_and_an_image_only_when_asked() {
        let t = track(4, &[]);
        let title = LoomVectorPoint { x: 60., y: 14. };
        let plain = t.title(1, title, None, None);
        assert_eq!(plain.title.width, 60.);
        assert_eq!((plain.image.width, plain.image.height), (0., 0.));
        let image = LoomVectorPoint { x: 16., y: 16. };
        let both = t.title(1, title, Some(image), None);
        assert_eq!(both.title.x, both.image.x + 18.);
        let none = t.title(1, title, Some(image), Some(LoomVectorPoint { x: 100., y: 120. }));
        assert_eq!((none.title.width, none.image.width, none.title.x), (0., 0., 120.));
    }

    #[test]
    fn the_room_ends_before_the_image_of_the_end_title_when_it_has_one() {
        let previous = ControlRect { x: 10., y: 0., width: 30., height: 14. };
        let title = ControlRect { x: 200., y: 0., width: 40., height: 14. };
        let image = ControlRect { x: 180., y: 0., width: 16., height: 16. };
        let plain = title_room(previous, title, None);
        assert_eq!((plain.x, plain.y), (44., 194.));
        assert_eq!(title_room(previous, title, Some(image)).y, 174.);
    }
}
