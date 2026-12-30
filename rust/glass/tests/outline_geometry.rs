#![forbid(unsafe_code)]

use Step::{Close, Cubic, Line, Move, Quad};
use loom_glass::{Point, Rect, outline, sdf::Step};

struct SplitMix64(u64);
impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn index(&mut self, bound: u64) -> usize {
        (self.next() % bound) as usize
    }
    fn number(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * ((self.next() >> 11) as f64 / 9007199254740992.0)
    }
    fn point(&mut self) -> Point {
        Point::new(
            self.number(-20., 80.) as f32 as f64,
            self.number(-20., 80.) as f32 as f64,
        )
    }
    fn path(&mut self) -> Vec<Step> {
        (0..1 + self.index(18))
            .map(|_| match self.index(10) {
                0..=1 => Move(self.point()),
                2..=4 => Line(self.point()),
                5..=6 => Quad(self.point(), self.point()),
                7..=8 => Cubic(self.point(), self.point(), self.point()),
                _ => Close,
            })
            .collect()
    }
}

fn flatten(steps: &[Step], pieces: usize) -> Vec<Vec<Point>> {
    let mut rings = Vec::new();
    let mut ring = Vec::new();
    let mut last = Point::default();
    let mut start = last;
    for &step in steps.iter().chain([Close].iter()) {
        if matches!(step, Move(_) | Close) {
            if ring.len() > 1 {
                rings.push(std::mem::take(&mut ring));
            }
            ring.clear();
            if let Move(p) = step {
                start = p;
                ring.push(p);
            }
            last = start;
            continue;
        }
        if ring.is_empty() {
            ring.push(last);
        }
        match step {
            Line(p) => ring.push(p),
            Quad(a, b) => {
                for i in 1..=pieces {
                    let t = i as f64 / pieces as f64;
                    let u = 1. - t;
                    let value = |p, x, y| u * u * p + 2. * u * t * x + t * t * y;
                    ring.push(Point::new(value(last.x, a.x, b.x), value(last.y, a.y, b.y)));
                }
            }
            Cubic(a, b, c) => {
                for i in 1..=pieces {
                    let t = i as f64 / pieces as f64;
                    let u = 1. - t;
                    let value = |p, x, y, z| {
                        u * u * u * p + 3. * u * u * t * x + 3. * u * t * t * y + t * t * t * z
                    };
                    ring.push(Point::new(
                        value(last.x, a.x, b.x, c.x),
                        value(last.y, a.y, b.y, c.y),
                    ));
                }
            }
            _ => unreachable!(),
        }
        last = *ring.last().unwrap();
    }
    rings
}

fn reference_bounds(path: &[Step]) -> Option<Rect> {
    let mut points = flatten(path, 256).into_iter().flatten();
    let mut low = points.next()?;
    let mut high = low;
    for p in points {
        low.x = low.x.min(p.x);
        low.y = low.y.min(p.y);
        high.x = high.x.max(p.x);
        high.y = high.y.max(p.y);
    }
    Some(Rect::new(low.x, low.y, high.x - low.x, high.y - low.y))
}

fn reference_fit(path: &[Step], rect: Rect) -> Option<(Vec<Step>, Rect)> {
    let b = reference_bounds(path)?;
    if b.width <= 0. || b.height <= 0. || rect.width <= 0. || rect.height <= 0. {
        return None;
    }
    let k = (rect.width / b.width).min(rect.height / b.height);
    let dx = rect.x + (rect.width - b.width * k) / 2. - b.x * k;
    let dy = rect.y + (rect.height - b.height * k) / 2. - b.y * k;
    let p = |a: Point| Point::new(a.x * k + dx, a.y * k + dy);
    let steps = path
        .iter()
        .map(|&s| match s {
            Move(a) => Move(p(a)),
            Line(a) => Line(p(a)),
            Quad(a, b) => Quad(p(a), p(b)),
            Cubic(a, b, c) => Cubic(p(a), p(b), p(c)),
            Close => Close,
        })
        .collect();
    Some((
        steps,
        Rect::new(b.x * k + dx, b.y * k + dy, b.width * k, b.height * k),
    ))
}

fn reference_coverage(rings: &[Vec<Point>], rect: Rect, scale: f64, w: usize, h: usize) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(w * h);
    for j in 0..h {
        let mut row = vec![0.0; w];
        for s in 0..4 {
            let y = rect.y + rect.height - (j as f64 + (s as f64 + 0.5) / 4.) / scale;
            let mut crossings = Vec::new();
            for ring in rings {
                for (i, a) in ring.iter().enumerate() {
                    let b = ring[(i + 1) % ring.len()];
                    if (a.y <= y) != (b.y <= y) {
                        crossings.push((
                            (a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x) - rect.x) * scale,
                            if b.y > a.y { 1 } else { -1 },
                        ));
                    }
                }
            }
            crossings.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            let mut winding = 0;
            for pair in crossings.windows(2) {
                winding += pair[0].1;
                if winding == 0 {
                    continue;
                }
                let from = pair[0].0.max(0.);
                let to = pair[1].0.min(w as f64);
                if to > from {
                    for (i, area) in row
                        .iter_mut()
                        .enumerate()
                        .take(to.ceil() as usize)
                        .skip(from as usize)
                    {
                        *area += ((i + 1) as f64).min(to) - (i as f64).max(from);
                    }
                }
            }
        }
        pixels.extend(row.into_iter().map(|area| (area * 255. / 4.).round() as u8));
    }
    pixels
}

