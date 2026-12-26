//! Keeps track of what the panel shows, to update only what changes.
// Only used by `Panel`, which needs Linux, and by the tests.
#![cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]

use std::error::Error;

use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{InputPin, OutputPin};
use embedded_hal::spi::SpiDevice;
use rusty_waveshare_drivers::epd13in3k::protocol::{BYTES_PER_ROW, MONO_BUFFER_LEN, value};
use rusty_waveshare_drivers::epd13in3k::{Epd13in3k, Error as EpdError, Region};

use crate::picture::{Colors, Picture};

#[derive(Default)]
pub struct Screen {
    /// The packed black/white picture on the panel, if known.
    shown: Option<Vec<u8>>,
    /// The controller is set up for partial refreshes and has `shown` in its RAM.
    ready_for_updates: bool,
}

impl Screen {
    pub fn show<SPI, DC, RST, BUSY, DELAY, P>(
        &mut self,
        epd: &mut Epd13in3k<SPI, DC, RST, BUSY, DELAY>,
        picture: &Picture,
    ) -> Result<(), EpdError<SPI::Error, P>>
    where
        SPI: SpiDevice,
        DC: OutputPin<Error = P>,
        RST: OutputPin<Error = P>,
        BUSY: InputPin<Error = P>,
        DELAY: DelayNs,
    {
        // The waveform was tuned on a panel that starts out white.
        self.clear(epd)?;
        // Unknown until it worked
        self.shown = None;
        let pixels = picture.packed();
        epd.init_gray4()?;
        match picture.colors() {
            Colors::BlackWhite => {
                epd.display_mono_sharp(&pixels)?;
                self.shown = Some(pixels);
            }
            Colors::Gray4 => epd.display_gray4(&pixels)?,
        }
        Ok(())
    }

    pub fn update<SPI, DC, RST, BUSY, DELAY, P>(
        &mut self,
        epd: &mut Epd13in3k<SPI, DC, RST, BUSY, DELAY>,
        picture: &Picture,
    ) -> Result<(), Box<dyn Error>>
    where
        SPI: SpiDevice,
        SPI::Error: 'static,
        DC: OutputPin<Error = P>,
        RST: OutputPin<Error = P>,
        BUSY: InputPin<Error = P>,
        DELAY: DelayNs,
        P: std::fmt::Debug + 'static,
        EpdError<SPI::Error, P>: Error,
    {
        if picture.colors() != Colors::BlackWhite {
            return Err("partial refreshes need a black and white picture".into());
        }
        let Some(shown) = self.shown.take() else {
            return Ok(self.show(epd, picture)?);
        };
        let pixels = picture.packed();
        if let Some(region) = changed_region(&shown, &pixels) {
            // Until it worked, `shown` is empty and the next update does a full refresh.
            if !std::mem::take(&mut self.ready_for_updates) {
                epd.init_partial()?;
                epd.set_base(&shown)?;
            }
            epd.display_partial(&crop(&pixels, region), region)?;
            self.ready_for_updates = true;
        }
        self.shown = Some(pixels);
        Ok(())
    }

    pub fn clear<SPI, DC, RST, BUSY, DELAY, P>(
        &mut self,
        epd: &mut Epd13in3k<SPI, DC, RST, BUSY, DELAY>,
    ) -> Result<(), EpdError<SPI::Error, P>>
    where
        SPI: SpiDevice,
        DC: OutputPin<Error = P>,
        RST: OutputPin<Error = P>,
        BUSY: InputPin<Error = P>,
        DELAY: DelayNs,
    {
        *self = Self::default();
        epd.init()?;
        epd.clear()?;
        self.shown = Some(vec![value::WHITE; MONO_BUFFER_LEN]);
        Ok(())
    }
}

/// The smallest region, in steps of eight pixels, that covers all differences.
fn changed_region(old: &[u8], new: &[u8]) -> Option<Region> {
    let mut changed = old
        .iter()
        .zip(new)
        .enumerate()
        .filter(|(_, (old, new))| old != new)
        .map(|(i, _)| (i % BYTES_PER_ROW, i / BYTES_PER_ROW));
    let (x, y) = changed.next()?;
    let (mut left, mut right, mut bottom) = (x, x, y);
    for (x, y) in changed {
        left = left.min(x);
        right = right.max(x);
        bottom = y; // rows are in order
    }
    let width = (right - left + 1) * 8;
    Some(Region::new(
        (left * 8) as u16,
        y as u16,
        width as u16,
        (bottom - y + 1) as u16,
    ))
}

