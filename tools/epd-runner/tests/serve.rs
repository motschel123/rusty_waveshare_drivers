//! What the runner does with requests from a client that ignores the rules.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use epd_runner::config::{Camera, Config};
use epd_runner::protocol::{Job, Mode, Reply, Request};
use epd_runner::throttle::Throttle;
use epd_runner::{Rig, serve};
use rusty_waveshare_drivers::epd13in3k::protocol::MONO_BUFFER_LEN;

const PHOTO: &[u8] = b"photo";

#[derive(Default)]
struct FakeRig {
    refreshes: u32,
    broken: bool,
}

impl Rig for FakeRig {
    fn refresh(&mut self, _: &Job) -> Result<(), Box<dyn Error>> {
        self.refreshes += 1;
        if self.broken {
            return Err("the panel is broken".into());
        }
        Ok(())
    }
    fn photo(&mut self) -> Result<Vec<u8>, Box<dyn Error>> {
        Ok(PHOTO.to_vec())
    }
}

fn config(name: &str) -> Config {
    let state_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if state_dir.exists() {
        fs::remove_dir_all(&state_dir).unwrap();
    }
    fs::create_dir_all(&state_dir).unwrap();
    Config {
        state_dir,
        min_interval_secs: 0,
        camera: Camera {
            device: PathBuf::new(),
            width: 0,
            height: 0,
            skip_frames: 0,
            controls: Vec::new(),
        },
    }
}

fn mono_job() -> Job {
    Job {
        request: Request::new(Mode::Mono),
        image: vec![0xFF; MONO_BUFFER_LEN],
    }
}

fn bytes(job: &Job) -> Vec<u8> {
    let mut bytes = Vec::new();
    job.write_to(&mut bytes).unwrap();
    bytes
}

/// Returns the photo or the error message that the client gets.
fn answer(input: &[u8], config: &Config, rig: &mut FakeRig) -> Result<Vec<u8>, String> {
    let mut output = Vec::new();
    let result = serve(input, &mut output, config, rig);
    let mut output = output.as_slice();
    match Reply::read_from(&mut output).unwrap() {
        Reply::Photo { len } => {
            assert!(result.is_ok());
            assert_eq!(output.len(), len);
            Ok(output.to_vec())
        }
        Reply::Error(message) => {
            assert!(result.is_err());
            assert!(output.is_empty());
            Err(message)
        }
    }
}

#[test]
fn returns_the_photo() {
    let (config, mut rig) = (config("photo"), FakeRig::default());
    let photo = answer(&bytes(&mono_job()), &config, &mut rig);
    assert_eq!(photo.unwrap(), PHOTO);
    assert_eq!(rig.refreshes, 1);
}

#[test]
fn bad_requests_never_reach_the_panel() {
    let (config, mut rig) = (config("bad"), FakeRig::default());
    let good = bytes(&mono_job());
    let mut high_voltage = mono_job();
    high_voltage.request.settings.gray4.gate_voltage = 0x1F;

    for (input, message) in [
        (bytes(&high_voltage), "gate_voltage"),
        (good[..good.len() - 1].to_vec(), "too short"),
        ([good.as_slice(), b"x"].concat(), "too long"),
        (vec![b' '; 100_000], "header"),
        (b"{}\n".to_vec(), "missing field"),
        (Vec::new(), "header"),
    ] {
        let error = answer(&input, &config, &mut rig).unwrap_err();
        assert!(error.contains(message), "{error}");
    }
    assert_eq!(rig.refreshes, 0);
}

#[test]
fn failed_refreshes_count_for_the_wait() {
    let config = config("broken");
    let mut rig = FakeRig {
        broken: true,
        ..FakeRig::default()
    };
    let error = answer(&bytes(&mono_job()), &config, &mut rig).unwrap_err();
    assert_eq!(error, "the panel is broken");
    assert!(config.state_dir.join("last-refresh").exists());
}

#[test]
fn waits_and_excludes_other_tests() {
    let state_dir = config("throttle").state_dir;
    let throttle = Throttle::lock(&state_dir, Duration::from_secs(3)).unwrap();
    throttle.wait().unwrap();
    throttle.record().unwrap();
    let start = Instant::now();
    assert!(Throttle::lock(&state_dir, Duration::ZERO).is_err());
    throttle.wait().unwrap();
    assert!(start.elapsed() >= Duration::from_secs(1));
}
