//! Driver for the 13.3inch e-Paper HAT (K): 960 x 680 pixels, black/white
//! with partial refresh, or four gray levels.
//!
//! This is a port of Waveshare's `EPD_13in3k.c` V1.0. With [`Settings::STOCK`],
//! both produce the same bus traffic, which `tests/c_parity.rs` checks, except
//! for fixes to partial refreshes. The default settings use better waveforms for
//! these and for four grays.
//!
//! - [`protocol`] holds the commands, register values, timings and SPI settings.
//! - [`waveform`] holds the look-up tables.
//! - [`Settings`] overrides some of them at runtime, for experiments.
//!
//! Black/white images use one bit per pixel (1 is white), four gray images two
//! (`00` black to `11` white). Rows go top to bottom, and the leftmost pixel is
//! in the most significant bits.
//!
//! Call the `init` function that matches the display function:
//!
//! | Init | Display |
//! |---|---|
//! | [`Epd13in3k::init`] | [`clear`](Epd13in3k::clear), [`display`](Epd13in3k::display), [`display_base`](Epd13in3k::display_base), [`fill_base`](Epd13in3k::fill_base) |
//! | [`Epd13in3k::init_partial`] | [`display_partial`](Epd13in3k::display_partial), [`set_base`](Epd13in3k::set_base) |
//! | [`Epd13in3k::init_gray4`] | [`display_gray4`](Epd13in3k::display_gray4), [`display_mono_sharp`](Epd13in3k::display_mono_sharp) |

mod error;
mod gray4;
mod interface;
pub mod protocol;
mod region;
mod settings;
pub mod waveform;

use core::iter::repeat_n;

use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{InputPin, OutputPin};
use embedded_hal::spi::SpiDevice;

pub use error::Error;
pub use interface::Interface;
pub use region::Region;
pub use settings::Settings;

use gray4::PixelBit;
use protocol::{Command, GRAY4_BUFFER_LEN, HEIGHT, MONO_BUFFER_LEN, WIDTH, timing, value};
use waveform::Waveform;

/// The panel driver.
#[derive(Debug)]
pub struct Epd13in3k<SPI, DC, RST, BUSY, DELAY> {
    interface: Interface<SPI, DC, RST, BUSY, DELAY>,
    /// Takes effect with the next `init` call.
    pub settings: Settings,
}

impl<SPI, DC, RST, BUSY, DELAY> Epd13in3k<SPI, DC, RST, BUSY, DELAY> {
    /// Creates the driver with the default settings, without touching the hardware.
    pub const fn new(interface: Interface<SPI, DC, RST, BUSY, DELAY>) -> Self {
        Self {
            interface,
            settings: Settings::DEFAULT,
        }
    }

    /// Gives the hardware back.
    pub fn release(self) -> Interface<SPI, DC, RST, BUSY, DELAY> {
        self.interface
    }
}

