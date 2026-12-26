//! Straightens the panel in a photo.

use image::{GrayImage, Luma};

pub type Point = [f64; 2];

/// A projective mapping between two planes.
#[derive(Debug, Clone, Copy)]
pub struct Homography([f64; 8]);

impl Homography {
    /// The mapping that takes each `from` point to the `to` point at the same
    /// index. `None` if three of the points are on a line.
    pub fn between(from: [Point; 4], to: [Point; 4]) -> Option<Self> {
        let mut rows = [[0.0; 9]; 8];
        for (i, ([x, y], [u, v])) in from.into_iter().zip(to).enumerate() {
            rows[2 * i] = [x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u];
            rows[2 * i + 1] = [0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v];
        }

        // Gauss-Jordan elimination with row pivoting
        for column in 0..8 {
            let pivot = (column..8)
                .max_by(|&a, &b| rows[a][column].abs().total_cmp(&rows[b][column].abs()))?;
            rows.swap(column, pivot);
            if rows[column][column].abs() < 1e-9 {
                return None;
            }
            let pivot_row = rows[column].map(|value| value / rows[column][column]);
            for (index, row) in rows.iter_mut().enumerate() {
                if index == column {
                    *row = pivot_row;
                } else {
                    let factor = row[column];
                    for (value, pivot) in row.iter_mut().zip(pivot_row) {
                        *value -= factor * pivot;
                    }
                }
            }
        }
        Some(Self(rows.map(|row| row[8])))
    }

    pub fn map(&self, [x, y]: Point) -> Point {
        let [a, b, c, d, e, f, g, h] = self.0;
        let w = g * x + h * y + 1.0;
        [(a * x + b * y + c) / w, (d * x + e * y + f) / w]
    }
}

/// Draws a `width` x `height` image whose pixels come from `source` at the
/// positions given by `mapping`. Positions outside of it get `background`.
pub fn warp(
    source: &GrayImage,
    mapping: &Homography,
    (width, height): (u32, u32),
    background: u8,
) -> GrayImage {
    GrayImage::from_fn(width, height, |x, y| {
        let [u, v] = mapping.map([f64::from(x) + 0.5, f64::from(y) + 0.5]);
        Luma([sample(source, u - 0.5, v - 0.5).unwrap_or(background)])
    })
}

/// Bilinear interpolation. `None` outside of the image.
fn sample(image: &GrayImage, x: f64, y: f64) -> Option<u8> {
    let (max_x, max_y) = (f64::from(image.width() - 1), f64::from(image.height() - 1));
    if !(-0.5..=max_x + 0.5).contains(&x) || !(-0.5..=max_y + 0.5).contains(&y) {
        return None;
    }
    let (x, y) = (x.clamp(0.0, max_x), y.clamp(0.0, max_y));
    let (left, top) = (x.floor() as u32, y.floor() as u32);
    let (right, bottom) = ((left + 1).min(max_x as u32), (top + 1).min(max_y as u32));
    let (dx, dy) = (x.fract(), y.fract());
    let at = |x, y| f64::from(image.get_pixel(x, y).0[0]);
    let upper = at(left, top) * (1.0 - dx) + at(right, top) * dx;
    let lower = at(left, bottom) * (1.0 - dx) + at(right, bottom) * dx;
    Some((upper * (1.0 - dy) + lower * dy).round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_the_corners() {
        let from = [[0.0, 0.0], [960.0, 0.0], [960.0, 680.0], [0.0, 680.0]];
        let to = [
            [100.0, 80.0],
            [1100.0, 60.0],
            [1150.0, 700.0],
            [90.0, 690.0],
        ];
        let mapping = Homography::between(from, to).unwrap();
        for (from, [u, v]) in from.into_iter().zip(to) {
            let [x, y] = mapping.map(from);
            assert!((x - u).abs() < 1e-6 && (y - v).abs() < 1e-6);
        }
        assert!(Homography::between(from, [[0.0, 0.0]; 4]).is_none());
    }
}
