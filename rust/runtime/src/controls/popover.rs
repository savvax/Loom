use super::{hit::HitNode, swift_max, swift_min};
use crate::model::Frame;

pub fn clipped_anchor(rect: Frame, bounds: Frame) -> Option<Frame> {
    let x = swift_max(rect.x, bounds.x);
    let y = swift_max(rect.y, bounds.y);
    let width = swift_min(rect.x + rect.width, bounds.x + bounds.width) - x;
    let height = swift_min(rect.y + rect.height, bounds.y + bounds.height) - y;
    (width > 0. && height > 0.).then_some(Frame {
        x,
        y,
        width,
        height,
    })
}

pub fn visible_anchor(
    nodes: &[HitNode],
    target: u32,
    visible: Frame,
    mut rendered: impl FnMut(u32) -> Frame,
) -> Option<Frame> {
    let node = nodes.get(target as usize)?;
    if node.hidden {
        return None;
    }
    let mut rect = clipped_anchor(rendered(target), visible)?;
    let mut next = node.parent;
    for _ in 0..nodes.len() {
        let Some(id) = next else { return Some(rect) };
        let parent = nodes.get(id as usize)?;
        if parent.hidden {
            return None;
        }
        if parent.scroll_offset.is_some() || (!parent.escapes_frame && !parent.transparent) {
            rect = clipped_anchor(rect, rendered(id))?;
        }
        next = parent.parent;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::Point;
    fn rect(x: f64, y: f64, width: f64, height: f64) -> Frame {
        Frame {
            x,
            y,
            width,
            height,
        }
    }
    #[test]
    fn anchor_is_clipped_to_its_bounds() {
        assert_eq!(
            clipped_anchor(rect(-10., 10., 50., 40.), rect(0., 0., 100., 100.)),
            Some(rect(0., 10., 40., 40.))
        );
    }

    #[test]
    fn only_part_inside_every_clipping_parent_counts() {
        let mut nodes = [HitNode::default(); 5];
        for (i, n) in nodes.iter_mut().enumerate() {
            n.parent = i.checked_sub(1).map(|p| p as u32);
        }
        nodes[0].escapes_frame = true;
        nodes[1].scroll_offset = Some(Point::default());
        nodes[2].transparent = true;
        let visible = rect(0., 0., 200., 200.);
        let mut frames = [
            rect(0., 0., 30., 30.),
            rect(20., 0., 90., 40.),
            Frame::default(),
            rect(0., 0., 50., 90.),
            rect(10., 10., 60., 60.),
        ];
        let anchor =
            |n: &[HitNode], v: Frame, f: &[Frame]| visible_anchor(n, 4, v, |i| f[i as usize]);
        assert_eq!(
            anchor(&nodes, visible, &frames),
            Some(rect(20., 10., 30., 30.))
        );
        assert_eq!(
            anchor(&nodes, rect(0., 0., 25., 15.), &frames),
            Some(rect(20., 10., 5., 5.))
        );
        frames[3].width = 20.;
        assert_eq!(anchor(&nodes, visible, &frames), None);
        frames[3].width = 50.;
        for i in [4, 1] {
            nodes[i].hidden = true;
            assert_eq!(anchor(&nodes, visible, &frames), None);
            nodes[i].hidden = false;
            assert!(anchor(&nodes, visible, &frames).is_some());
        }
    }
}
