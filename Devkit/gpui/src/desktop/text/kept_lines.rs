use super::{Letters, Look, Part, Segment, spot};
use gpui::{App, Pixels, ShapedLine, Priority, TextAlign, Window, WindowTextSystem, point, px};
use std::{cell::{Cell, OnceCell}, rc::Rc};

const NEAR: usize = 8;
const FLING: usize = 64;
const AHEAD: usize = 4;

#[cfg(test)]
thread_local! {
    pub(super) static PREPARED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(super) struct KeptLine {
    look: Look,
    lines: OnceCell<Option<Vec<ShapedLine>>>,
}

#[derive(Default)]
pub struct ShownLines {
    lines: Vec<Rc<KeptLine>>,
    expected: Cell<usize>,
    searched: Cell<bool>,
    ahead: Cell<usize>,
}

#[derive(Default)]
pub(super) struct KeptLines {
    last: Rc<ShownLines>,
    now: Vec<Rc<KeptLine>>,
}

impl ShownLines {
    pub(super) fn add(&mut self, shown: &KeptLines) {
        self.lines.extend_from_slice(&shown.now);
    }
}

impl KeptLines {
    pub(super) fn after(last: Rc<ShownLines>) -> Self {
        Self { last, now: Vec::new() }
    }

    pub(super) fn begin_frame(&mut self) {
        if !self.now.is_empty() {
            if let Some(last) = Rc::get_mut(&mut self.last) {
                std::mem::swap(&mut last.lines, &mut self.now);
                last.expected.set(0);
                last.searched.set(false);
                last.ahead.set(0);
            } else {
                self.last = Rc::new(ShownLines { lines: std::mem::take(&mut self.now), ..Default::default() });
            }
        }
    }

    pub(super) fn end_frame(&mut self) {
        if let Some(last) = Rc::get_mut(&mut self.last) {
            last.lines.clear();
        } else {
            self.last = Rc::default();
        }
    }

    pub(super) fn line(&mut self, look: Look, segments: &[Segment], part: &Part, window: &Window) -> Rc<KeptLine> {
        let kept = self.find(&look).unwrap_or_else(|| Rc::new(KeptLine { lines: OnceCell::new(), look }));
        kept.lines.get_or_init(|| look.lines(segments, part, window.text_system()));
        self.now.push(kept.clone());
        kept
    }

    pub(super) fn ahead(&mut self, look: Look, window: &Window, cx: &App) {
        if let Some(kept) = self.find(&look) {
            self.now.push(kept);
            return;
        }
        if self.last.ahead.get() >= AHEAD { return; }
        let Some(block) = super::block(look.block) else { return };
        self.last.ahead.set(self.last.ahead.get() + 1);
        let kept = Rc::new(KeptLine { lines: OnceCell::new(), look });
        let pending = Rc::downgrade(&kept);
        let block = Rc::downgrade(&block);
        let system = Rc::downgrade(window.text_system());
        self.now.push(kept);
        cx.spawn_with_priority(Priority::Low, async move |_| {
            let (Some(kept), Some(block), Some(system)) = (pending.upgrade(), block.upgrade(), system.upgrade()) else { return };
            if let Some((_, segments, part)) = block.drawing(look.line) {
                kept.lines.get_or_init(|| look.lines(segments, part, &system));
            }
        }).detach();
    }

    fn find(&mut self, look: &Look) -> Option<Rc<KeptLine>> {
        let ShownLines { lines, expected, searched, .. } = &*self.last;
        let from = expected.get();
        let end = lines.len().min(from + NEAR);
        let at = (from..end).chain(from.saturating_sub(NEAR)..from).find(|&at| lines[at].look == *look).or_else(|| {
            if searched.replace(true) { return None; }
            (end..lines.len().min(from + FLING)).find(|&at| lines[at].look == *look)
        })?;
        expected.set(at + 1);
        Some(lines[at].clone())
    }
}

impl KeptLine {
    pub(super) fn paint(&self, baseline: f32, window: &mut Window, cx: &mut App) -> bool {
        let Some(Some(lines)) = self.lines.get() else { return false };
        for line in lines {
            let y = spot(point(Pixels::ZERO, px(baseline)), line.font_size, window.scale_factor()).y;
            if let Err(e) = line.paint(point(Pixels::ZERO, y), Pixels::ZERO, TextAlign::Left, None, window, cx) {
                eprintln!("Loom text: {e}");
            }
        }
        true
    }
}

impl Look {
    fn lines(&self, segments: &[Segment], part: &Part, system: &WindowTextSystem) -> Option<Vec<ShapedLine>> {
        #[cfg(test)]
        PREPARED.set(PREPARED.get() + 1);
        let font = &segments.iter().find_map(|s| s.styles.first())?.1.font;
        let (mut lines, mut letters, mut has_emoji) = (Vec::new(), Letters::default(), false);
        self.gather(segments, part, 0., &mut letters, |letters, emoji| {
            has_emoji |= emoji.is_some();
            lines.extend(letters.keep(font, system));
        });
        let is_level = |line: &ShapedLine| line.runs.iter().flat_map(|run| run.glyphs.iter()).all(|glyph| !glyph.is_emoji && glyph.position.y == Pixels::ZERO);
        (!has_emoji && lines.iter().all(is_level)).then_some(lines)
    }
}
