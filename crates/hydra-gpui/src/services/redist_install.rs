//! Dev-OS fork: runs the common redistributables' `install.bat` and tells
//! what the settings show about them: installed, missing or being installed.

use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::common_redist;
use crate::marelle::say;

const TIMEOUT: Duration = Duration::from_secs(5 * 60);
const COMPLETE: &str = "Installation complete";

/// One install at a time, whichever window started it.
static RUNNING: AtomicBool = AtomicBool::new(false);

pub fn running() -> bool {
    RUNNING.load(Ordering::Relaxed)
}

/// What the Compatibility tab of both modes shows.
#[derive(Clone, Default, PartialEq)]
pub struct Status {
    /// The system was looked at
    pub known: bool,
    /// The installers are on the disk
    pub can_install: bool,
    pub missing: Vec<&'static str>,
}

impl Status {
    /// Worker thread.
    pub fn read() -> Self {
        Self {
            known: true,
            can_install: common_redist::directory()
                .is_some_and(|dir| common_redist::files_present(&dir)),
            missing: missing(),
        }
    }

    pub fn all_installed(&self) -> bool {
        self.known && self.missing.is_empty()
    }

    /// The line under the description. UI thread, as every text.
    pub fn line(&self) -> Option<String> {
        if running() {
            return Some(
                say(
                    "Installing. This can take a few minutes.",
                    "Installation en cours. Cela peut prendre quelques minutes.",
                )
                .into(),
            );
        }
        if !self.known {
            return None;
        }
        Some(if self.missing.is_empty() {
            say(
                "Everything is installed on this PC.",
                "Tout est installé sur ce PC.",
            )
            .into()
        } else {
            format!(
                "{} {}",
                say("Missing:", "Il manque :"),
                self.missing.join(", ")
            )
        })
    }
}

/// When it didn't work: a title and what to do.
pub fn failure() -> (&'static str, &'static str) {
    (
        say(
            "The installation didn't finish",
            "L'installation n'est pas allée au bout",
        ),
        say(
            "Try again, and accept the Windows prompt that asks for permission.",
            "Réessayez, et acceptez la demande d'autorisation de Windows.",
        ),
    )
}

fn missing() -> Vec<&'static str> {
    common_redist::system_checks(&common_redist::system_root())
        .into_iter()
        .filter_map(|(name, installed)| (!installed).then_some(name))
        .collect()
}

/// Runs install.bat hidden and follows its log to the end (blocking);
/// `step` gets each new line. True when the script got to its end.
pub fn run(dir: &Path, step: impl FnMut(&str)) -> bool {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return false;
    }
    let mut command = hydra_core::process::command("cmd");
    command.arg("/C").arg(dir.join("install.bat"));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let log = std::env::temp_dir().join("common_redist_install.log");
    let done = follow(command, &log, TIMEOUT, step);
    RUNNING.store(false, Ordering::SeqCst);
    done
}

/// [`run`], then whether the system has everything (blocking).
pub fn run_and_check(dir: &Path) -> bool {
    let done = run(dir, |line| log::info!("[common-redist] {line}"));
    let missing = missing();
    if !missing.is_empty() {
        log::error!("Still missing after the installation: {missing:?}");
    }
    done && missing.is_empty()
}

fn follow(mut command: Command, log: &Path, timeout: Duration, mut step: impl FnMut(&str)) -> bool {
    // the log of the last install ends with "Installation complete" too
    if let Err(error) = std::fs::write(log, "") {
        log::error!("Failed to clear the log of install.bat: {error}");
        return false;
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            log::error!("Failed to run install.bat: {error}");
            return false;
        }
    };
    let started = Instant::now();
    let mut last = String::new();
    loop {
        std::thread::sleep(Duration::from_millis(500));
        // before the log: a script that just ended has written all of it
        let ended = child.try_wait().ok().flatten();
        let text = std::fs::read(log).unwrap_or_default();
        let text = String::from_utf8_lossy(&text);
        // the last complete line
        let line = text.split('\n').rev().nth(1).unwrap_or_default().trim();
        if !line.is_empty() && line != last {
            last = line.to_string();
            step(line);
        }
        if line.contains(COMPLETE) {
            return true;
        }
        // Without the administrator's rights, it starts itself again with
        // them and ends well; it fails when Windows' prompt is refused.
        if let Some(status) = ended
            && !status.success()
        {
            log::error!("Failed to run install.bat: {status}");
            return false;
        }
        if started.elapsed() > timeout {
            log::error!("The installation of the redistributables timed out");
            return false;
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn play(name: &str, script: &str, before: &str) -> (bool, Vec<String>) {
        let dir = std::env::temp_dir().join(format!("hydra-redist-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("install.log");
        std::fs::write(&log, before).unwrap();
        std::fs::write(dir.join("install.bat"), script).unwrap();
        let mut command = Command::new("cmd");
        command
            .arg("/C")
            .arg(dir.join("install.bat"))
            .current_dir(&dir);
        let mut lines = Vec::new();
        let done = follow(command, &log, Duration::from_secs(20), |line| {
            lines.push(line.to_string())
        });
        let _ = std::fs::remove_dir_all(&dir);
        (done, lines)
    }

    #[test]
    fn the_log_of_the_last_install_isnt_taken_for_this_one() {
        let (done, lines) = play(
            "stale",
            "@echo off\r\necho Installing DirectX >> install.log\r\nping -n 3 127.0.0.1 >nul\r\necho Installation complete >> install.log\r\n",
            "Installing OpenAL \r\nInstallation complete \r\n",
        );
        assert!(done);
        assert_eq!(lines, ["Installing DirectX", "Installation complete"]);
    }

    /// The first lines of install.bat, when the prompt is refused.
    #[test]
    fn a_refused_prompt_ends_the_wait() {
        let started = Instant::now();
        let (done, _) = play(
            "refused",
            "@echo off\r\ncmd /c exit 2\r\nif %errorLevel% neq 0 (\r\n    powershell -NoProfile -Command \"throw 'refused'\" 2>nul\r\n    exit\r\n)\r\n",
            "Installation complete \r\n",
        );
        assert!(!done);
        assert!(started.elapsed() < Duration::from_secs(15));
    }
}
