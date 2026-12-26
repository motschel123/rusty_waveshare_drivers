//! Every tunable constant of the communication protocol, except the waveform
//! tables, which live in [`super::waveform`].
//!
//! Unless noted, the values are those of Waveshare's `EPD_13in3k.c` V1.0. The driver itself
//! contains no magic numbers, so experiments only need to touch this file.

/// Panel width in pixels (RAM X direction).
pub const WIDTH: u16 = 960;
/// Panel height in pixels (RAM Y direction).
pub const HEIGHT: u16 = 680;

/// Bytes per row in a 1 bit per pixel plane.
pub const BYTES_PER_ROW: usize = WIDTH as usize / 8;
/// Size of a full 1 bit per pixel image.
pub const MONO_BUFFER_LEN: usize = BYTES_PER_ROW * HEIGHT as usize;
/// Size of a full 2 bits per pixel image.
pub const GRAY4_BUFFER_LEN: usize = MONO_BUFFER_LEN * 2;

/// SPI transfer settings. The bus runs in mode 0, most significant bit first.
pub mod bus {
    /// SPI clock used by the `rpi` module.
    pub const SPI_CLOCK_HZ: u32 = 10_000_000;

    /// Data bytes sent per chip-select frame.
    ///
    /// The C driver toggles CS around every single byte. Note that Linux
    /// `spidev` rejects transfers above its `bufsiz` (4096 by default).
    pub const DATA_CHUNK_LEN: usize = 1;
}

/// Delays in milliseconds.
pub mod timing {
    /// RST high before the reset pulse.
    pub const RESET_SETUP_MS: u32 = 100;
    /// Length of the low reset pulse.
    pub const RESET_PULSE_MS: u32 = 2;
    /// RST high after the reset pulse.
    pub const RESET_RECOVERY_MS: u32 = 100;
    /// Extra wait between a reset and the first command.
    pub const POST_RESET_MS: u32 = 100;
    /// Interval between two BUSY samples.
    pub const BUSY_POLL_MS: u32 = 20;
    /// Extra wait once BUSY has been released.
    pub const BUSY_RELEASE_MS: u32 = 20;
    /// Wait after entering deep sleep.
    pub const SLEEP_ENTRY_MS: u32 = 100;
}

/// Controller commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Command {
    DriverOutputControl = 0x01,
    GateVoltage = 0x03,
    SourceVoltage = 0x04,
    BoosterSoftStart = 0x0C,
    DeepSleep = 0x10,
    DataEntryMode = 0x11,
    SoftwareReset = 0x12,
    TemperatureSensor = 0x18,
    ActivateUpdate = 0x20,
    UpdateControl = 0x22,
    /// Writes the first RAM plane: the black/white image.
    WriteRam1 = 0x24,
    /// Writes the second RAM plane: the previous image, or the second gray bit.
    WriteRam2 = 0x26,
    Vcom = 0x2C,
    WriteLut = 0x32,
    DisplayOption = 0x37,
    BorderWaveform = 0x3C,
    RamXWindow = 0x44,
    RamYWindow = 0x45,
    RamXCounter = 0x4E,
    RamYCounter = 0x4F,
}

/// Parameters sent along with the [`Command`]s.
pub mod value {
    /// Parameters of `BoosterSoftStart`.
    pub const BOOSTER_SOFT_START: [u8; 5] = [0xAE, 0xC7, 0xC3, 0xC0, 0x80];
    /// Third parameter of `DriverOutputControl` (gate scan order).
    pub const GATE_SCAN: u8 = 0x00;
    /// `DataEntryMode`: X and Y both increment, X first.
    pub const DATA_ENTRY_MODE: u8 = 0x03;
    /// `TemperatureSensor`: use the built-in sensor.
    pub const INTERNAL_TEMPERATURE_SENSOR: u8 = 0x80;
    /// Parameters of `DisplayOption` for partial refresh. The C driver has 0x40 in
    /// the sixth byte, which swaps the RAM planes after each refresh.
    pub const DISPLAY_OPTION_PARTIAL: [u8; 10] = [0; 10];
    /// Parameter of `DeepSleep`.
    pub const DEEP_SLEEP_MODE: u8 = 0x03;
    /// Valid bits in the high byte of a RAM address.
    pub const ADDRESS_HIGH_MASK: u8 = 0x03;
    /// RAM byte of eight white pixels.
    pub const WHITE: u8 = 0xFF;

    /// `BorderWaveform` settings.
    pub mod border {
        pub const FULL: u8 = 0x01;
        pub const PARTIAL: u8 = 0x80;
        pub const GRAY4: u8 = 0x00;
    }

    /// `UpdateControl` settings: the steps run by the next `ActivateUpdate`.
    pub mod update {
        /// Full refresh; loads temperature and the built-in waveform.
        pub const FULL: u8 = 0xF7;
        /// Partial refresh with the uploaded waveform.
        pub const PARTIAL: u8 = 0xCF;
        /// Four gray level refresh with the uploaded waveform.
        pub const GRAY4: u8 = 0xC7;
        /// Power up only, without refreshing.
        pub const POWER_ON: u8 = 0xC0;
    }
}
