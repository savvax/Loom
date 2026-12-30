use super::{Fill, Item, Shape, Stage, replay::{self, LoomStretch}, text};
use gpui::{App, Bounds, ContentMask, CornerCurve, ImageId, Pixels, Point, Window, px};
use std::rc::Rc;

pub(super) const MIN_ITEMS: usize = 4;
const MAX_ITEMS: usize = 4 * 1024 * 1024 / (size_of::<Item>() * 2);

pub(super) struct Row {
    items: Box<[Item]>,
    outer: Bounds<Pixels>,
    ink: Bounds<Pixels>,
    inner: Option<Bounds<Pixels>>,
    pub(super) pictures: Box<[ImageId]>,
    pub(super) texts: usize,
    _blocks: text::batch::Retained,
}

impl PartialEq for Row {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

pub(super) fn same_layer(left: &[Item], right: &[Item]) -> bool {
    left.len() == right.len() && left.iter().zip(right).all(|(a, b)| {
        if a == b { return true; }
        let (Shape::Row(first, x), Shape::Row(second, y)) = (&a.shape, &b.shape) else { return false };
        a.clip == b.clip && a.curve == b.curve && x == y && first.outer == second.outer
            && first.ink == second.ink && first.items == second.items
    })
}

impl Stage {
    pub(super) fn retain_row(&mut self, stretch: &mut LoomStretch) {
        let start = stretch.start as usize;
        let items = &self.frame.items[start..];
        if stretch.cut || items.len() < MIN_ITEMS || self.parts.is_open() || !self.parts.after(start).is_empty()
            || self.frame.packed + items.len() > MAX_ITEMS
        {
            return;
        }
        let outer = *self.clips.last().unwrap();
        let mut inner = None::<Bounds<Pixels>>;
        let mut texts = 0;
        let mut ink = None::<Bounds<Pixels>>;
        for item in items {
            if item.clip != outer {
                inner = Some(inner.map_or(item.clip, |clip| clip.union(&item.clip)));
            }
            let bounds = match &item.shape {
                Shape::Quad(bounds, _, Fill::Solid(_), ..) => *bounds,
                Shape::Image(draw) => draw.bounds.union(&draw.image),
                Shape::Text(id, line, x, y, 1., false, ..) => {
                    texts += 1;
                    let Some(area) = text::block(*id).and_then(|block| block.area(*line as usize, *x, *y, 1.)) else { return };
                    area
                }
                _ => return,
            };
            ink = Some(ink.map_or(bounds, |all| all.union(&bounds)));
        }
        let mut blocks = text::batch::Retained::default();
        blocks.replace(items.iter().filter_map(|item| match item.shape {
            Shape::Text(id, ..) => Some(id),
            _ => None,
        }));
        let pictures = items.iter().filter_map(|item| match &item.shape {
            Shape::Image(draw) => Some(draw.data.id),
            _ => None,
        }).collect();
        self.frame.packed += items.len() - 1;
        let items = self.frame.items.split_off(start).into_boxed_slice();
        let row = Row { items, outer, ink: ink.unwrap(), inner, pictures, texts, _blocks: blocks };
        self.frame.items.push(Item { clip: outer, shape: Shape::Row(Rc::new(row), Point::default()), curve: CornerCurve::Circular });
        stretch.end = stretch.start + 1;
    }
}

impl Row {
    pub(super) fn extent(&self, by: Point<Pixels>, viewport: Bounds<Pixels>) -> Option<Bounds<Pixels>> {
        self.items.iter().find_map(|item| {
            let Shape::Quad(bounds, _, Fill::Solid(color), ..) = item.shape else { return None };
            let bounds = bounds + by;
            (item.clip == self.outer && color.a == 1. && bounds.left() == viewport.left()
                && bounds.right() == viewport.right() && !bounds.is_empty()).then_some(bounds)
        })
    }

    pub(super) fn len(&self) -> usize {
        self.items.len()
    }

    pub(super) fn fits(&self, packed: usize, by: Point<Pixels>, outer: &Bounds<Pixels>) -> bool {
        packed + self.len() <= MAX_ITEMS && self.outer == *outer && self.inner.is_none_or(|clip| replay::is_within(&(clip + by), outer))
    }

    pub(super) fn expanded(&self, by: Point<Pixels>, outer: &Bounds<Pixels>) -> Vec<Item> {
        self.items.iter().map(|item| {
            let clip = if item.clip == self.outer { *outer } else { (item.clip + by).intersect(outer) };
            let shape = replay::moved(&item.shape, by, |_, _| unreachable!()).unwrap();
            Item { clip, shape, curve: item.curve }
        }).collect()
    }

    pub(in crate::desktop) fn near(&self, by: Point<Pixels>, viewport: Bounds<Pixels>) -> bool {
        (self.ink + by).intersects(&viewport.dilate(px(48.)))
    }

    pub(super) fn paint(&self, by: Point<Pixels>, window: &mut Window, cx: &mut App, last: &mut Option<(u32, Rc<text::Block>)>, letters: &mut text::Letters) {
        if !self.near(by, window.content_mask().bounds) { return; }
        for item in &self.items {
            let mut paint = |window: &mut Window| item.shape.paint_at(by, &[], window, cx, last, letters);
            let mut draw = |window: &mut Window| match item.curve {
                CornerCurve::Circular => paint(window),
                curve => window.with_corner_curve(curve, &mut paint),
            };
            if item.clip == self.outer {
                draw(window);
            } else {
                window.with_content_mask(Some(ContentMask { bounds: item.clip + by }), draw);
            }
        }
    }
}

#[test]
fn a_repacked_row_keeps_its_layer_only_with_the_same_paint_and_position() {
    let packed = |color| {
        let clip = super::rect(0., 0., 120., 44.);
        let mut stage = Stage { clips: vec![clip], ..Stage::default() };
        stage.frame.items = (0..MIN_ITEMS).map(|_| Item {
            shape: Shape::Quad(clip, Default::default(), Fill::Solid(gpui::rgba(color).into()), Default::default(), gpui::rgba(0).into()),
            clip, curve: CornerCurve::Circular,
        }).collect();
        stage.retain_row(&mut LoomStretch::default());
        assert_eq!(stage.frame.items.len(), 1);
        stage.frame.items
    };
    let original = packed(0x4477aaff);
    let mut repeat = packed(0x4477aaff);
    assert!(original != repeat);
    assert!(same_layer(&original, &repeat));
    assert!(!same_layer(&original, &packed(0x884411ff)));
    let Shape::Row(_, offset) = &mut repeat[0].shape else { unreachable!() };
    offset.y = gpui::px(1.);
    assert!(!same_layer(&original, &repeat));
}
