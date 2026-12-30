#![forbid(unsafe_code)]
#![allow(non_snake_case)]
use loom_motion::directional_slide::DirectionalSlide;
use loom_motion::{Point, Size};

const SIZE: Size = Size { width: 80., height: 30. };

#[test]
fn testASlideCoversItsOwnSideOrTheGivenDistance() {
    let offset = |name, distance, flipped| DirectionalSlide::named(name).unwrap().offset(distance, SIZE, flipped);
    assert_eq!(offset("slideRight", None, true), Point { x: 80., y: 0. });
    assert_eq!(offset("slideBottom", None, true), Point { x: 0., y: 30. });
    assert_eq!(offset("slideBottom", Some(12.), false), Point { x: 0., y: -12. });
    assert_eq!(offset("slideLeftFade", Some(-5.), true).x, 0.);
    assert!(DirectionalSlide::named("slideTopFade").unwrap().fades);
    assert!(DirectionalSlide::named("slideFade").is_none());
    assert!(DirectionalSlide::named("Fade").is_none());
}

#[test]
fn slide_distance_is_bounded_before_applying_direction() {
    let slide = DirectionalSlide::named("slideTopFade").unwrap();
    for (distance, length) in
        [(f64::MAX, 100_000.0_f64), (f64::INFINITY, 100_000.), (f64::NEG_INFINITY, 0.), (f64::NAN, 0.)]
    {
        let offset = slide.offset(Some(distance), SIZE, true);
        assert_eq!(offset.y.to_bits(), (-length).to_bits());
    }
}
