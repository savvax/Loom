use crate::wave::{DiscModel, WaveModel, WaveSpec};

pub const COLOR_DURATION: f64 = 0.3;
pub const BAR_ALPHAS: [f64; 3] = [0.35, 0.55, 1.0];
pub const DISC_ALPHAS: [f64; 3] = [0.15, 0.3, 1.0];

pub fn step(seconds: f64) -> f64 {
    if seconds > 0.0 {
        crate::swift_min(0.05, seconds)
    } else {
        1.0 / 60.0
    }
}

pub fn color_progress(elapsed: f64) -> f64 {
    crate::swift_min(1.0, crate::swift_max(0.0, elapsed / COLOR_DURATION))
}

pub fn should_animate_wave(
    is_flat: bool,
    reduces_motion: impl FnOnce() -> bool,
    disc_settled: Option<bool>,
    spec_animated: bool,
    app_active: impl FnOnce() -> bool,
) -> bool {
    if is_flat || reduces_motion() {
        return false;
    }
    disc_settled.map_or_else(|| spec_animated && app_active(), |settled| !settled)
}

#[derive(Clone, Debug)]
pub struct WaveColors<Color, Shown> {
    palette: Vec<Color>,
    shown: Vec<Shown>,
    fade: Option<(Vec<Shown>, f64)>,
}

impl<Color, Shown> Default for WaveColors<Color, Shown> {
    fn default() -> Self {
        Self {
            palette: Vec::new(),
            shown: Vec::new(),
            fade: None,
        }
    }
}

impl<Color: PartialEq, Shown: Clone> WaveColors<Color, Shown> {
    pub fn palette(&self) -> &[Color] {
        &self.palette
    }

    pub fn shown(&self) -> &[Shown] {
        &self.shown
    }

    pub fn is_fading(&self) -> bool {
        self.fade.is_some()
    }

    pub fn change(&mut self, next: Vec<Color>, fades: bool) -> bool {
        if next == self.palette {
            return false;
        }
        self.palette = next;
        self.fade = (fades && !self.shown.is_empty()).then(|| (self.shown.clone(), 0.0));
        true
    }

    pub fn advance(&mut self, seconds: f64) {
        let Some((_, elapsed)) = self.fade.as_mut() else {
            return;
        };
        let next = *elapsed + seconds;
        if next >= COLOR_DURATION {
            self.fade = None;
        } else {
            *elapsed = next;
        }
    }

    pub fn show(&mut self, target: Vec<Shown>, mix: impl Fn(&Shown, &Shown, f64) -> Shown) {
        self.shown = match &self.fade {
            Some((from, elapsed)) => from
                .iter()
                .zip(&target)
                .map(|(a, b)| mix(a, b, color_progress(*elapsed)))
                .collect(),
            None => target,
        };
    }
}

#[derive(Clone, Debug, Default)]
pub struct WaveShapes {
    model: Option<WaveModel>,
    disc: Option<DiscModel>,
    heard: Option<f64>,
}

impl WaveShapes {
    pub fn model(&self) -> Option<&WaveModel> {
        self.model.as_ref()
    }

    pub fn disc(&self) -> Option<&DiscModel> {
        self.disc.as_ref()
    }

    pub fn configure(&mut self, next: &WaveSpec, previous: &WaveSpec) -> bool {
        let restarts =
            self.model.is_none() || next.seed != previous.seed || next.crests != previous.crests;
        if restarts {
            self.model = Some(WaveModel::new(next.crests, next.seed));
            self.heard = None;
        }
        if next.disc.is_none() {
            self.disc = None;
        } else if self.disc.is_none() || restarts {
            self.disc = Some(DiscModel::new(next.seed));
        }
        if let Some(disc) = &mut self.disc {
            disc.set_active(next.animated);
        }
        restarts
    }

    pub fn hears(&mut self, level: f64) -> bool {
        if Some(level) == self.heard {
            return false;
        }
        self.heard = Some(level);
        true
    }

    pub fn set_level(&mut self, level: f64, spec: &WaveSpec) {
        let share = level / spec.max_level;
        if let Some(model) = &mut self.model {
            model.set_level(share);
        }
        if let Some(disc) = &mut self.disc {
            disc.set_level(share);
        }
    }

    pub fn advance(&mut self, seconds: f64) {
        match (&mut self.disc, &mut self.model) {
            (Some(disc), _) => disc.advance(seconds),
            (None, Some(model)) => model.advance(seconds),
            (None, None) => {}
        }
    }

    pub fn parameters(&self, width: f64, spec: &WaveSpec) -> Option<Vec<f32>> {
        match (&self.disc, spec.disc) {
            (Some(disc), Some(side)) => Some(disc.parameters(side, spec.flat)),
            _ => self
                .model
                .as_ref()
                .map(|model| model.parameters(width, spec)),
        }
    }
}

#[cfg(test)]
mod color_tests {
    use super::*;

    fn mix(from: &f64, to: &f64, share: f64) -> f64 {
        from + (to - from) * share
    }

    fn colors(first: f64) -> WaveColors<f64, f64> {
        let mut colors = WaveColors::default();
        assert!(colors.change(vec![first], true));
        assert!(!colors.is_fading(), "the first colours are there at once");
        colors.show(vec![first], mix);
        colors
    }

    #[test]
    fn other_colors_fade_over_300_milliseconds_from_what_is_shown() {
        let near = |wave: &WaveColors<f64, f64>, expected: f64| {
            assert!(
                (wave.shown()[0] - expected).abs() <= 1e-9,
                "{:?} {expected}",
                wave.shown()
            );
        };
        let mut wave = colors(0.0);
        assert!(!wave.change(vec![0.0], true));
        assert!(!wave.is_fading());
        assert!(wave.change(vec![1.0], true));
        for step in 0..3 {
            wave.show(vec![1.0], mix);
            near(&wave, f64::from(step) / 6.0);
            wave.advance(0.05);
        }
        wave.show(vec![1.0], mix);
        near(&wave, 0.5);
        assert!(wave.change(vec![3.0], true));
        wave.show(vec![3.0], mix);
        near(&wave, 0.5);
        wave.advance(0.15);
        wave.show(vec![3.0], mix);
        near(&wave, 1.75);
        wave.advance(0.14);
        assert!(wave.is_fading());
        wave.advance(0.02);
        assert!(!wave.is_fading());
        wave.show(vec![3.0], mix);
        assert_eq!(wave.shown(), [3.0]);
    }

    #[test]
    fn a_change_without_a_fade_is_there_at_once_and_ends_the_fade_before() {
        let mut wave = colors(0.0);
        assert!(wave.change(vec![1.0], true));
        assert!(wave.change(vec![2.0], false));
        assert!(!wave.is_fading());
        wave.show(vec![2.0], mix);
        assert_eq!(wave.shown(), [2.0]);
    }
}
