//! Real Wall: the reactive ASCII ring, ringed planet and eye behind Lilith's canvas.
//!
//! Lilith links this as a static library and calls it from its frame handler; there is no process,
//! thread or clock in here (docs/REAL_WALL.md).

mod eye;
pub mod ffi;
mod gl;
pub mod glyphs;
pub mod ink;
mod life;
pub mod math;
pub mod motion;
pub mod plan;
pub mod scene;
pub mod stars;
pub mod wall;
