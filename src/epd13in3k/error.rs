use core::fmt;

/// Driver errors, generic over the SPI and GPIO errors of the platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error<S, P> {
    /// SPI transfer failed.
    Spi(S),
    /// Reading or writing a GPIO pin failed.
    Pin(P),
    /// The image has the wrong size.
    BufferSize { expected: usize, actual: usize },
    /// The region is empty or doesn't fit on the panel.
    InvalidRegion,
    /// The controller stayed busy for longer than `Settings::busy_timeout_ms`.
    BusyTimeout,
}

impl<S: fmt::Debug, P: fmt::Debug> fmt::Display for Error<S, P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Spi(error) => write!(f, "SPI error: {error:?}"),
            Self::Pin(error) => write!(f, "GPIO error: {error:?}"),
            Self::BufferSize { expected, actual } => {
                write!(f, "image is {actual} bytes, expected {expected}")
            }
            Self::InvalidRegion => write!(f, "region is empty or outside the panel"),
            Self::BusyTimeout => write!(f, "the panel stayed busy for too long"),
        }
    }
}

impl<S: fmt::Debug, P: fmt::Debug> core::error::Error for Error<S, P> {}