fn crop(pixels: &[u8], region: Region) -> Vec<u8> {
    let left = usize::from(region.x) / 8;
    let columns = left..left + usize::from(region.width) / 8;
    pixels
        .chunks(BYTES_PER_ROW)
        .skip(region.y.into())
        .take(region.height.into())
        .flat_map(|row| &row[columns.clone()])
        .copied()
        .collect()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::convert::Infallible;
    use std::rc::Rc;

    use embedded_hal::digital;
    use embedded_hal::spi::{self, Operation};
    use image::{Rgba, RgbaImage};
    use rusty_waveshare_drivers::epd13in3k::Interface;

    use super::*;
    use crate::{HEIGHT, Options, WIDTH};

    /// Simulates the parts of the controller that matter for partial refreshes.
    struct Controller {
        is_data: bool,
        command: u8,
        data: Vec<u8>,
        update_control: u8,
        ram: [Vec<u8>; 2],
        /// First and last column (in bytes) and row
        window: [usize; 4],
        cursor: (usize, usize),
        screen: Vec<u8>,
        full_refreshes: usize,
        partial_refreshes: usize,
        ram_writes: usize,
        broken: bool,
    }

    const FULL_WINDOW: [usize; 4] = [0, BYTES_PER_ROW - 1, 0, HEIGHT as usize - 1];

    impl Controller {
        fn receive(&mut self, byte: u8) {
            if !self.is_data {
                self.command = byte;
                self.data.clear();
                if byte == 0x20 {
                    self.refresh();
                }
                return;
            }
            self.data.push(byte);
            let word = |i: usize| usize::from(u16::from_le_bytes([self.data[i], self.data[i + 1]]));
            match (self.command, self.data.len()) {
                (0x22, _) => self.update_control = byte,
                (0x24, _) => self.write(0, byte),
                (0x26, _) => self.write(1, byte),
                (0x44, 4) => (self.window[0], self.window[1]) = (word(0) / 8, word(2) / 8),
                (0x45, 4) => (self.window[2], self.window[3]) = (word(0), word(2)),
                (0x4E, 2) => self.cursor.0 = word(0) / 8,
                (0x4F, 2) => self.cursor.1 = word(0),
                _ => {}
            }
        }

        fn write(&mut self, plane: usize, byte: u8) {
            let [left, right, top, bottom] = self.window;
            let (x, y) = self.cursor;
            self.ram[plane][y * BYTES_PER_ROW + x] = byte;
            self.ram_writes += 1;
            self.cursor = match (x == right, y == bottom) {
                (false, _) => (x + 1, y),
                (true, false) => (left, y + 1),
                (true, true) => (left, top),
            };
        }

        fn refresh(&mut self) {
            match self.update_control {
                0xF7 => {
                    self.screen = self.ram[0].clone();
                    self.full_refreshes += 1;
                }
                0xC7 => {
                    self.screen = self.ram[0].iter().map(|byte| !byte).collect();
                    self.full_refreshes += 1;
                }
                0xCF => {
                    assert!(self.ram[1] == self.screen, "wrong picture to compare with");
                    self.screen = self.ram[0].clone();
                    self.partial_refreshes += 1;
                }
                0xC0 => {}
                other => panic!("unexpected update {other:#x}"),
            }
        }

        fn reset(&mut self) {
            self.window = FULL_WINDOW;
            self.cursor = (0, 0);
        }
    }

    #[derive(Clone)]
    struct Bus(Rc<RefCell<Controller>>);
    struct Dc(Bus);

    impl spi::ErrorType for Bus {
        type Error = Infallible;
    }
    impl digital::ErrorType for Bus {
        type Error = Infallible;
    }
    impl digital::ErrorType for Dc {
        type Error = Infallible;
    }

    impl SpiDevice for Bus {
        fn transaction(&mut self, operations: &mut [Operation<'_, u8>]) -> Result<(), Infallible> {
            for operation in operations {
                if let Operation::Write(bytes) = operation {
                    bytes
                        .iter()
                        .for_each(|&byte| self.0.borrow_mut().receive(byte));
                }
            }
            Ok(())
        }
    }

    /// The reset pin
    impl OutputPin for Bus {
        fn set_low(&mut self) -> Result<(), Infallible> {
            self.0.borrow_mut().reset();
            Ok(())
        }
        fn set_high(&mut self) -> Result<(), Infallible> {
            Ok(())
        }
    }

    impl OutputPin for Dc {
        fn set_low(&mut self) -> Result<(), Infallible> {
            self.0.0.borrow_mut().is_data = false;
            Ok(())
        }
        fn set_high(&mut self) -> Result<(), Infallible> {
            self.0.0.borrow_mut().is_data = true;
            Ok(())
        }
    }

    /// The busy pin
    impl InputPin for Bus {
        fn is_high(&mut self) -> Result<bool, Infallible> {
            Ok(self.0.borrow().broken)
        }
        fn is_low(&mut self) -> Result<bool, Infallible> {
            Ok(!self.0.borrow().broken)
        }
    }

    impl DelayNs for Bus {
        fn delay_ns(&mut self, _: u32) {}
    }

    type SimulatedEpd = Epd13in3k<Bus, Dc, Bus, Bus, Bus>;

    fn setup() -> (SimulatedEpd, Rc<RefCell<Controller>>) {
        let controller = Rc::new(RefCell::new(Controller {
            is_data: false,
            command: 0,
            data: Vec::new(),
            update_control: 0,
            // Whatever was there before
            ram: [vec![0x5A; MONO_BUFFER_LEN], vec![0xA5; MONO_BUFFER_LEN]],
            window: FULL_WINDOW,
            cursor: (0, 0),
            screen: vec![0x3C; MONO_BUFFER_LEN],
            full_refreshes: 0,
            partial_refreshes: 0,
            ram_writes: 0,
            broken: false,
        }));
        let bus = Bus(controller.clone());
        let mut epd = Epd13in3k::new(Interface {
            spi: bus.clone(),
            dc: Dc(bus.clone()),
            rst: bus.clone(),
            busy: bus.clone(),
            delay: bus,
        });
        epd.settings.busy_timeout_ms = Some(100);
        (epd, controller)
    }

    /// White, with black rectangles given as X, Y, width and height.
    fn picture(colors: Colors, rectangles: &[[u32; 4]]) -> Picture {
        let pixels = RgbaImage::from_fn(WIDTH, HEIGHT, |x, y| {
            let black = rectangles.iter().any(|&[left, top, width, height]| {
                (left..left + width).contains(&x) && (top..top + height).contains(&y)
            });
            Rgba(if black { [0, 0, 0, 255] } else { [255; 4] })
        });
        let options = Options {
            colors,
            ..Options::default()
        };
        Picture::from_pixels(pixels, &options).unwrap()
    }

    fn black_white(rectangles: &[[u32; 4]]) -> Picture {
        picture(Colors::BlackWhite, rectangles)
    }

    #[test]
    fn updates_show_every_picture() {
        let (mut epd, controller) = setup();
        let mut screen = Screen::default();
        for (i, rectangles) in [
            &[[100, 100, 200, 200]][..],
            &[[100, 100, 200, 200], [501, 303, 7, 5]],
            &[[501, 303, 7, 5]],
            &[],
            &[[0, 0, 960, 680]],
            &[[959, 679, 1, 1], [0, 0, 1, 1]],
        ]
        .into_iter()
        .enumerate()
        {
            let picture = black_white(rectangles);
            screen.update(&mut epd, &picture).unwrap();
            let controller = controller.borrow();
            assert!(controller.screen == picture.packed(), "picture {i}");
            assert_eq!(controller.partial_refreshes, i);
            // White, then the first picture
            assert_eq!(controller.full_refreshes, 2);
        }
    }

    #[test]
    fn only_sends_what_changed() {
        let (mut epd, controller) = setup();
        let mut screen = Screen::default();
        screen.show(&mut epd, &black_white(&[])).unwrap();
        screen
            .update(&mut epd, &black_white(&[[16, 10, 8, 2]]))
            .unwrap();
        controller.borrow_mut().ram_writes = 0;

        let picture = black_white(&[[16, 10, 8, 2], [799, 500, 10, 20]]);
        screen.update(&mut epd, &picture).unwrap();
        // Three columns of eight pixels, once per RAM plane
        assert_eq!(controller.borrow().ram_writes, 3 * 20 * 2);
        screen.update(&mut epd, &picture).unwrap();
        assert_eq!(controller.borrow().partial_refreshes, 2);
    }

    #[test]
    fn full_refreshes_and_updates_can_alternate() {
        let (mut epd, controller) = setup();
        let mut screen = Screen::default();
        for i in 0..3 {
            let old = black_white(&[[i * 100, 50, 60, 60]]);
            screen.show(&mut epd, &old).unwrap();
            assert!(controller.borrow().screen == old.packed());
            let new = black_white(&[[i * 100, 400, 60, 60]]);
            screen.update(&mut epd, &new).unwrap();
            assert!(controller.borrow().screen == new.packed());
        }
        screen.clear(&mut epd).unwrap();
        let picture = black_white(&[[8, 8, 8, 8]]);
        screen.update(&mut epd, &picture).unwrap();
        assert!(controller.borrow().screen == picture.packed());
        assert_eq!(controller.borrow().partial_refreshes, 4);
    }

    #[test]
    fn grays_need_a_full_refresh() {
        let (mut epd, controller) = setup();
        let mut screen = Screen::default();
        let gray = picture(Colors::Gray4, &[[8, 8, 8, 8]]);
        assert!(screen.update(&mut epd, &gray).is_err());
        screen.show(&mut epd, &gray).unwrap();
        screen.update(&mut epd, &black_white(&[])).unwrap();
        assert_eq!(controller.borrow().partial_refreshes, 0);
        assert_eq!(controller.borrow().full_refreshes, 4);
    }

    #[test]
    fn recovers_from_errors_with_a_full_refresh() {
        let (mut epd, controller) = setup();
        let mut screen = Screen::default();
        screen.show(&mut epd, &black_white(&[])).unwrap();
        controller.borrow_mut().broken = true;
        let picture = black_white(&[[8, 8, 8, 8]]);
        assert!(screen.update(&mut epd, &picture).is_err());
        controller.borrow_mut().broken = false;
        let before = controller.borrow().full_refreshes;
        screen.update(&mut epd, &picture).unwrap();
        assert!(controller.borrow().screen == picture.packed());
        assert_eq!(controller.borrow().full_refreshes, before + 2);
    }
}
