//! The real panel and a USB camera.

use std::error::Error;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

use epd_runner::Rig;
use epd_runner::config::Config;
use epd_runner::protocol::{Job, Mode};
use rusty_waveshare_drivers::epd13in3k::Settings;
use rusty_waveshare_drivers::epd13in3k::protocol::value;
use rusty_waveshare_drivers::rpi::{Hat, HatConfig, RpiEpd13in3k};

/// A refresh takes about 5 seconds.
const BUSY_TIMEOUT_MS: u32 = 30_000;
const CAMERA_TIMEOUT_SECS: &str = "30";

pub struct Hardware {
    pub config: Config,
}

impl Rig for Hardware {
    fn refresh(&mut self, job: &Job) -> Result<(), Box<dyn Error>> {
        let mut hat = Hat::open(&HatConfig {
            spi_clock_hz: job.request.spi_clock_hz,
            ..HatConfig::default()
        })?;
        hat.epd.settings = Settings {
            busy_timeout_ms: Some(BUSY_TIMEOUT_MS),
            ..job.request.settings.clone()
        };

        // Whatever happens, don't leave the panel under voltage.
        let shown = show(&mut hat.epd, job);
        let asleep = hat.epd.sleep();
        sleep(Duration::from_secs(2)); // needed before cutting the power
        hat.power_off()?;
        shown?;
        asleep?;
        Ok(())
    }

    fn photo(&mut self) -> Result<Vec<u8>, Box<dyn Error>> {
        let camera = &self.config.camera;
        for control in &camera.controls {
            run_tool(
                Command::new("/usr/bin/v4l2-ctl")
                    .arg("--device")
                    .arg(&camera.device)
                    .arg("--set-ctrl")
                    .arg(control),
            )?;
        }

        let file: PathBuf = self.config.state_dir.join("photo.jpg");
        // fswebcam can fail with exit code 0, so an old photo must not be left.
        if file.exists() {
            fs::remove_file(&file)?;
        }
        run_tool(
            Command::new("/usr/bin/fswebcam")
                .args(["--quiet", "--no-banner", "--jpeg", "95"])
                .arg("--device")
                .arg(&camera.device)
                .arg("--resolution")
                .arg(format!("{}x{}", camera.width, camera.height))
                .arg("--skip")
                .arg(camera.skip_frames.to_string())
                .arg(&file),
        )?;
        let photo =
            fs::read(&file).map_err(|error| format!("no photo from the camera: {error}"))?;
        fs::remove_file(&file)?;
        Ok(photo)
    }
}

fn show(epd: &mut RpiEpd13in3k, job: &Job) -> Result<(), Box<dyn Error>> {
    // Start every test from a white screen, so that results are comparable.
    epd.init()?;
    if job.request.mode == Mode::Partial {
        epd.fill_base(value::WHITE)?;
    } else {
        epd.clear()?;
    }

    match job.request.mode {
        Mode::Photo => {}
        Mode::Mono => epd.display(&job.image)?,
        Mode::Gray4 => {
            epd.init_gray4()?;
            epd.display_gray4(&job.image)?;
        }
        Mode::Partial => {
            let region = job.request.region().ok_or("partial mode needs a region")?;
            epd.init_partial()?;
            epd.display_partial(&job.image, region)?;
        }
    }
    Ok(())
}

/// Runs a camera tool with a time limit and without the caller's environment.
fn run_tool(tool: &mut Command) -> Result<(), Box<dyn Error>> {
    let output = Command::new("/usr/bin/timeout")
        .arg(CAMERA_TIMEOUT_SECS)
        .arg(tool.get_program())
        .args(tool.get_args())
        .env_clear()
        .stdin(Stdio::null())
        .output()?;
    if !output.status.success() {
        let name = tool.get_program().to_string_lossy().into_owned();
        let message = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(format!("{name} failed ({}): {message}", output.status).into());
    }
    Ok(())
}
