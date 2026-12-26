//! Shows any image on the 13.3inch e-Paper HAT (K).
//!
//! ```no_run
//! use epaper::{Options, Picture};
//!
//! let picture = Picture::open("photo.jpg", &Options::default())?;
//! epaper::show(&picture)?; // on a Raspberry Pi
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! [`Panel`] is for several pictures in a row, with partial refreshes.
//!
//! [`ffi`] has the same functions for other programming languages.

mod display;
pub mod dither;
pub mod ffi;
mod picture;
mod screen;

pub use display::{Panel, clear, show};
pub use picture::{Colors, Fit, Options, Picture, Rotation};

/// The panel's width in pixels.
pub const WIDTH: u32 = rusty_waveshare_drivers::epd13in3k::protocol::WIDTH as u32;
/// The panel's height in pixels.
pub const HEIGHT: u32 = rusty_waveshare_drivers::epd13in3k::protocol::HEIGHT as u32;
