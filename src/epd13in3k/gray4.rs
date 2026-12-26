//! Conversion of 2 bits per pixel images into the two RAM planes.
//!
//! Input pixels are packed four to a byte, leftmost pixel in the top bits:
//! `00` black, `01` dark gray, `10` light gray, `11` white. The panel's gray
//! waveform expects both bits inverted.

/// Which bit of each pixel goes into a plane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PixelBit {
    Low,
    High,
}

/// Extracts one inverted bit plane, eight pixels per byte.
pub(super) fn plane(image: &[u8], bit: PixelBit) -> impl Iterator<Item = u8> + '_ {
    image
        .chunks_exact(2)
        .map(move |pair| !(extract(pair[0], bit) << 4 | extract(pair[1], bit)))
}

/// Collects the chosen bit of four packed pixels into the low nibble.
fn extract(pixels: u8, bit: PixelBit) -> u8 {
    let bits = match bit {
        PixelBit::Low => pixels,
        PixelBit::High => pixels >> 1,
    };
    (bits >> 3 & 0b1000) | (bits >> 2 & 0b0100) | (bits >> 1 & 0b0010) | (bits & 0b0001)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_shades_into_inverted_planes() {
        // black, dark gray, light gray, white, then the same reversed
        let image = [0b00_01_10_11, 0b11_10_01_00];
        assert!(plane(&image, PixelBit::Low).eq([0b1010_0101]));
        assert!(plane(&image, PixelBit::High).eq([0b1100_0011]));
    }
}
