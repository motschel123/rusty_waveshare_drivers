//! Reduces grayscale images to the shades and pixel formats of the panel.

use image::{GrayImage, ImageBuffer, Luma};

/// A shade the panel can show.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shade {
    /// Pixel value in a grayscale image.
    pub value: u8,
    /// Reflected light, from 0 for black to 1 for white.
    pub reflectance: f64,
}

const BLACK: Shade = Shade {
    value: 0,
    reflectance: 0.0,
};
const WHITE: Shade = Shade {
    value: 255,
    reflectance: 1.0,
};

pub const MONO: &[Shade] = &[BLACK, WHITE];
/// The grays were measured with the driver's default waveform, see `tuning/log.md`.
pub const GRAY4: &[Shade] = &[
    BLACK,
    Shade {
        value: 85,
        reflectance: 0.17,
    },
    Shade {
        value: 170,
        reflectance: 0.44,
    },
    WHITE,
];

/// Absolute reflectance of black and white, from the panel's datasheet.
const PANEL_RANGE: (f64, f64) = (0.018, 0.366);

/// A grayscale image of target reflectances, see [`reflectance`].
pub type Targets = ImageBuffer<Luma<f32>, Vec<f32>>;

/// The reflectances that an image with 8 bits per pixel asks for.
pub fn targets(image: &GrayImage, shades: &[Shade]) -> Targets {
    let table: Vec<f32> = (0..=255)
        .map(|value| reflectance(f64::from(value), shades) as f32)
        .collect();
    Targets::from_fn(image.width(), image.height(), |x, y| {
        Luma([table[usize::from(image.get_pixel(x, y).0[0])]])
    })
}

/// Replaces every pixel by the nearest shade. With `diffuse`, the rounding
/// errors are spread to the neighbors: Floyd-Steinberg dithering, with every
/// other row from right to left, as this avoids visible patterns.
///
/// The eye averages the light of neighboring pixels, not their pixel values, so
/// this works on reflectances. Otherwise, midtones would come out too bright.
pub fn quantize(targets: &Targets, shades: &[Shade], diffuse: bool) -> GrayImage {
    let (width, height) = targets.dimensions();
    let mut result = GrayImage::new(width, height);
    // Errors carried to the current and the next row, with a margin on each side
    let mut errors = vec![0.0; width as usize + 2];
    let mut next_errors = vec![0.0; width as usize + 2];

    for y in 0..height {
        let backwards = y % 2 == 1;
        for step in 0..width {
            let x = if backwards { width - 1 - step } else { step };
            let i = x as usize + 1;
            let wanted = f64::from(targets.get_pixel(x, y).0[0]) + errors[i];
            let shade = nearest(shades, wanted);
            result.put_pixel(x, y, Luma([shade.value]));
            if diffuse {
                let error = (wanted - shade.reflectance) / 16.0;
                let (ahead, behind) = if backwards {
                    (i - 1, i + 1)
                } else {
                    (i + 1, i - 1)
                };
                errors[ahead] += error * 7.0;
                next_errors[behind] += error * 3.0;
                next_errors[i] += error * 5.0;
                next_errors[ahead] += error;
            }
        }
        std::mem::swap(&mut errors, &mut next_errors);
        next_errors.fill(0.0);
    }
    result
}

/// The reflectance for a lightness from 0 (black) to 255 (white). The values of
/// the shades map to exactly theirs, and the lightness on the panel changes
/// evenly in between. This fits all tones of an image into the panel's range.
pub fn reflectance(value: f64, shades: &[Shade]) -> f64 {
    let Some(upper) = shades
        .iter()
        .position(|shade| f64::from(shade.value) >= value)
    else {
        return 1.0;
    };
    let above = shades[upper];
    if upper == 0 || f64::from(above.value) == value {
        return above.reflectance;
    }
    let below = shades[upper - 1];
    let position = (value - f64::from(below.value)) / f64::from(above.value - below.value);
    let (dark, light) = (lightness(below.reflectance), lightness(above.reflectance));
    from_lightness(dark + (light - dark) * position)
}

/// Perceived lightness (CIE L*) of a panel reflectance.
fn lightness(reflectance: f64) -> f64 {
    let (black, white) = PANEL_RANGE;
    116.0 * (black + reflectance * (white - black)).cbrt() - 16.0
}

/// The inverse of [`lightness`].
fn from_lightness(lightness: f64) -> f64 {
    let (black, white) = PANEL_RANGE;
    (((lightness + 16.0) / 116.0).powi(3) - black) / (white - black)
}

fn nearest(shades: &[Shade], reflectance: f64) -> Shade {
    let distance = |shade: &Shade| (shade.reflectance - reflectance).abs();
    shades
        .iter()
        .copied()
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))
        .unwrap_or(BLACK)
}

/// Packs a quantized image, with the leftmost pixel in the top bits. The width
/// must be a multiple of 8.
pub fn pack(image: &GrayImage, bits_per_pixel: u32) -> Vec<u8> {
    image
        .as_raw()
        .chunks_exact(8 / bits_per_pixel as usize)
        .map(|pixels| {
            pixels.iter().fold(0, |byte, pixel| {
                byte << bits_per_pixel | pixel >> (8 - bits_per_pixel)
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_both_formats() {
        let mono = GrayImage::from_raw(8, 1, vec![255, 0, 0, 0, 0, 0, 255, 255]).unwrap();
        assert_eq!(pack(&mono, 1), [0b1000_0011]);
        let gray = GrayImage::from_raw(8, 1, vec![0, 85, 170, 255, 255, 170, 85, 0]).unwrap();
        assert_eq!(pack(&gray, 2), [0b00_01_10_11, 0b11_10_01_00]);
    }

    #[test]
    fn dithering_reflects_the_right_amount_of_light() {
        let image = GrayImage::from_pixel(160, 160, Luma([100]));
        for shades in [MONO, GRAY4] {
            let result = quantize(&targets(&image, shades), shades, true);
            let light: f64 = result
                .iter()
                .map(|&value| reflectance(f64::from(value), shades))
                .sum();
            let (average, target) = (light / (160.0 * 160.0), reflectance(100.0, shades));
            assert!((average - target).abs() < 0.01, "{average}, not {target}");
        }
    }

    #[test]
    fn shades_stay_solid() {
        for shade in GRAY4 {
            let image = GrayImage::from_pixel(80, 80, Luma([shade.value]));
            assert!(quantize(&targets(&image, GRAY4), GRAY4, true) == image);
        }
    }
}