fn square() -> Vec<Point> {
    [(1., 1.), (3., 1.), (3., 3.), (1., 3.)]
        .map(|(x, y)| Point::new(x, y))
        .to_vec()
}

#[test]
fn coverage_fills_square() {
    assert_eq!(
        outline::coverage(&[square()], Rect::new(0., 0., 4., 4.), 1., 4, 4).unwrap(),
        [0, 0, 0, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 0, 0, 0]
    );
}

#[test]
fn edge_cases_and_non_finite_parity() {
    let base = Rect::new(0., 0., 4., 4.);
    for (w, h) in [(0, 4), (4, 0), (4097, 4), (4, 4097)] {
        assert!(outline::coverage(&[square()], base, 1., w, h).is_none());
    }
    for rings in [
        vec![],
        vec![vec![Point::new(1., 1.)]],
        vec![vec![Point::new(0., 2.), Point::new(4., 2.)]],
    ] {
        assert_eq!(outline::coverage(&rings, base, 1., 4, 4).unwrap(), [0; 16]);
    }
    let nan = f64::NAN;
    let inf = f64::INFINITY;
    let big = 1e120;
    let points = |pairs: [(f64, f64); 4]| pairs.map(|(x, y)| Point::new(x, y)).to_vec();
    for (ring, rect, scale) in [
        (points([(nan, 0.), (3., 0.), (3., 3.), (0., 3.)]), base, 1.),
        (points([(0., nan), (3., 0.), (3., 3.), (0., 3.)]), base, 1.),
        (
            points([(0., -inf), (3., 0.), (3., inf), (0., 3.)]),
            base,
            1.,
        ),
        (
            points([(big, 0.), (big + 2., 0.), (big + 2., 4.), (big, 4.)]),
            Rect { x: big, ..base },
            1.,
        ),
        (square(), base, 0.),
        (square(), base, -1.),
        (square(), base, nan),
        (square(), base, inf),
        (square(), Rect { x: nan, ..base }, 1.),
        (square(), Rect { y: inf, ..base }, 1.),
    ] {
        let rings = [ring];
        assert_eq!(
            outline::coverage(&rings, rect, scale, 8, 8).unwrap(),
            reference_coverage(&rings, rect, scale, 8, 8)
        );
    }
    let standalone = [
        Move(Point::new(10., 10.)),
        Close,
        Move(Point::new(20., 20.)),
    ];
    assert!(outline::bounds(&standalone).is_none());
    assert_eq!(
        outline::outline(&standalone, Rect::default(), base, Point::default(), 1.)
            .coverage(4, 4)
            .unwrap(),
        [0; 16]
    );
    assert!(outline::bounds(&[]).is_none());
}

#[test]
fn randomized_parity_against_reference() {
    let mut rng = SplitMix64(0x1234_5678_9abc_def0);
    for seed in 0..250 {
        let path = rng.path();
        assert_eq!(
            outline::bounds(&path),
            reference_bounds(&path),
            "bounds {seed}"
        );
        let rect = Rect::new(
            rng.number(-10., 20.),
            rng.number(-10., 20.),
            rng.number(1., 64.),
            rng.number(1., 64.),
        );
        let fit = outline::fit(&path, rect, None);
        let expected = reference_fit(&path, rect);
        assert_eq!(
            fit.as_ref().map(|f| &f.steps),
            expected.as_ref().map(|f| &f.0),
            "fit steps {seed}"
        );
        assert_eq!(
            fit.as_ref().map(|f| f.bounds),
            expected.map(|f| f.1),
            "fit box {seed}"
        );
        if let Some(f) = fit {
            let origin = Point::new(rng.number(-12., 12.), rng.number(-12., 12.));
            let scale = [0.5, 1., 1.5, 2.][rng.index(4)];
            let w = 1 + rng.index(24);
            let h = 1 + rng.index(24);
            let view = Rect::new(
                rect.x - rng.number(-5., 5.),
                rect.y - rng.number(-5., 5.),
                w as f64 / scale,
                h as f64 / scale,
            );
            let shape = outline::outline(&f.steps, f.bounds, view, origin, scale);
            let rings = flatten(&f.steps, 24);
            let pixels = reference_coverage(&rings, view, scale, w, h);
            assert_eq!(shape.coverage(w, h).unwrap(), pixels, "coverage {seed}");
            assert_eq!(
                outline::coverage(&rings, view, scale, w, h).unwrap(),
                pixels,
                "ring coverage {seed}"
            );
        }
    }
}

#[test]
fn every_verb_has_tight_bounds() {
    let p = Point::new;
    let path = [
        Move(p(0., 0.)),
        Line(p(8., 0.)),
        Quad(p(8., 4.), p(8., 8.)),
        Cubic(p(4., 8.), p(2., 8.), p(0., 8.)),
        Close,
    ];
    assert_eq!(outline::bounds(&path), Some(Rect::new(0., 0., 8., 8.)));
    assert_eq!(
        outline::bounds(&[Move(p(0., 0.)), Line(p(2., 2.))]),
        Some(Rect::new(0., 0., 2., 2.))
    );
}
