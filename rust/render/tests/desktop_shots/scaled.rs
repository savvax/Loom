use crate::{desktop_input::Screen, picture::Picture};
use loom_render::{
    Frame,
    bindings::{PageScene, Prepared},
    geometry::Affine,
    list::{Revision, Surface, TextLine},
    page_images::PageImages,
    runtime::{Snapshot, alone, mounted_element},
    scene_drawing::SceneDrawing,
    software::{Bitmap, Glyph, GlyphSource, PaintError, PictureSource, paint_with_pictures},
    step_fills::{Label, StepFills},
};
use loom_runtime::layout::box_model::Size;

struct Blank;

impl PictureSource for Blank {
    fn pixels(&self, _: u32, _: &mut dyn FnMut(Bitmap<'_>) -> Result<(), PaintError>) -> Result<(), PaintError> {
        Ok(())
    }
}

impl GlyphSource for Blank {
    fn glyphs(&self, _: TextLine, _: f32, _: &mut dyn FnMut(Glyph<'_>) -> Result<(), PaintError>) -> Result<(), PaintError> {
        Ok(())
    }
}

impl Screen {
    pub fn picture_at(&mut self, scale: f32) -> Picture {
        self.page.set_scene_only(true);
        self.surface.resources += 1;
        self.settle();
        painted(&self.page.snapshot().unwrap(), self.surface.viewport, scale)
    }

    pub fn identity(&mut self, id: &str) -> u64 {
        self.settle();
        let page = self.page.snapshot().unwrap();
        page.layout.identity(page.layout.texture_source(u32::MAX, id).unwrap()).0
    }

    pub fn alone(&mut self, identity: u64, scale: f32) -> Option<Picture> {
        self.page.set_scene_only(true);
        self.surface.resources += 1;
        self.settle();
        let page = self.page.snapshot().unwrap();
        let display = alone(&page, mounted_element(&page, identity)?)?;
        let size = display.surface()?.0;
        Some(painted(&Snapshot { display: &display, ..page }, size, scale))
    }
}

fn painted(page: &Snapshot<'_, '_>, size: Size, scale: f32) -> Picture {
    let mut images = PageImages::default();
    images.prepare(page, Affine::IDENTITY, |_| Ok(None)).unwrap();
    let (mut steps, mut segments, mut blocks) = (Vec::new(), Vec::new(), 0);
    let mut label = |text: &str, letter: f64| {
        blocks += 1;
        Ok(Label { block: blocks - 1, width: text.len() as f64 * letter, height: 14., ascent: 11. })
    };
    StepFills::prepare_pictured(&mut steps, page, &images, |_, text, _, _| label(text, 8.)).unwrap();
    StepFills::prepare_segments(&mut segments, page, &images, |text, size, _, _| label(text, f64::from(size) / 2.)).unwrap();
    steps.append(&mut segments);
    let revision = Some((&images, Revision::from(page)));
    let bindings = Prepared { layout: Some(page.layout), steps: &steps, image_rows: revision, ..Prepared::default() };
    let scene = PageScene::new(page, bindings);
    let resources = scene.frame().resources;
    let bounds = Frame { width: size.width, height: size.height, ..Frame::default() };
    let drawing = SceneDrawing::new(page.display.drawing().unwrap(), bounds, resources, page.display).unwrap();
    let surface = Surface { width: size.width as f32, height: size.height as f32, scale, effects: true };
    let layer = paint_with_pictures(surface, drawing.list(), drawing.frame(scene.frame()), Some(&Blank), &Blank).unwrap();
    Picture { width: (size.width as f32 * scale) as usize, pixels: layer.bgra().as_chunks::<4>().0.to_vec() }
}