impl<SPI, DC, RST, BUSY, DELAY, P> Epd13in3k<SPI, DC, RST, BUSY, DELAY>
where
    SPI: SpiDevice,
    DC: OutputPin<Error = P>,
    RST: OutputPin<Error = P>,
    BUSY: InputPin<Error = P>,
    DELAY: DelayNs,
{
    /// Resets the panel and prepares it for full black/white refreshes.
    pub fn init(&mut self) -> Result<(), Error<SPI::Error, P>> {
        self.init_registers(self.settings.border_full)?;
        self.wait_until_idle()
    }

    /// Resets the panel and prepares it for four gray refreshes.
    pub fn init_gray4(&mut self) -> Result<(), Error<SPI::Error, P>> {
        self.init_registers(self.settings.border_gray4)?;
        self.load_waveform(|settings| &settings.gray4)?;
        self.wait_until_idle()
    }

    /// Resets the panel and prepares it for partial refreshes.
    ///
    /// Show a background with [`display_base`](Self::display_base) or
    /// [`fill_base`](Self::fill_base) first, or the background will be garbled.
    /// Deep sleep loses the background too.
    pub fn init_partial(&mut self) -> Result<(), Error<SPI::Error, P>> {
        let io = &mut self.interface;
        io.reset()?;
        io.delay_ms(timing::POST_RESET_MS);
        io.command_with_data(Command::BorderWaveform, [self.settings.border_partial])?;
        self.load_waveform(|settings| &settings.partial)?;

        let io = &mut self.interface;
        io.command_with_data(Command::DisplayOption, value::DISPLAY_OPTION_PARTIAL)?;
        // The C driver sets the border twice.
        io.command_with_data(Command::BorderWaveform, [self.settings.border_partial])?;
        self.update(value::update::POWER_ON)
    }

    /// Turns the whole screen white.
    pub fn clear(&mut self) -> Result<(), Error<SPI::Error, P>> {
        self.interface
            .command_with_data(Command::WriteRam1, repeat_n(value::WHITE, MONO_BUFFER_LEN))?;
        self.update(value::update::FULL)
    }

    /// Fills the screen with a repeated byte (eight pixels) and makes it the
    /// background for partial refreshes. `EPD_13IN3K_color_Base` in the C driver.
    pub fn fill_base(&mut self, pattern: u8) -> Result<(), Error<SPI::Error, P>> {
        for plane in [Command::WriteRam1, Command::WriteRam2] {
            self.interface
                .command_with_data(plane, repeat_n(pattern, MONO_BUFFER_LEN))?;
        }
        self.update(value::update::FULL)
    }

    /// Shows a full black/white image of [`MONO_BUFFER_LEN`] bytes.
    pub fn display(&mut self, image: &[u8]) -> Result<(), Error<SPI::Error, P>> {
        check_len(image, MONO_BUFFER_LEN)?;
        self.interface
            .command_with_data(Command::WriteRam1, image.iter().copied())?;
        self.update(value::update::FULL)
    }

    /// Like [`display`](Self::display), and also makes the image the
    /// background for partial refreshes.
    pub fn display_base(&mut self, image: &[u8]) -> Result<(), Error<SPI::Error, P>> {
        check_len(image, MONO_BUFFER_LEN)?;
        for plane in [Command::WriteRam1, Command::WriteRam2] {
            self.interface
                .command_with_data(plane, image.iter().copied())?;
        }
        self.update(value::update::FULL)
    }

    /// Makes a full image of [`MONO_BUFFER_LEN`] bytes the background for partial
    /// refreshes, without showing it. For images that the panel already shows, as
    /// after [`display_mono_sharp`](Self::display_mono_sharp). Needs
    /// [`init_partial`](Self::init_partial).
    pub fn set_base(&mut self, image: &[u8]) -> Result<(), Error<SPI::Error, P>> {
        check_len(image, MONO_BUFFER_LEN)?;
        self.set_window(0, 0, WIDTH - 1, HEIGHT - 1)?;
        for plane in [Command::WriteRam1, Command::WriteRam2] {
            self.set_cursor(0, 0)?;
            self.interface
                .command_with_data(plane, image.iter().copied())?;
        }
        Ok(())
    }

    /// Updates part of the screen with an image of [`Region::buffer_len`] bytes.
    ///
    /// Can be repeated for the same or other regions. The region is snapped to a
    /// horizontal grid of eight pixels. Do a full refresh now and then, as partial
    /// ones leave more ghosting.
    pub fn display_partial(
        &mut self,
        image: &[u8],
        region: Region,
    ) -> Result<(), Error<SPI::Error, P>> {
        let (start, end) = region.byte_columns().ok_or(Error::InvalidRegion)?;
        let expected = region.buffer_len().ok_or(Error::InvalidRegion)?;
        check_len(image, expected)?;

        let (x, y) = (start * 8, region.y);
        self.set_window(x, y, (end - 1) * 8, y + region.height - 1)?;
        self.set_cursor(x, y)?;
        self.interface
            .command_with_data(Command::WriteRam1, image.iter().copied())?;
        self.update(value::update::PARTIAL)?;

        // The next refresh compares with what is on the screen now. The C driver
        // lets the controller swap both planes instead, but then the new image
        // lacks this region if the next update is for another one.
        self.set_cursor(x, y)?;
        self.interface
            .command_with_data(Command::WriteRam2, image.iter().copied())
    }

    /// Shows a full four gray image of [`GRAY4_BUFFER_LEN`] bytes.
    pub fn display_gray4(&mut self, image: &[u8]) -> Result<(), Error<SPI::Error, P>> {
        check_len(image, GRAY4_BUFFER_LEN)?;
        self.interface
            .command_with_data(Command::WriteRam1, gray4::plane(image, PixelBit::Low))?;
        self.interface
            .command_with_data(Command::WriteRam2, gray4::plane(image, PixelBit::High))?;
        self.update(value::update::GRAY4)
    }

    /// Shows a full black/white image of [`MONO_BUFFER_LEN`] bytes with the four
    /// gray waveform. Needs [`init_gray4`](Self::init_gray4).
    ///
    /// Fine lines, small text and dithering come out much clearer than with
    /// [`display`](Self::display), which uses the waveform stored in the panel.
    pub fn display_mono_sharp(&mut self, image: &[u8]) -> Result<(), Error<SPI::Error, P>> {
        check_len(image, MONO_BUFFER_LEN)?;
        for plane in [Command::WriteRam1, Command::WriteRam2] {
            // This waveform expects inverted bits.
            self.interface
                .command_with_data(plane, image.iter().map(|byte| !byte))?;
        }
        self.update(value::update::GRAY4)
    }

    /// Enters deep sleep. Call one of the `init` functions to wake the panel.
    pub fn sleep(&mut self) -> Result<(), Error<SPI::Error, P>> {
        self.interface
            .command_with_data(Command::DeepSleep, [value::DEEP_SLEEP_MODE])?;
        self.interface.delay_ms(timing::SLEEP_ENTRY_MS);
        Ok(())
    }

    /// The register setup shared by full and four gray refreshes.
    fn init_registers(&mut self, border: u8) -> Result<(), Error<SPI::Error, P>> {
        let io = &mut self.interface;
        io.reset()?;
        io.delay_ms(timing::POST_RESET_MS);
        self.wait_until_idle()?;
        self.interface.command(Command::SoftwareReset)?;
        self.wait_until_idle()?;

        let io = &mut self.interface;
        io.command_with_data(Command::BoosterSoftStart, value::BOOSTER_SOFT_START)?;
        let [low, high] = (HEIGHT - 1).to_le_bytes();
        io.command_with_data(Command::DriverOutputControl, [low, high, value::GATE_SCAN])?;
        io.command_with_data(Command::DataEntryMode, [value::DATA_ENTRY_MODE])?;
        self.set_window(0, 0, WIDTH - 1, HEIGHT - 1)?;

        let io = &mut self.interface;
        io.command_with_data(Command::BorderWaveform, [border])?;
        io.command_with_data(
            Command::TemperatureSensor,
            [value::INTERNAL_TEMPERATURE_SENSOR],
        )?;
        self.set_cursor(0, 0)
    }

    fn load_waveform(
        &mut self,
        select: impl Fn(&Settings) -> &Waveform,
    ) -> Result<(), Error<SPI::Error, P>> {
        let waveform = select(&self.settings);
        let io = &mut self.interface;
        io.command_with_data(Command::WriteLut, waveform.lut_bytes())?;
        io.command_with_data(Command::GateVoltage, [waveform.gate_voltage])?;
        io.command_with_data(Command::SourceVoltage, waveform.source_voltages)?;
        io.command_with_data(Command::Vcom, [waveform.vcom])
    }

    /// Sets the RAM area to write to, with inclusive pixel coordinates.
    fn set_window(
        &mut self,
        x_start: u16,
        y_start: u16,
        x_end: u16,
        y_end: u16,
    ) -> Result<(), Error<SPI::Error, P>> {
        for (command, start, end) in [
            (Command::RamXWindow, x_start, x_end),
            (Command::RamYWindow, y_start, y_end),
        ] {
            self.interface
                .command_with_data(command, address(start).into_iter().chain(address(end)))?;
        }
        Ok(())
    }

    /// Sets the RAM position of the next write.
    fn set_cursor(&mut self, x: u16, y: u16) -> Result<(), Error<SPI::Error, P>> {
        self.interface
            .command_with_data(Command::RamXCounter, address(x))?;
        self.interface
            .command_with_data(Command::RamYCounter, address(y))
    }

    fn wait_until_idle(&mut self) -> Result<(), Error<SPI::Error, P>> {
        self.interface
            .wait_until_idle(self.settings.busy_timeout_ms)
    }

    /// Runs an update sequence (see [`value::update`]) and waits for it to end.
    fn update(&mut self, sequence: u8) -> Result<(), Error<SPI::Error, P>> {
        self.interface
            .command_with_data(Command::UpdateControl, [sequence])?;
        self.interface.command(Command::ActivateUpdate)?;
        self.wait_until_idle()
    }
}

/// Encodes a RAM address, low byte first.
fn address(position: u16) -> [u8; 2] {
    let [low, high] = position.to_le_bytes();
    [low, high & value::ADDRESS_HIGH_MASK]
}

fn check_len<S, P>(image: &[u8], expected: usize) -> Result<(), Error<S, P>> {
    if image.len() == expected {
        Ok(())
    } else {
        Err(Error::BufferSize {
            expected,
            actual: image.len(),
        })
    }
}
