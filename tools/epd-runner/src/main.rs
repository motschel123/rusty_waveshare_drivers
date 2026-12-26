//! Started by SSH for every connection of the tuning agent. Takes no arguments,
//! as those would come from the client.

#[cfg(target_os = "linux")]
mod hardware;

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    use std::io::{stdin, stdout};
    use std::path::Path;
    use std::process::ExitCode;

    use epd_runner::config::Config;
    use epd_runner::serve;

    const CONFIG: &str = "/etc/epd-runner.toml";

    let result = Config::load(Path::new(CONFIG)).and_then(|config| {
        let mut rig = hardware::Hardware {
            config: config.clone(),
        };
        serve(stdin().lock(), stdout().lock(), &config, &mut rig)
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("epd-runner: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("epd-runner only works on a Raspberry Pi.");
}
