//! Rust port of the Waveshare e-Paper C drivers.
//!
//! The panel drivers are `no_std` and only depend on the `embedded-hal` 1.0
//! traits. On Linux, the `rpi` module wires them up to a Raspberry Pi with an e-Paper HAT.
#![no_std]

pub mod epd13in3k;

#[cfg(target_os = "linux")]
pub mod rpi;
