use super::{
    Placing, Surface,
    desktop_page::{DesktopMeasurer, DesktopPage, NativePage},
    rect,
    resources::DecodedPicture,
};
use crate::desktop::{
    glass,
    media::named_pictures::{self, HostPicture},
    window::{self, contact::flight},
};
use loom_render::{
    Kind,
    list::Trust,
    presentation::Motion,
    runtime::{Grid, Page, PageSurface, Scroll, Size},
};
use safer_ffi::prelude::char_p;
use std::cell::{Cell, RefCell};

#[cfg(target_os = "android")]
#[path = "android.rs"]
pub(in crate::desktop) mod android;
#[cfg(target_os = "android")]
pub use android::run_lab;

macro_rules! document {
    ($name:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/", $name, ".loomb"))
    };
}

pub const SCENES: [&str; 11] = ["list", "chat", "push", "back", "swipe", "modal", "menu", "tabs", "folders", "glass", "idle"];

thread_local! {
    static PICTURES: RefCell<Vec<DecodedPicture>> = RefCell::default();
    static PHOTO: Cell<usize> = const { Cell::new(0) };
    pub static LAB: RefCell<Lab> = RefCell::default();
}

extern "C" fn image(_: char_p::Raw, _: char_p::Raw, w: f64, _: f64, _: f64, _: u32) -> HostPicture {
    let next = PHOTO.get();
    PHOTO.set(next + 1);
    let (index, width, height) = if w >= 100. {
        (16 + next % 4, 208., 104.)
    } else {
        (next % 16, 48., 48.)
    };
    PICTURES.with_borrow(|all| HostPicture {
        id: all[index].handle().unwrap(),
        width,
        height,
        ..Default::default()
    })
}

fn pictures() {
    let images = (0..20u32)
        .map(|i| {
            let (w, h) = if i < 16 { (96, 96) } else { (416, 208) };
            let mut pixels = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h {
                for x in 0..w {
                    let u = x as f32 / w as f32;
                    let v = y as f32 / h as f32;
                    let circle =
                        |cx: f32, cy: f32, r: f32| ((u - cx) * w as f32 / h as f32).powi(2) + (v - cy).powi(2) <= r * r;
                    let rgb = if i < 16 {
                        if circle(0.5, 0.38, 0.17) || circle(0.5, 0.99, 0.36) {
                            [242, 246, 255]
                        } else {
                            [
                                (42 + i * 41 % 140 + y / 2) as u8,
                                (96 + i * 13 % 96 + x / 2) as u8,
                                (200 - y / 2) as u8,
                            ]
                        }
                    } else if v > 0.86 - 0.43 * (1. - (u - 0.78).abs() * 2.) {
                        [31, 96, 105]
                    } else if v > 0.78 - 0.5 * (1. - (u - 0.31).abs() * 2.) {
                        [88, 146, 155]
                    } else if circle(0.48 + (i - 16) as f32 * 0.1, 0.26, 0.09) {
                        [255, 231, 152]
                    } else {
                        [116 + (y / 2) as u8, 187, 226]
                    };
                    pixels.extend(rgb);
                    pixels.push(255);
                }
            }
            DecodedPicture::rgba(w, h, &pixels).unwrap()
        })
        .collect();
    PICTURES.set(images);
    named_pictures::loom_host_page_image_source(Some(image));
}

pub fn install() {
    window::loom_host_on_glide(glide);
    window::loom_host_on_lift(lift);
}

extern "C" fn lift(_: f64, _: f64) -> bool {
    false
}

extern "C" fn glide(_: f32, _: f32, _: f32, dy: f32) -> bool {
    if dy == 0. {
        return false;
    }
    LAB.with_borrow_mut(|lab| lab.scroll(-f64::from(dy), window::now()));
    true
}

#[derive(Default)]
pub struct Lab {
    pub name: &'static str,
    layers: Vec<Layer>,
    pub start: Option<f64>,
    pub failure: Option<String>,
    pub distance: f64,
    pub driven: Option<Motion>,
    pub placements: usize,
    pub dark: bool,
}

struct Layer {
    page: Page<'static>,
    env: PageSurface,
    host: DesktopMeasurer,
    native: NativePage,
    desktop: DesktopPage,
    scroll: Option<u32>,
    dirty: bool,
    #[cfg(feature = "portable")]
    swift: bool,
}

