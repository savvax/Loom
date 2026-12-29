#![forbid(unsafe_code)]

const RADII: [f32; 7] = [0., 2., 4.47, 9.17, 18.44, 36.93, 73.9];

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Pass {
    params: [f32; 8],
    width: usize,
    height: usize,
    top: usize,
    bottom: usize,
}

struct Focus {
    center: f32,
    band: f32,
    blur: f32,
}

impl Focus {
    fn new(center: f32, band: f32, blur: f32) -> Self {
        Self {
            center: center.clamp(0., 1.),
            band: band.clamp(0., 0.5),
            blur: blur.clamp(0., 24.),
        }
    }

    fn enabled(&self) -> bool {
        self.blur > 0. && (self.center - self.band > 0. || self.center + self.band < 1.)
    }

    fn rows(&self, height: usize) -> (usize, usize) {
        let row = |y: f32, inset: isize| {
            (y as isize).saturating_add(inset).clamp(0, height as isize) as usize
        };
        let top = row((height as f32 * (self.center - self.band)).ceil(), 1);
        let bottom = row((height as f32 * (self.center + self.band)).floor(), -1);
        if top >= bottom {
            (height, height)
        } else {
            (top, bottom)
        }
    }
}

fn count(sigma: f32, width: usize, height: usize) -> usize {
    let mut side = width.min(height);
    let mut count = 0;
    for &radius in &RADII[1..] {
        if side < 4 || !(sigma > 0.) {
            break;
        }
        count += 1;
        if radius >= sigma {
            break;
        }
        side = side.div_ceil(2);
    }
    count
}

