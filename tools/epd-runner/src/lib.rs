//! Runs one panel test per call: reads a request, checks it, refreshes the
//! panel and answers with a photo.
//!
//! This is the only program the tuning agent can start on the Raspberry Pi, so
//! everything in a request is untrusted. [`limits`] protects the panel,
//! [`throttle`] keeps the time between refreshes.

pub mod config;
pub mod limits;
pub mod protocol;
pub mod throttle;

use std::error::Error;
use std::io::{Read, Write};

use config::Config;
use protocol::{Job, Mode, Reply};
use throttle::Throttle;

/// The hardware: panel and camera.
pub trait Rig {
    /// Shows the image and leaves the panel asleep, also after an error.
    fn refresh(&mut self, job: &Job) -> Result<(), Box<dyn Error>>;
    /// Takes a photo of the panel, as a JPEG file.
    fn photo(&mut self) -> Result<Vec<u8>, Box<dyn Error>>;
}

/// Serves one request. Errors are also reported to the client.
pub fn serve(
    input: impl Read,
    mut output: impl Write,
    config: &Config,
    rig: &mut impl Rig,
) -> Result<(), Box<dyn Error>> {
    match run(input, config, rig) {
        Ok(photo) => {
            Reply::Photo { len: photo.len() }.write_to(&mut output)?;
            output.write_all(&photo)?;
            output.flush()?;
            Ok(())
        }
        Err(error) => {
            Reply::Error(error.to_string()).write_to(&mut output)?;
            Err(error)
        }
    }
}

fn run(input: impl Read, config: &Config, rig: &mut impl Rig) -> Result<Vec<u8>, Box<dyn Error>> {
    let job = Job::read_from(input)?;
    limits::check(&job.request)?;

    let throttle = Throttle::lock(&config.state_dir, config.min_interval())?;
    if job.request.mode != Mode::Photo {
        throttle.wait()?;
        // Recorded before and after, so that a crash counts as a refresh too.
        throttle.record()?;
        let result = rig.refresh(&job);
        throttle.record()?;
        result?;
    }
    rig.photo()
}
