//! Runs `panel-test` against the simulated runner.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use epaper::dither::{MONO, reflectance};
use epd_runner::limits;
use epd_runner::protocol::{Mode, Request};
use rusty_waveshare_drivers::epd13in3k::Settings;

/// A working folder with a config that points to the simulation.
struct Setup {
    folder: PathBuf,
}

impl Setup {
    fn new(name: &str, min_interval_secs: u32) -> Self {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        if folder.exists() {
            fs::remove_dir_all(&folder).unwrap();
        }
        fs::create_dir_all(&folder).unwrap();
        // Cargo builds examples next to the binaries when testing.
        let runner = Path::new(env!("CARGO_BIN_EXE_panel-test"))
            .with_file_name("examples")
            .join("simulated_runner");
        assert!(runner.exists(), "missing {}", runner.display());
        let config = format!(
            "command = [{runner:?}, {folder:?}, \"{min_interval_secs}\"]
            reference_points = [[100, 100]]
            [corners]
            top_left = [310, 95]
            top_right = [1640, 120]
            bottom_right = [1600, 1010]
            bottom_left = [350, 1030]"
        );
        fs::write(folder.join("config.toml"), config).unwrap();
        Self { folder }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_panel-test"))
            .arg("--config")
            .arg(self.folder.join("config.toml"))
            .arg("--out")
            .arg(self.folder.join("runs"))
            .args(args)
            .output()
            .unwrap()
    }

    /// Runs successfully and returns the folder with the results.
    fn run_ok(&self, args: &[&str]) -> PathBuf {
        let output = self.run(args);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stderr}");
        let stdout = String::from_utf8(output.stdout).unwrap();
        let folder = stdout
            .lines()
            .find_map(|line| line.strip_prefix("Results: "));
        PathBuf::from(folder.unwrap())
    }
}

fn relative_brightness(folder: &Path, kind: &str) -> Vec<f64> {
    let json = fs::read_to_string(folder.join("result.json")).unwrap();
    let report: serde_json::Value = serde_json::from_str(&json).unwrap();
    let patches = report["patches"].as_array().unwrap();
    patches
        .iter()
        .filter(|patch| patch["kind"] == kind)
        .map(|patch| patch["relative"].as_f64().unwrap())
        .collect()
}

fn assert_close(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (a, b) in actual.iter().zip(expected) {
        assert!((a - b).abs() < 0.03, "{actual:?} is not {expected:?}");
    }
}

#[test]
fn measures_the_gray_levels_of_the_panel() {
    let setup = Setup::new("gray4", 0);
    let folder = setup.run_ok(&["run", "--mode", "gray4"]);
    // The simulated panel shows 40, 80, 150 and 200.
    assert_close(
        &relative_brightness(&folder, "solid"),
        &[0.0, 0.25, 0.6875, 1.0],
    );
    for file in ["sent.png", "photo.jpg", "panel.png"] {
        assert!(folder.join(file).exists());
    }
}

#[test]
fn measures_dithered_grays() {
    let setup = Setup::new("mono", 0);
    let folder = setup.run_ok(&["run", "--mode", "mono"]);
    // Bright pixels cover as much of the area as light should be reflected.
    let expected =
        [0, 36, 73, 109, 146, 182, 219, 255].map(|sent| reflectance(f64::from(sent), MONO));
    assert_close(&relative_brightness(&folder, "dithered"), &expected);
}

#[test]
fn updates_a_region() {
    let setup = Setup::new("partial", 0);
    let args = ["run", "--mode", "partial", "--region", "480,200,160,100"];
    let folder = setup.run_ok(&args);
    let sent = image::open(folder.join("sent.png")).unwrap();
    assert_eq!((sent.width(), sent.height()), (160, 100));
}

#[test]
fn takes_photos_without_waiting() {
    let setup = Setup::new("photo", 3600);
    setup.run_ok(&["run", "--mode", "mono"]);
    let folder = setup.run_ok(&["photo"]);
    assert!(folder.join("photo.jpg").exists());
}

#[test]
fn rejects_dangerous_settings() {
    let setup = Setup::new("rejected", 0);
    let stock = include_str!("../../../tuning/stock.toml");
    let settings = setup.folder.join("settings.toml");
    let changed = stock.replace("gate_voltage = 0x17", "gate_voltage = 0x1F");
    fs::write(&settings, changed).unwrap();
    let settings = settings.to_str().unwrap();
    for args in [
        &["check", settings][..],
        &["run", "--mode", "gray4", "--settings", settings],
    ] {
        let output = setup.run(args);
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("gate_voltage"));
    }
}

#[test]
fn stock_file_matches_the_driver() {
    let stock = include_str!("../../../tuning/stock.toml");
    let settings: Settings = toml::from_str(stock).unwrap();
    assert_eq!(settings, Settings::STOCK);
    let mut request = Request::new(Mode::Gray4);
    request.settings = settings;
    limits::check(&request).unwrap();
}
