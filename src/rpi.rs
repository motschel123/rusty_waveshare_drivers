//! Raspberry Pi wiring of the e-Paper HAT, using Linux `spidev` and GPIO
//! character devices. Replaces `DEV_Config.c` of the C code.
//!
//! The C code also toggles the chip select pin (GPIO 8) by hand. Here that is
//! left to the SPI driver of the kernel, which does so for every transfer.

extern crate std;

use core::fmt;
use std::fs;
use std::io;
use std::path::PathBuf;

use embedded_hal::digital::OutputPin;
use linux_embedded_hal::gpio_cdev::{self, Chip, LineRequestFlags};
use linux_embedded_hal::spidev::{SpiModeFlags, SpidevOptions};
use linux_embedded_hal::{CdevPin, CdevPinError, Delay, SPIError, SpidevDevice};

use crate::epd13in3k::protocol::bus;
use crate::epd13in3k::{Epd13in3k, Interface};

/// The panel driver on a Raspberry Pi.
pub type RpiEpd13in3k = Epd13in3k<SpidevDevice, CdevPin, CdevPin, CdevPin, Delay>;

/// Errors of the panel driver on a Raspberry Pi.
pub type RpiEpdError = crate::epd13in3k::Error<SPIError, CdevPinError>;

/// How the HAT is connected. Pins are BCM numbers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HatConfig {
    pub spi_device: PathBuf,
    pub spi_clock_hz: u32,
    pub gpio_chip: PathBuf,
    pub rst_pin: u32,
    pub dc_pin: u32,
    pub busy_pin: u32,
    pub pwr_pin: u32,
}

impl Default for HatConfig {
    fn default() -> Self {
        Self {
            spi_device: "/dev/spidev0.0".into(),
            spi_clock_hz: bus::SPI_CLOCK_HZ,
            gpio_chip: default_gpio_chip().into(),
            rst_pin: 17,
            dc_pin: 25,
            busy_pin: 24,
            pwr_pin: 18,
        }
    }
}

/// The header pins are on chip 4 on a Raspberry Pi 5, and on chip 0 otherwise.
fn default_gpio_chip() -> &'static str {
    let is_pi5 =
        fs::read_to_string("/proc/cpuinfo").is_ok_and(|info| info.contains("Raspberry Pi 5"));
    if is_pi5 {
        "/dev/gpiochip4"
    } else {
        "/dev/gpiochip0"
    }
}

/// A powered HAT with its panel.
pub struct Hat {
    pub epd: RpiEpd13in3k,
    pwr: CdevPin,
}

impl Hat {
    /// Opens SPI and GPIO and switches the panel power on.
    pub fn open(config: &HatConfig) -> Result<Self, HatError> {
        let mut spi = SpidevDevice::open(&config.spi_device)
            .map_err(|error| HatError::Spi(io::Error::other(error)))?;
        let options = SpidevOptions::new()
            .bits_per_word(8)
            .max_speed_hz(config.spi_clock_hz)
            .mode(SpiModeFlags::SPI_MODE_0)
            .build();
        spi.0.configure(&options).map_err(HatError::Spi)?;

        let mut chip = Chip::new(&config.gpio_chip)?;
        let interface = Interface {
            spi,
            busy: request(&mut chip, config.busy_pin, LineRequestFlags::INPUT)?,
            rst: request(&mut chip, config.rst_pin, LineRequestFlags::OUTPUT)?,
            dc: request(&mut chip, config.dc_pin, LineRequestFlags::OUTPUT)?,
            delay: Delay,
        };
        let mut pwr = request(&mut chip, config.pwr_pin, LineRequestFlags::OUTPUT)?;
        pwr.set_high()?;

        Ok(Self {
            epd: Epd13in3k::new(interface),
            pwr,
        })
    }

    /// Switches the panel power off and drives the control pins low.
    ///
    /// Put the panel to sleep and wait at least two seconds first.
    pub fn power_off(mut self) -> Result<(), HatError> {
        let mut interface = self.epd.release();
        self.pwr.set_low()?;
        interface.dc.set_low()?;
        interface.rst.set_low()?;
        Ok(())
    }
}

/// Claims a GPIO line. Outputs start low.
fn request(chip: &mut Chip, pin: u32, flags: LineRequestFlags) -> Result<CdevPin, HatError> {
    let line = chip.get_line(pin)?;
    let handle = line.request(flags, 0, "epd13in3k")?;
    Ok(CdevPin::new(handle)?)
}

/// Errors while opening or closing the HAT.
#[derive(Debug)]
pub enum HatError {
    Spi(io::Error),
    Gpio(gpio_cdev::Error),
    Pin(CdevPinError),
}

impl From<gpio_cdev::Error> for HatError {
    fn from(error: gpio_cdev::Error) -> Self {
        Self::Gpio(error)
    }
}

impl From<CdevPinError> for HatError {
    fn from(error: CdevPinError) -> Self {
        Self::Pin(error)
    }
}

impl fmt::Display for HatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Spi(error) => write!(f, "cannot open SPI (is it enabled?): {error}"),
            Self::Gpio(error) => write!(f, "cannot claim GPIO: {error}"),
            Self::Pin(error) => write!(f, "cannot drive GPIO: {error}"),
        }
    }
}

impl std::error::Error for HatError {}
