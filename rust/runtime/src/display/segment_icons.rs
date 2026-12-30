use super::segments::SegmentTitles;
use crate::controls::{Point, segments::Style};
use crate::model::Frame;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ICON: AtomicU64 = AtomicU64::new(1);

const ENTRANCE: f64 = 0.2;
const EXIT: f64 = 0.25;
const SMALLEST: f64 = 0.01;

#[derive(Clone, Debug, PartialEq)]
pub struct SegmentIcon {
    pub serial: u64,
    pub name: String,
    pub tab: usize,
    pub opacity: f64,
    place: Place,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    Slot(usize),
    Left(f64),
}

impl SegmentIcon {
    pub(super) fn resting(tab: usize, slot: usize, name: &str) -> Self {
        Self {
            serial: 0,
            name: name.to_owned(),
            tab,
            opacity: 1.,
            place: Place::Slot(slot),
        }
    }

    pub(super) fn frame(&self, style: Style, text_width: f64, label: Point, scale: f64) -> Frame {
        let frame = match self.place {
            Place::Slot(slot) => style.icon_frame(slot, text_width, label, scale),
            Place::Left(x) => {
                let label = Point {
                    y: label.y.max(18.),
                    ..label
                };
                Frame {
                    x,
                    ..style.icon_frame(0, text_width, label, scale)
                }
            }
        };
        if self.opacity >= 1. {
            return frame;
        }
        let size = SMALLEST + (1. - SMALLEST) * self.opacity;
        let (dx, dy) = (
            frame.width * (1. - size) / 2.,
            frame.height * (1. - size) / 2.,
        );
        Frame {
            x: frame.x + dx,
            y: frame.y + dy,
            width: frame.width - dx * 2.,
            height: frame.height - dy * 2.,
        }
    }
}

#[derive(Default)]
struct Icon {
    serial: u64,
    name: String,
    x: Option<f64>,
    waits: bool,
    since: Option<f64>,
    shown: bool,
    progress: f64,
}

#[derive(Default)]
pub(super) struct Icons {
    icons: Vec<Icon>,
    leaving: Vec<Icon>,
}

impl Icons {
    pub fn update(&mut self, wanted: &[String], animated: bool, now: f64) {
        if self.icons.iter().map(|icon| &icon.name).eq(wanted) {
            return;
        }
        let mut old: Vec<_> = self.icons.drain(..).map(Some).collect();
        self.icons.extend(wanted.iter().map(|name| {
            old.iter_mut()
                .find(|icon| icon.as_ref().is_some_and(|icon| icon.name == *name))
                .and_then(Option::take)
                .unwrap_or_else(|| Icon {
                    serial: NEXT_ICON.fetch_add(1, Ordering::Relaxed),
                    name: name.clone(),
                    waits: animated,
                    ..Default::default()
                })
        }));
        if animated {
            let gone = old.into_iter().flatten().filter(|icon| icon.shown);
            self.leaving.extend(gone.map(|icon| Icon {
                since: Some(now),
                ..icon
            }));
        }
    }

    pub fn advance(&mut self, now: Option<f64>, x: impl Fn(usize) -> Option<f64>) -> bool {
        self.leaving.retain_mut(|icon| {
            let (Some(now), Some(since)) = (now, icon.since) else {
                return false;
            };
            icon.progress = 1. - (now - since) / EXIT;
            now - since < EXIT
        });
        let mut moves = !self.leaving.is_empty();
        for (slot, icon) in self.icons.iter_mut().enumerate() {
            icon.x = x(slot);
            if !icon.shown {
                icon.shown = true;
                icon.since = now.filter(|_| icon.waits);
            }
            icon.progress = 1.;
            if let (Some(now), Some(since)) = (now, icon.since) {
                icon.progress = (now - since) / ENTRANCE;
            }
            if icon.progress >= 1. {
                icon.since = None;
            } else {
                moves = true;
            }
        }
        moves
    }

    pub fn placed(&self, tab: usize) -> impl Iterator<Item = SegmentIcon> + '_ {
        let icon = move |icon: &Icon, place| SegmentIcon {
            serial: icon.serial,
            name: icon.name.clone(),
            tab,
            opacity: icon.progress.clamp(0., 1.),
            place,
        };
        let leaving = self
            .leaving
            .iter()
            .filter_map(move |left| Some(icon(left, Place::Left(left.x?))));
        let staying = self.icons.iter().enumerate();
        leaving.chain(staying.map(move |(slot, shown)| icon(shown, Place::Slot(slot))))
    }
}

