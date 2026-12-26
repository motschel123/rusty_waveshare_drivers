//! Keeps a minimum time between refreshes, and tests from overlapping.

use std::error::Error;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, Write};
use std::path::Path;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Holds the lock on the panel until dropped.
#[derive(Debug)]
pub struct Throttle {
    /// Contains the time of the last refresh, in seconds since the Unix epoch.
    file: File,
    min_interval: Duration,
}

impl Throttle {
    pub fn lock(state_dir: &Path, min_interval: Duration) -> Result<Self, Box<dyn Error>> {
        let path = state_dir.join("last-refresh");
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        file.try_lock()
            .map_err(|_| "another test is running, try again later")?;
        Ok(Self { file, min_interval })
    }

    /// Sleeps until the next refresh is allowed.
    pub fn wait(&self) -> Result<(), Box<dyn Error>> {
        let mut content = String::new();
        let mut file = &self.file;
        file.rewind()?;
        file.read_to_string(&mut content)?;
        if content.is_empty() {
            return Ok(());
        }
        let last = content.trim().parse().map(Duration::from_secs);
        let last = last.map_err(|_| "the time of the last refresh is unreadable")?;
        let remaining = remaining(now()?, last, self.min_interval);
        if !remaining.is_zero() {
            eprintln!("Waiting {} s to protect the panel", remaining.as_secs());
            thread::sleep(remaining);
        }
        Ok(())
    }

    /// Stores that the panel is being refreshed now.
    pub fn record(&self) -> Result<(), Box<dyn Error>> {
        let mut file = &self.file;
        file.set_len(0)?;
        file.rewind()?;
        write!(file, "{}", now()?.as_secs())?;
        file.sync_all()?;
        Ok(())
    }
}

fn now() -> Result<Duration, Box<dyn Error>> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?)
}

fn remaining(now: Duration, last: Duration, min_interval: Duration) -> Duration {
    // The clock of a Raspberry Pi can jump back after a restart. The time since
    // the last refresh is unknown then, so wait for the full interval.
    match now.checked_sub(last) {
        Some(elapsed) => min_interval.saturating_sub(elapsed),
        None => min_interval,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_the_rest_of_the_interval() {
        let remaining = |now, last| {
            let seconds = Duration::from_secs;
            remaining(seconds(now), seconds(last), seconds(180)).as_secs()
        };
        assert_eq!(remaining(1000, 1000), 180);
        assert_eq!(remaining(1100, 1000), 80);
        assert_eq!(remaining(1180, 1000), 0);
        assert_eq!(remaining(5000, 1000), 0);
        assert_eq!(remaining(500, 1000), 180);
    }
}
