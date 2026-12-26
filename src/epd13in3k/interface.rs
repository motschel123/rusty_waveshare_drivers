//! Hardware access: SPI framing, the control pins and delays.

use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{InputPin, OutputPin};
use embedded_hal::spi::SpiDevice;

use super::error::Error;
use super::protocol::{Command, bus, timing};

/// The connection to the panel. `SPI` is responsible for chip select.
#[derive(Debug)]
pub struct Interface<SPI, DC, RST, BUSY, DELAY> {
    pub spi: SPI,
    /// Low for commands, high for data.
    pub dc: DC,
    /// Active low.
    pub rst: RST,
    /// High while the controller is busy.
    pub busy: BUSY,
    pub delay: DELAY,
}

impl<SPI, DC, RST, BUSY, DELAY, P> Interface<SPI, DC, RST, BUSY, DELAY>
where
    SPI: SpiDevice,
    DC: OutputPin<Error = P>,
    RST: OutputPin<Error = P>,
    BUSY: InputPin<Error = P>,
    DELAY: DelayNs,
{
    pub(super) fn command(&mut self, command: Command) -> Result<(), Error<SPI::Error, P>> {
        self.dc.set_low().map_err(Error::Pin)?;
        self.spi.write(&[command as u8]).map_err(Error::Spi)
    }

    /// Sends data bytes in frames of [`bus::DATA_CHUNK_LEN`].
    pub(super) fn data(
        &mut self,
        bytes: impl IntoIterator<Item = u8>,
    ) -> Result<(), Error<SPI::Error, P>> {
        self.dc.set_high().map_err(Error::Pin)?;
        let mut chunk = [0; bus::DATA_CHUNK_LEN];
        let mut len = 0;
        for byte in bytes {
            chunk[len] = byte;
            len += 1;
            if len == chunk.len() {
                self.spi.write(&chunk).map_err(Error::Spi)?;
                len = 0;
            }
        }
        if len > 0 {
            self.spi.write(&chunk[..len]).map_err(Error::Spi)?;
        }
        Ok(())
    }

    pub(super) fn command_with_data(
        &mut self,
        command: Command,
        bytes: impl IntoIterator<Item = u8>,
    ) -> Result<(), Error<SPI::Error, P>> {
        self.command(command)?;
        self.data(bytes)
    }

    pub(super) fn reset(&mut self) -> Result<(), Error<SPI::Error, P>> {
        self.rst.set_high().map_err(Error::Pin)?;
        self.delay_ms(timing::RESET_SETUP_MS);
        self.rst.set_low().map_err(Error::Pin)?;
        self.delay_ms(timing::RESET_PULSE_MS);
        self.rst.set_high().map_err(Error::Pin)?;
        self.delay_ms(timing::RESET_RECOVERY_MS);
        Ok(())
    }

    /// Blocks until the controller is idle, or forever if there is no timeout.
    pub(super) fn wait_until_idle(
        &mut self,
        timeout_ms: Option<u32>,
    ) -> Result<(), Error<SPI::Error, P>> {
        let mut waited_ms: u32 = 0;
        while self.busy.is_high().map_err(Error::Pin)? {
            if timeout_ms.is_some_and(|timeout| waited_ms >= timeout) {
                return Err(Error::BusyTimeout);
            }
            self.delay_ms(timing::BUSY_POLL_MS);
            waited_ms = waited_ms.saturating_add(timing::BUSY_POLL_MS);
        }
        self.delay_ms(timing::BUSY_RELEASE_MS);
        Ok(())
    }

    pub(super) fn delay_ms(&mut self, ms: u32) {
        self.delay.delay_ms(ms);
    }
}
