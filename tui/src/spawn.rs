//! Shared spawn helper that retries only `ETXTBSY` (raw OS error 26) from
//! `execve` — which occurs when the executable is open for writing — with a
//! small fixed number of attempts and a short delay. Every other spawn error
//! fails immediately. Used by both the session spawn path and the clipboard
//! utility spawn path so the retry policy is defined in exactly one place.

use std::ffi::OsStr;
use std::process::Command;
use std::time::Duration;

/// `execve` fails with `ETXTBSY` (raw OS error 26) when the target executable
/// is open for writing. The spawn path retries only that error, a small fixed
/// number of times, before failing; every other spawn error fails immediately.
pub const SPAWN_ETXTBSY_ATTEMPTS: usize = 3;
pub const SPAWN_ETXTBSY_DELAY: Duration = Duration::from_millis(25);

/// Spawn `command`, retrying only an `ETXTBSY` (raw OS error 26) from
/// `execve` — which occurs when the executable is open for writing — with a
/// small fixed number of attempts and a short delay. Every other spawn error
/// fails immediately.
pub fn spawn_with_etxtbsy_retry(
    command: &mut Command,
    binary: &OsStr,
) -> Result<std::process::Child, String> {
    let mut last_error = None;
    for attempt in 0..SPAWN_ETXTBSY_ATTEMPTS {
        match command.spawn() {
            Ok(child) => return Ok(child),
            Err(error) if error.raw_os_error() == Some(26) => {
                last_error = Some(error);
                if attempt + 1 < SPAWN_ETXTBSY_ATTEMPTS {
                    std::thread::sleep(SPAWN_ETXTBSY_DELAY);
                }
            }
            Err(error) => {
                return Err(format!(
                    "could not start {}: {error}",
                    binary.to_string_lossy()
                ));
            }
        }
    }
    Err(format!(
        "could not start {}: {error}",
        binary.to_string_lossy(),
        error = last_error.expect("ETXTBSY retry loop always records the last error")
    ))
}
