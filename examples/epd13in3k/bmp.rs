//! Minimal reader for the uncompressed, full-screen BMP files in Waveshare's
//! `pic` folder. Ports the conversions of `GUI_BMPfile.c`.

use std::error::Error;
use std::fs;
use std::path::Path;

use rusty_waveshare_drivers::epd13in3k::protocol::{HEIGHT, WIDTH};

/// Reads a 1 bit per pixel file for `display`.
pub fn read_mono(path: &Path) -> Result<Vec<u8>, Box<dyn Error>> {
    let (rows, palette) = read_rows(path, 1)?;
    // Images are stored as palette indices, so a white first entry inverts them.
    let invert = if palette[..3] == [0xFF; 3] {
        0xFF
    } else {
        0x00
    };
    Ok(rows.into_iter().map(|byte| byte ^ invert).collect())
}

/// Reads a 4 bits per pixel file for `display_gray4`. Like the C code, this
/// ignores the palette and uses the top two bits of each index as the shade.
pub fn read_gray4(path: &Path) -> Result<Vec<u8>, Box<dyn Error>> {
    let (rows, _) = read_rows(path, 4)?;
    let shades = |byte: u8| (byte >> 4 & 0b1100) | (byte >> 2 & 0b0011);
    Ok(rows
        .chunks_exact(2)
        .map(|pair| shades(pair[0]) << 4 | shades(pair[1]))
        .collect())
}

/// Returns the pixel rows from top to bottom, and the palette.
fn read_rows(path: &Path, bits_per_pixel: u16) -> Result<(Vec<u8>, Vec<u8>), Box<dyn Error>> {
    const PALETTE_START: usize = 54;

    let file = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let u32_at = |at: usize| -> Option<u32> {
        Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?))
    };
    let supported = file.starts_with(b"BM")
        && u32_at(18) == Some(WIDTH.into())
        && u32_at(22) == Some(HEIGHT.into())
        && file.get(28..30) == Some(&bits_per_pixel.to_le_bytes())
        && u32_at(30) == Some(0);
    if !supported {
        return Err(format!(
            "{}: not an uncompressed {WIDTH}x{HEIGHT} BMP with {bits_per_pixel} bits per pixel",
            path.display()
        )
        .into());
    }

    // Rows of this width need no padding. BMP stores them bottom to top.
    let row_len = usize::from(WIDTH) * usize::from(bits_per_pixel) / 8;
    let start = u32_at(10).ok_or("truncated BMP")? as usize;
    let pixels = file
        .get(start..start + row_len * usize::from(HEIGHT))
        .ok_or("truncated BMP")?;
    let palette = file.get(PALETTE_START..start).ok_or("truncated BMP")?;
    if palette.len() < 8 {
        return Err("BMP without palette".into());
    }
    let rows = pixels.chunks_exact(row_len).rev().flatten().copied();
    Ok((rows.collect(), palette.to_vec()))
}