impl Layer {
    fn new(bytes: &'static [u8], env: PageSurface) -> Result<Self, String> {
        let mut host = DesktopMeasurer::new(env.grid.backing);
        let mut page =
            Page::open_bytes(bytes, Trust::App, &[], &[], env, &mut host).map_err(|e| format!("open {e:?}"))?;
        page.set_scene_only(true);
        page.set_looks_ahead(true);
        let snap = page
            .step(&[], &[], env, &mut host)
            .map_err(|e| format!("initial layout {e:?}"))?;
        let scroll = (0..snap.session.instances().len())
            .find(|&i| {
                snap.layout
                    .element(i)
                    .is_some_and(|e| snap.layout.layout.tree.n(e).kind == Kind::Scroll)
            })
            .map(|i| i as u32);
        Ok(Self {
            page,
            env,
            host,
            native: NativePage::default(),
            desktop: DesktopPage::default(),
            scroll,
            dirty: true,
            #[cfg(feature = "portable")]
            swift: false,
        })
    }

    fn record(&mut self) -> Result<(), String> {
        let surface = Surface {
            width: self.env.viewport.width as f32,
            height: self.env.viewport.height as f32,
            scale: self.env.grid.backing as f32,
            effects: glass::loom_glass_supported(),
        };
        let snapshot = self.page.snapshot().map_err(|e| format!("snapshot {e:?}"))?;
        let scene = self.native.proof_scene(&snapshot)?;
        self.desktop
            .presenter
            .update(surface, scene.revision(), scene.frame())
            .map_err(|e| format!("record {e:?}"))?;
        self.dirty = false;
        Ok(())
    }

    fn place(&mut self, x: f32, y: f32) -> Result<(), String> {
        #[cfg(feature = "portable")]
        if self.swift {
            let size = self.env.viewport;
            android::portable::show(
                size.width as f32,
                size.height as f32,
                self.env.grid.backing as f32,
                window::staged_at(),
                x,
            );
            return Ok(());
        }
        if self.dirty {
            #[cfg(target_os = "android")]
            let _record = android::measure(android::RECORD);
            self.record()?;
        }
        let place = Placing {
            x,
            y,
            zoom: 1.,
            opacity: 1.,
            is_flat: false,
            background: 0,
        };
        let size = self.env.viewport;
        let scene = self.desktop.presenter.scene.as_ref().ok_or("empty scene")?;
        self.desktop
            .put(scene, rect(x, y, size.width as f32, size.height as f32), place)
            .map_err(|e| format!("placement {e:?}"))?;
        Ok(())
    }
}

impl Lab {
    pub fn reset(&mut self, name: &'static str, dark: bool) {
        *self = Self {
            name,
            dark,
            ..Default::default()
        };
        PHOTO.set(0);
        #[cfg(feature = "portable")]
        {
            let page: &[u8] = if name == "chat" {
                document!("chat")
            } else {
                document!("list")
            };
            if let Err(e) = android::portable::open(page, dark) {
                self.failure = Some(e.to_string());
            }
        }
    }

    fn scroll(&mut self, distance: f64, now: f64) {
        let Some(layer) = self.layers.first_mut() else { return };
        #[cfg(feature = "portable")]
        if layer.swift {
            let size = layer.env.viewport;
            if android::portable::scroll(size.width as f32 * 0.5, size.height as f32 * 0.5, -distance as f32) {
                self.distance += distance;
            } else {
                self.failure = Some("Swift scroll rejected".into());
            }
            return;
        }
        let Some(instance) = layer.scroll else {
            self.failure = Some("missing scroll view".into());
            return;
        };
        #[cfg(target_os = "android")]
        let _layout = android::measure(android::LAYOUT);

        layer.env.now = now;
        match layer
            .page
            .step(&[], &[Scroll { instance, distance }], layer.env, &mut layer.host)
        {
            Ok(_) => {
                layer.dirty = true;
                self.distance += distance;
            }
            Err(e) => self.failure = Some(format!("scroll {e:?}")),
        }
    }

    pub fn flings(&self) -> bool {
        matches!(self.name, "list" | "chat" | "glass")
    }

    fn center(&self) -> gpui::Point<gpui::Pixels> {
        let size = self.layers[0].env.viewport;
        gpui::point(gpui::px(size.width as f32 / 2.), gpui::px(size.height as f32 / 2.))
    }

    pub fn prime(&mut self, now: f64) {
        if self.flings() && self.failure.is_none() && !self.layers.is_empty() {
            flight::prime(self.center());
            self.scroll(24., now);
            window::loom_host_redraw();
        }
    }