pub(crate) fn passes(
    [center, band, blur, scale]: [f32; 4],
    [mut width, mut height]: [usize; 2],
    out: &mut [Pass],
) -> usize {
    let focus = Focus::new(center, band, blur);
    let sigma = focus.blur * scale;
    if !focus.enabled() || !sigma.is_finite() || width.max(height) > i32::MAX as usize {
        return 0;
    }
    let count = count(sigma, width, height).min(out.len());
    for (level, pass) in out[..count].iter_mut().enumerate() {
        let (top, bottom) = focus.rows(height);
        (width, height) = (width.div_ceil(2), height.div_ceil(2));
        let noise = if level == 0 { 1. } else { 0. };
        *pass = Pass {
            params: [
                focus.center,
                focus.band,
                sigma,
                count as f32,
                level as f32,
                noise,
                0.,
                0.,
            ],
            width,
            height,
            top,
            bottom,
        };
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(focus: &Focus, y: f32) -> f32 {
        let offset = y - focus.center;
        let side = if offset < 0. {
            focus.center
        } else {
            1. - focus.center
        };
        let t = ((offset.abs() - focus.band) / (side - focus.band).max(1e-4)).clamp(0., 1.);
        t * t * (3. - 2. * t)
    }

    fn level(sigma: f32) -> f32 {
        let mut level = 0.;
        for (index, (&low, &high)) in RADII.iter().zip(&RADII[1..]).enumerate() {
            if sigma > low {
                level = index as f32
                    + ((sigma * sigma - low * low) / (high * high - low * low)).clamp(0., 1.);
            }
        }
        level
    }

    fn listed(focus: [f32; 4], size: [usize; 2]) -> Vec<Pass> {
        let mut out = [Pass::default(); 6];
        let count = passes(focus, size, &mut out);
        out[..count].to_vec()
    }

    #[test]
    fn focus_is_clamped_and_a_band_over_the_whole_height_is_off() {
        let focus = Focus::new(2., -1., 99.);
        assert_eq!((focus.center, focus.band, focus.blur), (1., 0., 24.));
        assert!(Focus::new(0.55, 0.12, 6.).enabled());
        assert!(!Focus::new(0.5, 0.1, 0.).enabled());
        assert!(!Focus::new(0.5, 0.5, 6.).enabled());
        assert!(!Focus::new(0.5, 0.5, 4.).enabled());
    }

    #[test]
    fn blur_grows_alike_on_both_sides_of_the_sharp_band() {
        let focus = Focus::new(0.625, 0.125, 8.);
        for y in [0.5, 0.55, 0.625, 0.7, 0.75] {
            assert_eq!(ramp(&focus, y), 0., "{y}");
        }
        assert_eq!((ramp(&focus, 0.), ramp(&focus, 1.)), (1., 1.));
        assert_eq!(ramp(&focus, 0.25), ramp(&focus, 0.875));
        assert_eq!(listed([0.625, 0.125, 8., 2.], [200, 100])[0].params[2], 16.);
        let mut previous = 0.;
        for step in 1..=50 {
            let up = ramp(&focus, 0.5 - 0.5 * step as f32 / 50.);
            let down = ramp(&focus, 0.75 + 0.25 * step as f32 / 50.);
            assert!(up > previous);
            assert!((up - down).abs() <= 1e-5);
            previous = up;
        }
    }

    #[test]
    fn levels_follow_the_variance_and_stop_at_a_few_pixels() {
        assert_eq!(level(0.), 0.);
        for (sigma, expected, accuracy) in [(1., 0.25, 1e-5), (2., 1., 1e-5), (4.47, 2., 1e-4)] {
            assert!((level(sigma) - expected).abs() <= accuracy, "{sigma}");
        }
        let mut previous = 0.;
        for step in 1..=280 {
            let sigma = step as f32 * 0.25;
            assert!(level(sigma) > previous);
            assert_eq!(level(sigma).ceil() as usize, count(sigma, 2200, 1400));
            previous = level(sigma);
        }
        for (sigma, expected) in [(0., 0), (1.5, 1), (12., 4), (48., 6)] {
            assert_eq!(count(sigma, 2200, 1400), expected);
        }
        assert_eq!(count(48., 16, 40), 3);
    }

    #[test]
    fn only_rows_outside_the_sharp_band_are_drawn() {
        let rows = |center, band, height| Focus::new(center, band, 6.).rows(height);
        assert_eq!(rows(0.5, 0.25, 100), (26, 74));
        assert_eq!(rows(0.25, 0.25, 100), (1, 49));
        assert_eq!(rows(0.5, 0., 10), (10, 10));
        assert_eq!(rows(0.625, 0.125, 100), (51, 74));
        assert_eq!(rows(0.1, 0.4, 100), (0, 49));
    }

    #[test]
    fn passes_list_every_level_with_its_size_rows_and_shader_numbers() {
        let pass = |level, width, height, top, bottom| Pass {
            params: [
                0.5,
                0.25,
                8.,
                3.,
                level,
                if level == 0. { 1. } else { 0. },
                0.,
                0.,
            ],
            width,
            height,
            top,
            bottom,
        };
        assert_eq!(
            listed([0.5, 0.25, 4., 2.], [101, 50]),
            [
                pass(0., 51, 25, 14, 36),
                pass(1., 26, 13, 8, 17),
                pass(2., 13, 7, 5, 8)
            ]
        );
        let most = listed([0.5, 0.1, 99., 4.], [2200, 1400]);
        assert_eq!(most.len(), 6);
        assert_eq!(most[5].params, [0.5, 0.1, 96., 6., 5., 0., 0., 0.]);
        assert_eq!((most[5].width, most[5].height), (35, 22));
        assert_eq!(listed([0.5, 0.1, 24., 2.], [4, 4]).len(), 1);
        for size in [[0, 0], [3, 900], [900, 3], [usize::MAX; 2]] {
            assert_eq!(listed([0.5, 0.1, 24., 2.], size), [], "{size:?}");
        }
        for focus in [
            [0.5, 0.1, 0., 2.],
            [0.5, 0.5, 6., 2.],
            [0.5, 0.1, 6., 0.],
            [0.5, 0.1, 6., -2.],
        ] {
            assert_eq!(listed(focus, [200, 100]), [], "{focus:?}");
        }
        for bad in [f32::NAN, f32::INFINITY] {
            assert_eq!(listed([0.5, 0.1, 6., bad], [200, 100]), []);
        }
        for index in 0..3 {
            let mut focus = [0.5, 0.1, 6., 2.];
            focus[index] = f32::NAN;
            assert_eq!(listed(focus, [200, 100]), [], "{index}");
        }
        assert_eq!(passes([0.5, 0.1, 24., 2.], [200, 100], &mut []), 0);
    }
}
