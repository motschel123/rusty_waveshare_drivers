//! The messages exchanged over standard input and output.
//!
//! A request is one line of JSON followed by the raw image. A reply is one line
//! of JSON followed by the photo.

use std::error::Error;
use std::io::{BufRead, BufReader, Read, Write};

use rusty_waveshare_drivers::epd13in3k::protocol::{GRAY4_BUFFER_LEN, MONO_BUFFER_LEN, bus};
use rusty_waveshare_drivers::epd13in3k::{Region, Settings};
use serde::{Deserialize, Serialize};

/// Longest accepted JSON line.
const MAX_HEADER_LEN: u64 = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Only take a photo.
    Photo,
    /// Full black/white refresh with the panel's own waveform.
    Mono,
    /// Four gray refresh.
    Gray4,
    /// Partial black/white refresh of a region, on a white background.
    Partial,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub mode: Mode,
    /// X, Y, width and height, for [`Mode::Partial`] only.
    pub region: Option<[u16; 4]>,
    pub spi_clock_hz: u32,
    pub settings: Settings,
}

impl Request {
    pub fn new(mode: Mode) -> Self {
        Self {
            mode,
            region: None,
            spi_clock_hz: bus::SPI_CLOCK_HZ,
            settings: Settings::default(),
        }
    }

    pub fn region(&self) -> Option<Region> {
        self.region
            .map(|[x, y, width, height]| Region::new(x, y, width, height))
    }

    /// Size of the image that belongs to this request.
    pub fn image_len(&self) -> Result<usize, &'static str> {
        match (self.mode, self.region()) {
            (Mode::Photo, None) => Ok(0),
            (Mode::Mono, None) => Ok(MONO_BUFFER_LEN),
            (Mode::Gray4, None) => Ok(GRAY4_BUFFER_LEN),
            (Mode::Partial, Some(region)) => region
                .buffer_len()
                .ok_or("the region is empty or outside the panel"),
            (Mode::Partial, None) => Err("partial mode needs a region"),
            (_, Some(_)) => Err("only partial mode takes a region"),
        }
    }
}

/// A request with its image, packed the way the driver expects it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub request: Request,
    pub image: Vec<u8>,
}

impl Job {
    pub fn write_to(&self, mut output: impl Write) -> Result<(), Box<dyn Error>> {
        write_line(&mut output, &self.request)?;
        output.write_all(&self.image)?;
        output.flush()?;
        Ok(())
    }

    pub fn read_from(input: impl Read) -> Result<Self, Box<dyn Error>> {
        let mut input = BufReader::new(input);
        let request: Request = read_line(&mut input)?;
        let mut image = vec![0; request.image_len()?];
        input
            .read_exact(&mut image)
            .map_err(|_| "the image is too short")?;
        if input.read(&mut [0])? != 0 {
            return Err("the image is too long".into());
        }
        Ok(Self { request, image })
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reply {
    /// A JPEG file of this size follows.
    Photo {
        len: usize,
    },
    Error(String),
}

impl Reply {
    pub fn write_to(&self, output: impl Write) -> Result<(), Box<dyn Error>> {
        write_line(output, self)
    }

    pub fn read_from(input: &mut impl BufRead) -> Result<Self, Box<dyn Error>> {
        read_line(input)
    }
}

fn write_line(mut output: impl Write, value: &impl Serialize) -> Result<(), Box<dyn Error>> {
    let mut line = serde_json::to_vec(value)?;
    line.push(b'\n');
    output.write_all(&line)?;
    output.flush()?;
    Ok(())
}

fn read_line<T: for<'a> Deserialize<'a>>(input: &mut impl BufRead) -> Result<T, Box<dyn Error>> {
    let mut line = Vec::new();
    input.take(MAX_HEADER_LEN).read_until(b'\n', &mut line)?;
    if line.last() != Some(&b'\n') {
        return Err("the header is missing or too long".into());
    }
    Ok(serde_json::from_slice(&line)?)
}
