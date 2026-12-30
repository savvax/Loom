use super::scene::{GradientShape, Pen, SceneGradient};
use super::theme::{from_hsb, hsb};
use super::{Cap, Effect, Join, Rgba, Shell, Step, Stroke};
use crate::controls::pickers::{ColorComponents, ColorGeometry, ColorPicker, ColorTouch, Hsv};
use crate::model::{Frame, TableRange};

const WHITE: Rgba = [1.; 4];
const BLACK: Rgba = [0., 0., 0., 1.];
const KNOB: f64 = 45.;

fn unpacked(rgb: u32) -> Hsv {
    let part = |shift: u32| f64::from(rgb >> shift & 0xff) / 255.;
    let [hue, saturation, brightness] = hsb([part(16), part(8), part(0), 1.]);
    Hsv { hue, saturation, brightness }
}

fn packed(color: Hsv) -> u32 {
    from_hsb([color.hue, color.saturation, color.brightness])
        .into_iter()
        .fold(0, |rgb, part| rgb << 8 | (part.clamp(0., 1.) * 255.).round() as u32)
}

fn ink(hue: f64, saturation: f64, brightness: f64) -> Rgba {
    let [r, g, b] = from_hsb([hue, saturation, brightness]);
    [r, g, b, 1.]
}

pub(super) fn read(text: &str) -> Option<u32> {
    let digits = text.strip_prefix('#').unwrap_or(text).get(..6)?;
    let known = digits.bytes().all(|byte| byte.is_ascii_hexdigit());
    known.then(|| u32::from_str_radix(digits, 16).ok()).flatten()
}

pub struct RGB;

impl ColorComponents for RGB {
    fn pack(&self, hsv: Hsv) -> u32 { packed(hsv) }
    fn unpack(&self, rgb: u32) -> Hsv { unpacked(rgb) }
}

#[derive(Default)]
pub(super) struct Picker {
    state: ColorPicker,
}

impl Picker {
    pub fn show(&mut self, next: Option<u32>) -> Hsv {
        if let Some(rgb) = next { self.state.show_rgb(rgb, &RGB); }
        self.state.color
    }

    pub fn touch(&mut self, frame: Frame, touch: ColorTouch) -> Option<u32> {
        let geometry = ColorGeometry::new(frame.width, frame.height);
        match touch {
            ColorTouch::Press(p) => Some(self.state.press(p, &geometry, None, &RGB)),
            ColorTouch::Drag(p) => self.state.drag(p, &geometry, &RGB),
            ColorTouch::Release => self.state.release(&RGB),
            ColorTouch::Cancel => {
                self.state.cancel();
                None
            }
        }
    }
}

fn shade(pen: &mut Pen<'_>, shell: Shell, angle: f64, colors: impl IntoIterator<Item = (f64, Rgba)>) {
    let start = pen.stops().len();
    pen.stops().extend(colors);
    let count = (pen.stops().len() - start) as u32;
    let stops = TableRange { start: start as u32, count };
    let gradient = pen.shade(SceneGradient { shape: GradientShape::Linear { angle }, stops });
    pen.put(Step::Shade { shell, gradient });
}

fn line(width: f64) -> Stroke {
    Stroke {
        width,
        color: WHITE,
        dash: TableRange::default(),
        phase: 0.,
        trim: None,
        cap: Cap::Round,
        join: Join::Miter,
    }
}

