#![forbid(unsafe_code)]

pub mod display;
mod pacer;
mod policy;
mod registry;
mod residual;
mod stroke;
mod swift;
mod timeline;
mod timing;
mod track;

pub use pacer::{FramePacer, Reason};
pub use policy::{
    RateMode, RatePreference, clamped_bench_rate, clamped_frame_period, clamped_requested_fps, desired_timer_rate, divisor,
    paced_rate, should_pace, top_rate,
};
pub use registry::{Due, FrameClockRegistry, Subscriber};
pub use residual::{ResidualMotion, remaining, spring as residual_spring};
pub use stroke::{Easing, Segment, StrokeKeyframes};
pub use timing::{Kind, Preset, Timing, bezier, snapping_bezier};
pub use track::{Curve, Key, ScalarTrack, Values};
pub use timeline::{Change, FiniteTrack, Completion, Frames, Keyframe, LayerId, LayerState, Output, Property, Timeline, Update};