impl SegmentTitles {
    pub(super) fn icon_x(&self, style: Style, tab: usize, slot: usize, width: f64) -> f64 {
        let count = self.icons.get(tab).map_or(0, Vec::len);
        let text = width - super::segments::icons_width(count);
        style
            .icon_frame(slot, text, Point { x: width, y: 18. }, 1.)
            .x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_leaving_icon_keeps_its_height_over_a_title_without_icons() {
        let style = SegmentTitles::default().style(Frame::default(), false);
        let label = Point { x: 40., y: 17. };
        let icon = SegmentIcon {
            place: Place::Left(42.),
            ..SegmentIcon::resting(0, 0, "star")
        };
        let frame = icon.frame(style, 40., label, 2.);
        assert_eq!((frame.x, frame.y, frame.height), (42., 0., 18.));
    }

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    }

    fn poses(icons: &mut Icons, time: f64) -> (Vec<(String, f64, f64, f64)>, bool) {
        let moves = icons.advance(Some(time), |slot| Some(19. * slot as f64));
        let style = SegmentTitles::default().style(Frame::default(), false);
        let poses = icons.placed(0).map(|icon| {
            let frame = icon.frame(style, -2., Point { x: 0., y: 18. }, 1.);
            (
                icon.name.clone(),
                frame.x + frame.width / 2.,
                frame.width,
                icon.opacity,
            )
        });
        (poses.collect(), moves)
    }

    #[test]
    fn a_repeated_icon_name_is_reused_once() {
        let mut icons = Icons::default();
        icons.update(&names(&["a", "b", "a", "c"]), false, 0.);
        poses(&mut icons, 0.);
        let old: Vec<_> = icons.icons.iter().map(|icon| icon.serial).collect();
        icons.update(&names(&["a", "a", "a", "d"]), true, 1.);
        let kept: Vec<_> = icons
            .icons
            .iter()
            .map(|icon| old.iter().position(|&serial| serial == icon.serial))
            .collect();
        assert_eq!(kept, [Some(0), Some(2), None, None]);
        let left: Vec<_> = icons
            .leaving
            .iter()
            .map(|icon| old.iter().position(|&serial| serial == icon.serial))
            .collect();
        assert_eq!(left, [Some(1), Some(3)]);
    }

    #[test]
    fn the_first_icons_appear_at_once() {
        let mut icons = Icons::default();
        icons.update(&names(&["star", "new"]), false, 0.);
        let star = ("star".to_owned(), 9., 18., 1.);
        assert_eq!(
            poses(&mut icons, 0.),
            (vec![star, ("new".to_owned(), 28., 18., 1.)], false)
        );
    }

    #[test]
    fn a_new_icon_grows_in_its_place_beside_the_one_that_stays() {
        let mut icons = Icons::default();
        icons.update(&names(&["star"]), false, 0.);
        poses(&mut icons, 0.);
        icons.update(&names(&["new", "star"]), true, 6.);
        poses(&mut icons, 6.);
        let (middle, moves) = poses(&mut icons, 6.1);
        let (name, x, width, opacity) = &middle[0];
        assert_eq!(name, "new");
        assert!(
            (opacity - 0.5).abs() <= 0.0001
                && (x - 9.).abs() <= 0.0001
                && (width - 9.09).abs() <= 0.0001,
            "{middle:?}"
        );
        assert_eq!(middle[1], ("star".to_owned(), 28., 18., 1.));
        assert!(moves);
        assert!(!poses(&mut icons, 6.2 + 1e-9).1);
    }

    #[test]
    fn an_icon_leaves_from_its_place() {
        let mut icons = Icons::default();
        icons.update(&names(&["star", "new"]), false, 0.);
        poses(&mut icons, 0.);
        icons.update(&[], true, 1.);
        let half: Vec<_> = poses(&mut icons, 1.125)
            .0
            .into_iter()
            .map(|(_, x, _, opacity)| (x, opacity))
            .collect();
        assert_eq!(half, [(9., 0.5), (28., 0.5)]);
        assert!(poses(&mut icons, 1.3).0.is_empty());
        icons.update(&names(&["star"]), false, 2.);
        poses(&mut icons, 2.);
        icons.update(&[], false, 3.);
        assert!(poses(&mut icons, 3.).0.is_empty());
    }
}