pub(super) fn draw(color: Hsv, bounds: Frame, pen: &mut Pen<'_>) {
    let geometry = ColorGeometry::new(bounds.width, bounds.height);
    let (plane, bar) = (geometry.plane, geometry.bar);
    let Hsv { hue, saturation, brightness } = color;
    let shell = |frame: Frame, radius: f64| Shell {
        frame: Frame { x: bounds.x + frame.x, y: bounds.y + frame.y, ..frame },
        radii: [radius.min(frame.width / 2.).min(frame.height / 2.); 4],
        smooth: false,
    };
    let level = pen.level();
    let gray = [brightness, brightness, brightness, 1.];
    let below = Frame { x: 0., y: plane.height, width: bounds.width, height: bounds.height - plane.height };
    pen.put(Step::Fill { shell: shell(below, 0.), color: gray });
    if plane.height > 0. {
        let hues = (0..=6).map(|part| f64::from(part) / 6.).map(|at| (at, ink(at, 1., brightness)));
        shade(pen, shell(plane, 0.), 90., hues);
        let clear = [brightness, brightness, brightness, 0.];
        shade(pen, shell(plane, 0.), 180., [(0., clear), (1., gray)]);
    }
    if bar.width > 0. {
        let shell = shell(bar, bar.height / 2.);
        shade(pen, shell, 90., [(0., ink(hue, saturation, 1.)), (1., BLACK)]);
        pen.put(Step::Border { shell, stroke: line(1.) });
    }
    if plane.height > 0. {
        let place = |at: f64, side: f64| (side * at - KNOB / 2.).min(side - KNOB).max(0.);
        let (x, y) = (place(hue, plane.width), place(1. - saturation, plane.height));
        let disc = |inset: f64| {
            let side = KNOB - inset * 2.;
            shell(Frame { x: x + inset, y: y + inset, width: side, height: side }, side / 2.)
        };
        pen.put(Step::Shadow { shell: disc(4.), offset: [0., 0.75], radius: 1.125, color: [0., 0., 0., 0.25] });
        let shell = disc(3.);
        pen.put(Step::Fill { shell, color: ink(hue, saturation, brightness) });
        pen.put(Step::Border { shell, stroke: line(1.) });
    }
    if bar.width > 0. {
        let pointer = shell(geometry.pointer(brightness), 0.);
        pen.open(Effect::Clip(pointer));
        let frame = pointer.frame;
        let (left, right, middle) = (0.5, frame.width - 0.5, frame.width / 2.);
        for (base, tip) in [(0.5, 6.5), (frame.height - 0.5, frame.height - 6.5)] {
            let path = pen.trace(|tracer| {
                tracer.start([left, base]);
                tracer.line([right, base]);
                tracer.line([middle, tip]);
                tracer.close();
            });
            pen.put(Step::Path {
                path,
                frame,
                fits: false,
                fill: Some(BLACK),
                even_odd: false,
                stroke: Some(line(1.)),
            });
        }
    }
    pen.close(level);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::Point;
    use crate::controls::pickers::{ColorPart, hex};

    const PICKER_FRAME: Frame = Frame {
        x: 0.,
        y: 0.,
        width: 350.,
        height: 122.,
    };

    #[test]
    fn picker_rgb_round_trips_and_formats_color() {
        for rgb in (0..=0xffffff).step_by(4099) {
            assert_eq!(packed(unpacked(rgb)), rgb);
            assert_eq!(read(std::str::from_utf8(&hex(rgb)).unwrap()), Some(rgb));
        }
        for (hue, saturation, brightness, expected) in [
            (0., 0., 0., b"#000000"),
            (0., 0., 1., b"#ffffff"),
            (0., 1., 1., b"#ff0000"),
            (1., 1., 1., b"#ff0000"),
            (1. / 3., 1., 1., b"#00ff00"),
            (2. / 3., 1., 1., b"#0000ff"),
            (0.5, 0.5, 0.8, b"#66cccc"),
        ] {
            assert_eq!(
                &hex(packed(Hsv {
                    hue,
                    saturation,
                    brightness
                })),
                expected
            );
        }
        assert_eq!(&hex(packed(unpacked(0x00000a))), b"#00000a");
        for byte in 0..=255 {
            let expected = format!("#{byte:02x}{byte:02x}{byte:02x}");
            assert_eq!(
                &hex(packed(unpacked(byte * 0x10101)))[..],
                expected.as_bytes()
            );
        }
    }

    #[test]
    fn picker_hsv_samples_match_the_channel_formula() {
        for h in 0..=14 {
            for s in 0..=7 {
                for v in 0..=9 {
                    let hue = f64::from(h) * 0.07;
                    let saturation = f64::from(s) * 0.13;
                    let brightness = f64::from(v) * 0.11;
                    let expected = [5., 3., 1.].into_iter().fold(0, |rgb, n| {
                        let k = (n + hue * 6.) % 6.;
                        let channel = brightness * (1. - saturation * k.min(4. - k).clamp(0., 1.));
                        rgb << 8 | (channel * 255.).round() as u32
                    });
                    assert_eq!(
                        packed(Hsv {
                            hue,
                            saturation,
                            brightness
                        }),
                        expected
                    );
                }
            }
        }
    }

    #[test]
    fn picker_rejects_bad_colors_and_applies_host_changes_during_drag() {
        assert_eq!(
            ["#2481cc", "2481CC", "#2481ccff"].map(read),
            [Some(0x2481cc); 3]
        );
        let invalid = [
            "",
            "#",
            "#12345",
            "+12345",
            "#zzzzzz",
            "red",
            "\u{ff11}23456",
        ];
        assert_eq!(invalid.map(read), [None; 7]);
        let mut picker = Picker::default();
        picker.show(read("#ff0000"));
        let spot = Point { x: 175., y: 41. };
        assert_eq!(
            picker.touch(PICKER_FRAME, ColorTouch::Press(spot)),
            Some(0x80ffff)
        );
        assert_eq!(packed(picker.show(read("#ffff00"))), 0xffff00);
        assert_eq!(
            picker.touch(PICKER_FRAME, ColorTouch::Drag(spot)),
            Some(0x80ffff)
        );
    }

    #[test]
    fn picker_preserves_the_part_for_each_copied_gesture() {
        let geometry = ColorGeometry::new(350., 122.);
        let at = Point { x: 42., y: 82. };
        assert_eq!(geometry.part(at, Frame::default()), ColorPart::Brightness);
        assert_eq!(
            geometry.part(Point { x: 308., y: 82. }, Frame::default()),
            ColorPart::Plane
        );
        let mut first = ColorPicker::default();
        assert!(first.show_rgb(0xff0000, &RGB));
        assert!(!first.show_rgb(0xff0000, &RGB));
        assert_eq!(
            geometry.pick(ColorPart::Brightness, at, first.color),
            first.color
        );
        assert_eq!(first.press(at, &geometry, None, &RGB), 0xff0000);
        let (shown, part) = first.tracking();
        let mut second = ColorPicker::restore(first.color, shown, part);
        first.cancel();
        assert_eq!(first.release(&RGB), None);
        assert_eq!(
            second.drag(Point { x: 175., y: 0. }, &geometry, &RGB),
            Some(0x800000)
        );
        assert_eq!(second.release(&RGB), Some(0x800000));
        assert_eq!(packed(first.color), 0xff0000);

        assert_eq!(
            first.press(Point { x: 175., y: 97. }, &geometry, None, &RGB),
            0x800000
        );
        assert_eq!(
            first.drag(Point { x: 241.5, y: 10. }, &geometry, &RGB),
            Some(0x400000)
        );
        assert_eq!(
            first.color,
            Hsv {
                hue: 0.,
                saturation: 1.,
                brightness: 0.25
            }
        );
        assert_eq!(first.release(&RGB), Some(0x400000));
        assert_eq!(
            first.press(Point { x: 241.5, y: 77. }, &geometry, None, &RGB),
            0x400000
        );
        assert_eq!(
            first.drag(Point { x: 42., y: 40. }, &geometry, &RGB),
            Some(0xff0000)
        );
        first.press(Point { x: 70., y: 41. }, &geometry, None, &RGB);
        first.drag(Point { x: 140., y: 97. }, &geometry, &RGB);
        assert_eq!(
            first.color,
            Hsv {
                hue: 0.4,
                saturation: 0.,
                brightness: 1.
            }
        );
    }

    #[test]
    fn picker_uses_the_shown_pointer_and_ignores_parts_without_space() {
        let mut picker = Picker::default();
        let bounds = Frame {
            width: 60.,
            ..PICKER_FRAME
        };
        assert_eq!(ColorGeometry::new(60., 122.).bar.width, 0.);
        let initial = picker.show(read("#2481cc"));
        picker.touch(bounds, ColorTouch::Press(Point { x: 30., y: 90. }));
        assert_eq!(
            picker.state.color,
            Hsv {
                hue: 0.5,
                saturation: 0.,
                ..initial
            }
        );

        let mut picker = Picker::default();
        picker.show(read("#2481cc"));
        for bounds in [
            Frame {
                height: 40.,
                ..PICKER_FRAME
            },
            Frame::default(),
        ] {
            assert_eq!(
                picker.touch(bounds, ColorTouch::Press(Point::default())),
                Some(0x2481cc)
            );
            assert_eq!(picker.state.color, initial);
        }
        let geometry = ColorGeometry::new(350., 122.);
        let shown = geometry.pointer(1.);
        let spot = Point {
            x: shown.x + shown.width / 2.,
            y: shown.y + 2.,
        };
        let mut state = ColorPicker::default();
        state.show_rgb(0x800000, &RGB);
        assert_eq!(state.press(spot, &geometry, Some(shown), &RGB), 0xff0000);
        let mut state = ColorPicker::default();
        state.show_rgb(0x800000, &RGB);
        state.press(spot, &geometry, None, &RGB);
        assert_eq!(state.color.brightness, 128. / 255.);
        assert!(state.color.saturation < 0.1);
    }

    #[test]
    fn picker_cancels_and_preserves_exact_hue_when_clamped_or_echoed() {
        let mut picker = Picker::default();
        picker.show(read("#ff0000"));
        let press = |x, y| ColorTouch::Press(Point { x, y });
        let drag = |x, y| ColorTouch::Drag(Point { x, y });
        assert_eq!(picker.touch(PICKER_FRAME, drag(70., 0.)), None);
        assert_eq!(picker.touch(PICKER_FRAME, ColorTouch::Release), None);
        assert_eq!(picker.touch(PICKER_FRAME, press(175., 41.)), Some(0x80ffff));
        assert_eq!(picker.touch(PICKER_FRAME, drag(175., 41.)), None);
        assert_eq!(
            picker.touch(PICKER_FRAME, ColorTouch::Release),
            Some(0x80ffff)
        );
        assert_eq!(picker.touch(PICKER_FRAME, ColorTouch::Release), None);
        picker.touch(PICKER_FRAME, press(175., 41.));
        picker.touch(PICKER_FRAME, ColorTouch::Cancel);
        assert_eq!(picker.touch(PICKER_FRAME, drag(70., 0.)), None);
        assert_eq!(picker.touch(PICKER_FRAME, ColorTouch::Release), None);

        let start = picker.show(read("#2481cc"));
        picker.touch(PICKER_FRAME, press(100., 97.));
        assert_eq!(picker.touch(PICKER_FRAME, drag(500., 97.)), Some(0));
        let black = Hsv {
            brightness: 0.,
            ..start
        };
        assert_eq!(picker.state.color, black);
        assert_eq!(picker.show(read("#000000")), black);
        assert_eq!(picker.show(None), black);
        assert_eq!(picker.show(read("not a colour")), black);
        assert_eq!(picker.touch(PICKER_FRAME, ColorTouch::Release), Some(0));
        assert_eq!(
            picker.show(read("#ffffff")),
            Hsv {
                hue: 0.,
                saturation: 0.,
                brightness: 1.
            }
        );

        picker.show(read("#2481cc"));
        picker.touch(PICKER_FRAME, press(0., 30.));
        assert_eq!(picker.state.color.hue, 0.);
        picker.touch(PICKER_FRAME, drag(-900., -900.));
        assert_eq!(
            (picker.state.color.hue, picker.state.color.saturation),
            (1. / 350., 1.)
        );
        picker.touch(PICKER_FRAME, drag(f64::INFINITY, 900.));
        assert_eq!(
            (picker.state.color.hue, picker.state.color.saturation),
            (1., 0.)
        );
    }

    #[test]
    fn color_picker_keeps_the_chosen_part_and_exact_hsv_between_reports() {
        let mut picker = Picker::default();
        let bounds = Frame { width: 350., height: 122., ..Frame::default() };
        let press = |x, y| ColorTouch::Press(Point { x, y });
        let drag = |x, y| ColorTouch::Drag(Point { x, y });
        picker.show(read("#ff0000"));
        assert_eq!(picker.touch(bounds, press(175., 41.)), Some(0x80ffff));
        assert_eq!(picker.state.color, Hsv { hue: 0.5, saturation: 0.5, brightness: 1. });
        assert_eq!(picker.touch(bounds, drag(175., 41.)), None);
        assert_eq!(picker.touch(bounds, ColorTouch::Release), Some(0x80ffff));

        let start = picker.show(read("#2481cc"));
        picker.touch(bounds, press(241.5, 97.));
        assert_eq!(picker.state.color, Hsv { brightness: 0.25, ..start });
        picker.touch(bounds, press(100., 97.));
        assert_eq!(picker.touch(bounds, drag(500., 97.)), Some(0));
        assert_eq!(picker.state.color, Hsv { brightness: 0., ..start });
        assert_eq!(picker.show(read("#000000")), Hsv { brightness: 0., ..start });
        picker.touch(bounds, press(100., 97.));
        picker.touch(bounds, drag(150., 10.));
        assert_eq!(picker.state.color, Hsv { brightness: 1. - 108. / 266., ..start });
        picker.touch(bounds, press(150., 78.));
        picker.touch(bounds, drag(42., 30.));
        assert_eq!(picker.state.color, Hsv { brightness: 1., ..start });
        picker.touch(bounds, press(70., 30.));
        picker.touch(bounds, drag(140., 100.));
        assert_eq!(picker.state.color, Hsv { hue: 0.4, saturation: 0., brightness: 1. });
        picker.touch(bounds, drag(-40., -10.));
        assert_eq!(picker.state.color, Hsv { hue: 1. / 350., saturation: 1., brightness: 1. });
        picker.touch(bounds, drag(900., 300.));
        assert_eq!(picker.state.color, Hsv { hue: 1., saturation: 0., brightness: 1. });
        picker.touch(bounds, press(0., 30.));
        assert_eq!(picker.state.color.hue, 0.);
    }

    #[test]
    fn color_picker_ignores_unchanged_input_and_repaints_a_shared_color() {
        let bounds = Frame { width: 350., height: 122., ..Frame::default() };
        let (mut first, mut second) = (Picker::default(), Picker::default());
        let initial = read("#2481cc");
        assert_eq!(packed(first.show(initial)), 0x2481cc);
        let before = second.show(initial);
        let pick = first.touch(bounds, ColorTouch::Press(Point { x: 175., y: 41. }));
        assert_eq!(pick, Some(0x66cccc));
        let picked = first.state.color;
        assert_eq!(first.show(initial), picked);
        assert_eq!(first.show(pick), picked);
        assert_eq!(second.show(pick), picked);
        assert_ne!(before, picked);
        assert_eq!(packed(first.show(read("#ff6a00"))), 0xff6a00);
        assert_eq!(packed(first.show(read("not a colour"))), 0xff6a00);
    }

    #[test]
    fn color_picker_draws_bounded_gradients_a_disc_and_two_pointer_paths_without_a_wakeup() {
        let bounds = Frame { width: 350., height: 122., ..Frame::default() };
        let geometry = ColorGeometry::new(350., 122.);
        for brightness in [0., 0.5, 1.] {
            let color = Hsv { hue: 0.5, saturation: 0.5, brightness };
            let mut scene = crate::display::Scene::default();
            draw(color, bounds, &mut scene.pen(1, 1));
            let shades: Vec<_> = scene.commands.iter().filter_map(|command| match command.step {
                Step::Shade { shell, .. } => Some(shell.frame),
                _ => None,
            }).collect();
            assert_eq!(shades, [geometry.plane, geometry.plane, geometry.bar]);
            assert_eq!(scene.stops[0], (0., [brightness, 0., 0., 1.]));
            assert_eq!(scene.stops[7], (0., [brightness, brightness, brightness, 0.]));
            assert_eq!(scene.stops[8], (1., [brightness, brightness, brightness, 1.]));
            assert_eq!(scene.stops[9..], [(0., [0.5, 1., 1., 1.]), (1., BLACK)]);
            let disc = Frame { x: 155.5, y: 21.5, width: 39., height: 39. };
            assert!(scene.commands.iter().any(|c| matches!(c.step, Step::Fill { shell, color: ink } if shell.frame == disc && ink == [brightness / 2., brightness, brightness, 1.])));
            let pointer = geometry.pointer(brightness);
            assert!(scene.commands.iter().any(|c| matches!(c.step, Step::Group { effect: Effect::Clip(shell), .. } if shell.frame == pointer)));
            assert_eq!(scene.commands.iter().filter(|c| matches!(c.step, Step::Path { frame, .. } if frame == pointer)).count(), 2);
            assert_eq!(scene.next_wake(), None);
        }
    }

    #[test]
    fn a_picker_keeps_its_color_for_text_that_is_not_a_color() {
        let mut picker = Picker::default();
        assert_eq!(packed(picker.show(read("#"))), 0xff0000);
        assert_eq!(packed(picker.show(read("#3390ec"))), 0x3390ec);
        assert_eq!(packed(picker.show(read("3390e"))), 0x3390ec);
        let hue = picker.state.color.hue;
        picker.state.color.brightness = 0.;
        assert_eq!(picker.show(read("#000000")).hue, hue);
        assert_eq!([read("#33\u{e9}0ec"), read("#+12345")], [None; 2]);
    }

    #[test]
    fn the_brightness_bar_and_knob_keep_their_white_borders_on_the_fill() {
        let mut scene = crate::display::Scene::default();
        let bounds = Frame { width: 305., height: 130., ..Frame::default() };
        draw(unpacked(0xc3e0e5), bounds, &mut scene.pen(1, 1));
        let mut widths = Vec::new();
        for pair in scene.commands.windows(2) {
            let Step::Border { shell, stroke } = pair[1].step else { continue };
            let (Step::Shade { shell: fill, .. } | Step::Fill { shell: fill, .. }) = pair[0].step else { panic!() };
            assert_eq!(fill, shell);
            assert_eq!((stroke.width, stroke.color), (1., WHITE));
            widths.push(shell.frame.width);
        }
        assert_eq!(widths, [221., 39.]);
    }

    #[test]
    fn the_knob_and_the_pointer_stand_at_the_color() {
        let mut scene = crate::display::Scene::default();
        let bounds = Frame { x: 10., y: 20., width: 350., height: 122. };
        let color = Hsv { hue: 0.5, saturation: 0.5, brightness: 1. };
        draw(color, bounds, &mut scene.pen(1, 1));
        let shadow = scene.commands.iter().find_map(|command| match command.step {
            Step::Shadow { shell, .. } => Some(shell.frame),
            _ => None,
        });
        assert_eq!(shadow, Some(Frame { x: 166.5, y: 42.5, width: 37., height: 37. }));
        let pointer = scene.commands.iter().find_map(|command| match command.step {
            Step::Path { frame, .. } => Some(frame),
            _ => None,
        });
        assert_eq!(pointer, Some(Frame { x: 46., y: 96., width: 12., height: 42. }));
    }
}
