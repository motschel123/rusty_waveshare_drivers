//! The test chart, and measurements of its patches in a photo.
//!
//! From top to bottom: solid levels, dithered grays, a ramp, and fine patterns.

use image::{GrayImage, Luma};
use rusty_waveshare_drivers::epd13in3k::protocol::{HEIGHT, WIDTH};
use serde::Serialize;

use epaper::dither::Shade;

const SOLID_BOTTOM: u32 = 200;
const DITHERED_BOTTOM: u32 = 400;
const RAMP_BOTTOM: u32 = 540;
const DITHERED: [u8; 8] = [0, 36, 73, 109, 146, 182, 219, 255];

/// Draws the chart in full grayscale. `shades` are those of the display mode.
pub fn draw(shades: &[Shade]) -> GrayImage {
    let width = u32::from(WIDTH);
    GrayImage::from_fn(width, HEIGHT.into(), |x, y| {
        let value = if y < SOLID_BOTTOM {
            shades[x as usize * shades.len() / width as usize].value
        } else if y < DITHERED_BOTTOM {
            DITHERED[x as usize * DITHERED.len() / width as usize]
        } else if y < RAMP_BOTTOM {
            (x * 255 / (width - 1)) as u8
        } else {
            // Vertical lines, horizontal lines and checkerboards, each with
            // a size of 1, 2 and 4 pixels
            let size = 1 << (x / 107 % 3);
            let (column, row) = (x / size, y / size);
            let white = match x / 321 {
                0 => column % 2,
                1 => row % 2,
                _ => (column + row) % 2,
            };
            white as u8 * 255
        };
        Luma([value])
    })
}

/// Brightness of a patch in a photo, from 0 to 255.
#[derive(Debug, Clone, Serialize)]
pub struct Patch {
    /// `solid` or `dithered`.
    pub kind: &'static str,
    /// The gray that was sent.
    pub sent: u8,
    /// Mean brightness in the photo.
    pub photo: f64,
    /// Standard deviation in the photo. Shows noise, mottling and dither dots.
    pub deviation: f64,
    /// `photo` on a scale from the solid black (0) to the solid white patch (1).
    pub relative: f64,
}

/// Measures the solid and dithered patches in a straightened photo.
pub fn measure(panel: &GrayImage, shades: &[Shade]) -> Vec<Patch> {
    let levels: Vec<u8> = shades.iter().map(|shade| shade.value).collect();
    let rows = [
        ("solid", levels.as_slice(), 0, SOLID_BOTTOM),
        ("dithered", &DITHERED, SOLID_BOTTOM, DITHERED_BOTTOM),
    ];
    let mut patches: Vec<Patch> = rows
        .into_iter()
        .flat_map(|(kind, row, top, bottom)| {
            let width = u32::from(WIDTH) / row.len() as u32;
            row.iter().enumerate().map(move |(i, &sent)| {
                let left = i as u32 * width;
                let (photo, deviation) = statistics(panel, (left, top), (width, bottom - top));
                Patch {
                    kind,
                    sent,
                    photo,
                    deviation,
                    relative: 0.0,
                }
            })
        })
        .collect();

    let black = patches[0].photo;
    let white = patches[levels.len() - 1].photo;
    let range = (white - black).max(1.0);
    for patch in &mut patches {
        patch.relative = (patch.photo - black) / range;
    }
    patches
}

/// Mean and standard deviation of the central part of a rectangle.
fn statistics(
    image: &GrayImage,
    (left, top): (u32, u32),
    (width, height): (u32, u32),
) -> (f64, f64) {
    let values = || {
        let columns = left + width / 5..left + width * 4 / 5;
        columns.flat_map(move |x| {
            (top + height / 5..top + height * 4 / 5)
                .map(move |y| f64::from(image.get_pixel(x, y).0[0]))
        })
    };
    let count = values().count() as f64;
    let mean = values().sum::<f64>() / count;
    let variance = values().map(|value| (value - mean).powi(2)).sum::<f64>() / count;
    (mean, variance.sqrt())
}
