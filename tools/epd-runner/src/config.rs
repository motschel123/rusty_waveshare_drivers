//! The configuration file on the Raspberry Pi. Only root can change it there.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Where the time of the last refresh is stored.
    pub state_dir: PathBuf,
    /// Seconds between the end of a refresh and the start of the next.
    pub min_interval_secs: u64,
    pub camera: Camera,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Camera {
    pub device: PathBuf,
    pub width: u32,
    pub height: u32,
    /// Frames to drop, so that the camera can adapt to the controls.
    pub skip_frames: u32,
    /// `name=value` pairs for `v4l2-ctl --set-ctrl`, applied in order.
    #[serde(default)]
    pub controls: Vec<String>,
}

impl Config {
    pub fn load(path: &Path) -> Result<Self, Box<dyn Error>> {
        let text =
            fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
        Ok(toml::from_str(&text)?)
    }

    pub fn min_interval(&self) -> Duration {
        Duration::from_secs(self.min_interval_secs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_config_is_valid() {
        let config: Config = toml::from_str(include_str!("../pi/epd-runner.toml")).unwrap();
        assert_eq!(config.min_interval_secs, 180);
    }
}