    #[cfg(any(test, feature = "portable"))]
    pub fn drive_scroll(&mut self, now: f64) -> Option<f64> {
        let env = self.layers[0].env;
        let edges = loom_render::motion::Edges {
            length: env.viewport.height,
            furthest: f64::MAX,
            bounces_at_start: false,
            bounces_at_end: false,
        };
        let motion = Motion::fling(
            now, self.distance, 4400., edges, env.grid.backing, loom_render::presentation::FlingCurve::Android,
        )?;
        self.start = Some(now);
        self.driven = Some(motion);
        window::loom_host_redraw();
        Some(motion.end_time() - now)
    }

    pub fn begin(&mut self, now: f64) -> f64 {
        if self.layers.is_empty() || self.failure.is_some() {
            self.failure.get_or_insert("page did not open".into());
            return 0.;
        }
        self.start = Some(now);
        if self.name == "idle" {
            return 5.;
        }
        if self.flings() {
            if let Some(duration) = flight::fling(self.center(), now) {
                return duration;
            }
            #[cfg(feature = "portable")]
            if let Some(duration) = self.drive_scroll(now) {
                return duration;
            }
            self.failure = Some("retained fling rejected".into());
            return 0.;
        }
        window::loom_host_redraw();
        if self.name == "swipe" {
            0.55
        } else if self.name == "folders" {
            0.4
        } else if self.name == "tabs" {
            0.8
        } else if matches!(self.name, "modal" | "menu") {
            0.6
        } else {
            0.3
        }
    }

    pub fn drag_delta(&mut self, now: f64) -> Option<f32> {
        let elapsed = now - self.start?;
        if self.name != "swipe" || self.placements == 0 || elapsed >= 0.25 { return None; }
        let distance = self.layers[0].env.viewport.width * 1.6 * elapsed;
        let dx = distance - self.distance;
        self.distance = distance;
        Some(dx as f32)
    }

    fn slide(&mut self, w: f32, h: f32, start: f64, now: f64) -> Result<bool, String> {
        use crate::desktop::stage::{navigation::LoomPageTrack, stage};
        use loom_animation_clock::{Change, Kind, LayerState, Output, Preset, Property, Timeline, Timing};
        let panel = match self.name { "modal" => Some(330.), "menu" => Some(16.), _ => None };
        let returning = panel.is_some() && now >= start + 0.3;
        let folders = self.name == "folders";
        let sections = self.name == "tabs" || folders;
        let push = self.name == "push" || folders || (sections && now < start + 0.4);
        let width = f64::from(w);
        let swipe = self.name == "swipe";
        let dragging = swipe && now < start + 0.25;
        let start = if swipe { start + 0.25 } else if sections && !push { start + 0.4 } else { start };
        let retreat = if sections { width } else if swipe { (width / 3.).round() } else { width * 0.3 };
        let mut timeline = Timeline::new();
        for i in 0..2 {
            if returning && i == 0 { continue; }
            let (from, target) = if let Some(travel) = panel {
                ([travel, -travel][i], [0., travel][i])
            } else if folders {
                (width * 0.75, [-width, 0.][i])
            } else if push {
                ([retreat, width][i], [-retreat, 0.][i])
            } else {
                ([-retreat, -width][i], [0., width][i])
            };
            let layer = timeline.make_layer(LayerState {
                position_x: from,
                position_y: from,
                ..Default::default()
            });
            let property = if panel.is_some() { Property::PositionY } else { Property::PositionX };
            let timing = if panel.is_some() {
                Timing::new(Kind::Bezier(1. / 3., 0., 2. / 3., 1.), 0.3, i as f64 * 0.3)
            } else if sections {
                Timing::new(Kind::Spring { mass: 3., stiffness: 1000., damping: 500., spring_duration: 0.5 }, 0.4, 0.)
            } else {
                Timing::new(Kind::Timing(Preset::EaseInOut), 0.3, 0.)
            };
            timeline.commit(
                start,
                &[Change {
                    layer,
                    property,
                    destination: 0.,
                    timing: Some(timing),
                    frames: None,
                    token: None,
                }],
                &mut Output::default(),
            );
            let Some(clock) = timeline.finite_track(layer, property) else {
                return Ok(false);
            };
            let track = LoomPageTrack {
                layer: i as u64,
                view: i as u64 + 1,
                time: now,
                property: u8::from(panel.is_some()),
                target,
                speed: if folders { -width * 3.125 } else { 0. },
                width,
                height: h.into(),
                first: if panel.is_some() { 1 } else { i },
                end: if panel.is_some() { 2 } else { i + 1 },
                views: 2,
                tracks: if returning { 1 } else { 2 },
                ..Default::default()
            };
            let accepted = if dragging {
                let held = LoomPageTrack { extent: width, depth: 3., active: i == 1, inverted: true, previous_x: -retreat,
                    target: [-retreat, 0.][i], ..track };
                stage(|stage| stage.offer(held, None))
            } else {
                stage(|stage| stage.offer(track, clock))
            };
            if !accepted { return Ok(false); }
        }
        if dragging { window::loom_host_link(0.); }
        let first = stage(|s| s.frame.items.len());
        self.layers[0].place(0., 0.)?;
        let second = stage(|s| s.frame.items.len());
        self.layers[1].place(0., 0.)?;
        stage(|s| if panel.is_some() {
            s.navigation.marks.push((second, if returning { 1 } else { 3 }));
        } else {
            s.navigation.marks.extend([(first, 1), (second, 2)]);
        });
        Ok(true)
    }

