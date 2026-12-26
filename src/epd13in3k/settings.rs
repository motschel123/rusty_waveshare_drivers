use super::protocol::value::border;
use super::waveform::{self, Waveform};

/// Protocol parameters that can be changed at runtime.
///
/// The defaults are the constants in [`super::protocol`] and [`super::waveform`].
/// [`Settings::STOCK`] has those of the C driver. Unsuitable waveforms and voltages can damage the
/// panel, and the driver doesn't check them.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default, deny_unknown_fields))]
pub struct Settings {
    /// Give up if the controller is busy for longer than this. The default is to
    /// wait forever.
    pub busy_timeout_ms: Option<u32>,
    /// `BorderWaveform` for full refreshes.
    pub border_full: u8,
    /// `BorderWaveform` for partial refreshes.
    pub border_partial: u8,
    /// `BorderWaveform` for four gray refreshes.
    pub border_gray4: u8,
    /// Waveform for partial refreshes.
    pub partial: Waveform,
    /// Waveform for four gray refreshes.
    pub gray4: Waveform,
}

impl Settings {
    pub const DEFAULT: Self = Self {
        busy_timeout_ms: None,
        border_full: border::FULL,
        border_partial: border::PARTIAL,
        border_gray4: border::GRAY4,
        partial: waveform::PARTIAL,
        gray4: waveform::GRAY4,
    };

    /// The settings of the C driver.
    pub const STOCK: Self = Self {
        partial: waveform::PARTIAL_STOCK,
        gray4: waveform::GRAY4_STOCK,
        ..Self::DEFAULT
    };
}

impl Default for Settings {
    fn default() -> Self {
        Self::DEFAULT
    }
}
