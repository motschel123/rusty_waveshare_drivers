//! Screen regions for partial refresh.

use super::protocol::{HEIGHT, WIDTH};

/// A rectangle in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

impl Region {
    pub const fn new(x: u16, y: u16, width: u16, height: u16) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Bytes an image for this region needs, or `None` if the region is empty
    /// or doesn't fit on the panel.
    pub fn buffer_len(&self) -> Option<usize> {
        self.byte_columns()
            .map(|(start, end)| usize::from(end - start) * usize::from(self.height))
    }

    /// The half-open range of RAM byte columns covered by this region.
    ///
    /// RAM is addressed in groups of eight pixels, so the C driver snaps the
    /// region to that grid. If the width is a multiple of eight, or if the
    /// offsets of both edges add up to eight with the larger one on the left,
    /// both edges move left. Otherwise the region grows to cover all its pixels.
    pub(super) fn byte_columns(&self) -> Option<(u16, u16)> {
        let end_x = self.x.checked_add(self.width).filter(|&end| end <= WIDTH)?;
        self.y
            .checked_add(self.height)
            .filter(|&end| end <= HEIGHT)?;
        if self.width == 0 || self.height == 0 {
            return None;
        }

        let (start_offset, end_offset) = (self.x % 8, end_x % 8);
        let shift_left = self.width.is_multiple_of(8)
            || (start_offset + end_offset == 8 && start_offset > end_offset);
        let end = if shift_left {
            end_x / 8
        } else {
            end_x.div_ceil(8)
        };
        Some((self.x / 8, end))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty_and_out_of_bounds_regions() {
        assert_eq!(Region::new(0, 0, WIDTH, HEIGHT).buffer_len(), Some(81_600));
        assert_eq!(Region::new(0, 0, 0, 10).buffer_len(), None);
        assert_eq!(Region::new(0, 0, 10, 0).buffer_len(), None);
        assert_eq!(Region::new(1, 0, WIDTH, 1).buffer_len(), None);
        assert_eq!(Region::new(0, 1, 8, HEIGHT).buffer_len(), None);
        assert_eq!(Region::new(u16::MAX, 0, 8, 1).buffer_len(), None);
    }
}
