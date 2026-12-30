#![forbid(unsafe_code)]

mod alone;
mod borders;
mod gradients;
#[path = "../desktop_input/mod.rs"]
pub mod desktop_input;
#[path = "../desktop_controls/picture.rs"]
mod picture;
#[path = "../desktop_controls/pointer.rs"]
mod pointer;
mod scaled;
mod shapes;
mod turned;
