//! Access to the panel on a Raspberry Pi.

use std::error::Error;

use crate::picture::Picture;

/// Shows a picture. Takes about 10 seconds and leaves the panel without power,
/// which keeps the picture.
///
/// Wait at least 180 seconds between two calls, to protect the panel.
pub fn show(picture: &Picture) -> Result<(), Box<dyn Error>> {
    let mut panel = Panel::open()?;
    // Whatever happens, don't leave the panel under voltage.
    let shown = panel.show(picture);
    let closed = panel.close();
    shown.and(closed)
}

/// Turns the panel white. Do this before storing it.
pub fn clear() -> Result<(), Box<dyn Error>> {
    let mut panel = Panel::open()?;
    let cleared = panel.clear();
    let closed = panel.close();
    cleared.and(closed)
}

#[cfg(target_os = "linux")]
pub use hardware::Panel;
#[cfg(not(target_os = "linux"))]
pub use missing::Panel;

#[cfg(target_os = "linux")]
mod hardware {
    use std::error::Error;
    use std::thread::sleep;
    use std::time::Duration;

    use rusty_waveshare_drivers::rpi::{Hat, HatConfig};

    use crate::picture::Picture;
    use crate::screen::Screen;

    /// A full refresh takes about 5 seconds.
    const BUSY_TIMEOUT_MS: u32 = 30_000;

    /// The panel, for several pictures in a row with fast partial refreshes.
    ///
    /// It stays under power until it is closed or dropped.
    pub struct Panel {
        /// `None` once it is closed.
        hat: Option<Hat>,
        screen: Screen,
    }

    impl Panel {
        /// Switches the panel on. Doesn't change what it shows.
        pub fn open() -> Result<Self, Box<dyn Error>> {
            let mut hat = Hat::open(&HatConfig::default())?;
            hat.epd.settings.busy_timeout_ms = Some(BUSY_TIMEOUT_MS);
            Ok(Self {
                hat: Some(hat),
                screen: Screen::default(),
            })
        }

        /// Shows a picture with a full refresh, which takes about 10 seconds and
        /// removes the traces of partial ones.
        pub fn show(&mut self, picture: &Picture) -> Result<(), Box<dyn Error>> {
            let hat = self.hat.as_mut().ok_or("the panel is closed")?;
            Ok(self.screen.show(&mut hat.epd, picture)?)
        }

        /// Shows a black/white picture with a partial refresh: fast, without
        /// flicker, and only where it differs from the last one.
        ///
        /// Does a full refresh if there is no last one, or if it had grays.
        pub fn update(&mut self, picture: &Picture) -> Result<(), Box<dyn Error>> {
            let hat = self.hat.as_mut().ok_or("the panel is closed")?;
            self.screen.update(&mut hat.epd, picture)
        }

        /// Turns the panel white.
        pub fn clear(&mut self) -> Result<(), Box<dyn Error>> {
            let hat = self.hat.as_mut().ok_or("the panel is closed")?;
            Ok(self.screen.clear(&mut hat.epd)?)
        }

        /// Switches the panel off. It keeps the picture.
        pub fn close(mut self) -> Result<(), Box<dyn Error>> {
            self.power_off()
        }

        fn power_off(&mut self) -> Result<(), Box<dyn Error>> {
            let Some(mut hat) = self.hat.take() else {
                return Ok(());
            };
            let asleep = hat.epd.sleep();
            sleep(Duration::from_secs(2)); // needed before cutting the power
            hat.power_off()?;
            Ok(asleep?)
        }
    }

    impl Drop for Panel {
        fn drop(&mut self) {
            // Use `close` to get errors.
            let _ = self.power_off();
        }
    }
}

/// Lets programs compile on other computers, for example to use previews.
#[cfg(not(target_os = "linux"))]
mod missing {
    use std::convert::Infallible;
    use std::error::Error;

    use crate::picture::Picture;

    /// The panel. Can't be opened on this computer.
    pub struct Panel(Infallible);

    impl Panel {
        pub fn open() -> Result<Self, Box<dyn Error>> {
            Err("the panel needs a Raspberry Pi".into())
        }

        pub fn show(&mut self, _: &Picture) -> Result<(), Box<dyn Error>> {
            match self.0 {}
        }

        pub fn update(&mut self, _: &Picture) -> Result<(), Box<dyn Error>> {
            match self.0 {}
        }

        pub fn clear(&mut self) -> Result<(), Box<dyn Error>> {
            match self.0 {}
        }

        pub fn close(self) -> Result<(), Box<dyn Error>> {
            match self.0 {}
        }
    }
}