    fn draw(&mut self, w: f32, h: f32, scale: f32, now: f64) -> Result<(), String> {
        if self.layers.is_empty() {
            if PICTURES.with_borrow(|p| p.first().is_none_or(|v| v.handle().is_err())) {
                pictures();
            }
            let env = PageSurface {
                viewport: Size {
                    width: w.into(),
                    height: h.into(),
                },
                now,
                grid: Grid {
                    factor: 1.,
                    backing: scale.into(),
                },
                dark: self.dark,
                app_active: true,
                renders_frames: true,
                ..Default::default()
            };
            let base: &[u8] = if self.name == "chat" {
                document!("chat")
            } else {
                document!("list")
            };
            self.layers.push(Layer::new(base, env)?);
            #[cfg(feature = "portable")]
            {
                self.layers[0].swift = true;
                named_pictures::loom_host_page_image_source(Some(image));
            }
            let overlay: Option<&[u8]> = match self.name {
                "push" | "back" | "swipe" => Some(document!("chat")),
                "modal" => Some(document!("modal")),
                "menu" => Some(document!("menu")),
                "tabs" => Some(document!("tabs")),
                "folders" => Some(document!("folders")),
                "glass" => Some(document!("glass")),
                _ => None,
            };
            if let Some(overlay) = overlay {
                self.layers.push(Layer::new(overlay, env)?);
            }
        }
        if let Some(start) = self.start {
            self.placements += 1;
            if let Some(motion) = self.driven {
                let sample = motion.sample(now);
                let delta = sample.position - self.distance;
                if delta >= 0.01 {
                    self.scroll(delta, now);
                }
                if !sample.finished {
                    window::loom_host_link(0.);
                }
            }
            let duration = match self.name {
                "swipe" => 0.55,
                "tabs" => 0.8,
                "folders" => 0.4,
                "modal" | "menu" => 0.6,
                _ => 0.,
            };
            if now < start + duration {
                return self.slide(w, h, start, now)?.then_some(()).ok_or("page handoff refused".into());
            }
            if matches!(self.name, "push" | "back") && now < start + 0.3 && self.slide(w, h, start, now)? {
                return Ok(());
            }
        }
        if self.name == "folders" {
            let x = if self.start.is_some() { -w } else { -w * 0.25 };
            self.layers[0].place(x, 0.)?;
            return self.layers[1].place(w + x, 0.);
        }
        let together = matches!(self.name, "modal" | "menu" | "tabs");
        let t = self.start.map_or(0., |start| (now - start).max(0.));
        let motion = Motion::to(0., 0., 0., 1., 0.3).unwrap();
        let mut p = motion.sample(if together && t > 0.3 { 0.6 - t } else { t }).position as f32;
        if matches!(self.name, "back" | "swipe") {
            p = 1. - p;
        }
        let (dx, x, y) = match self.name {
            "push" | "back" | "swipe" => (-w * p * 0.3, w * (1. - p), 0.),
            "tabs" => (-w * p, w * (1. - p), 0.),
            "modal" => (0., 0., 330. * (1. - p)),
            "menu" => (0., 0., 16. * (1. - p)),
            _ => (0., 0., 0.),
        };
        self.layers[0].place(dx, 0.)?;
        if self.layers.len() > 1 {
            if self.name != "menu" || p > 0. {
                self.layers[1].place(x, y)?;
            }
            if self.start.is_some() && self.name != "glass" && t < if together { 0.6 } else { 0.3 } {
                window::loom_host_link(0.);
            }
        }
        Ok(())
    }
}

pub extern "C" fn frame(w: f32, h: f32, scale: f32, now: f64) {
    LAB.with_borrow_mut(|lab| {
        if lab.failure.is_none()
            && let Err(e) = lab.draw(w, h, scale, now)
        {
            lab.failure = Some(e);
        }
    });
    #[cfg(target_os = "android")]
    android::ready();
}
