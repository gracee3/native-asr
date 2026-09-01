//! Injectable clipboard transfer for explicit copy actions.
//!
//! The TUI never owns clipboard state; it performs one explicit write per
//! user action and surfaces success or failure to the UI. The default
//! implementation shells out to a host clipboard utility; tests inject a
//! fake so no desktop session is required.
//!
//! The transcript text is written to the utility's standard input (never
//! passed as a process argument) and the utility is waited on with a real
//! bounded deadline. A single explicit copy action has one absolute deadline
//! shared across the whole utility chain: each utility is spawned in its own
//! Unix process group, and on timeout, a stdin write/flush failure, or a wait
//! failure the whole group is terminated and the leader reaped so no
//! descendant is orphaned. The stderr drainer is always joined after the
//! group is signaled/terminated. This bounds UI-thread blocking to the
//! deadline plus a small bounded cleanup window (group signal, grace, reap,
//! and thread joins) rather than to an unbounded `Command::output()` wait,
//! and never leaks the transcript text into an error message.

use crate::spawn::spawn_with_etxtbsy_retry;
use nix::sys::signal::{Signal, killpg};
use nix::unistd::Pid;
use std::io::Write;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Upper bound on how long a single explicit copy action may block the UI
/// thread. The budget is shared across the whole utility chain: one wedged
/// utility consumes the remaining budget rather than restarting it, so the
/// total action is bounded by this deadline, not by N * deadline.
const CLIPBOARD_TIMEOUT: Duration = Duration::from_millis(500);

/// Polling interval while waiting for a clipboard utility to exit.
const CLIPBOARD_POLL: Duration = Duration::from_millis(10);

pub trait Clipboard: std::fmt::Debug {
    /// Copy `text` to the host clipboard. Failures must be returned, not
    /// swallowed, so the UI can display them.
    fn copy(&mut self, text: &str) -> Result<(), String>;
}

/// A clipboard utility invocation: the program and its fixed arguments. The
/// transcript text is always supplied on standard input, never in `args`.
#[derive(Clone, Debug)]
pub struct UtilitySpec {
    pub program: String,
    pub args: Vec<String>,
}

/// Host clipboard backed by a fixed utility chain. The first utility that
/// exits successfully wins; if none are available the copy fails with a
/// visible error rather than silently succeeding.
#[derive(Debug)]
pub struct HostClipboard {
    utilities: Vec<UtilitySpec>,
}

impl HostClipboard {
    pub fn new() -> Self {
        Self {
            utilities: vec![
                UtilitySpec {
                    program: "wl-copy".to_owned(),
                    args: Vec::new(),
                },
                UtilitySpec {
                    program: "xclip".to_owned(),
                    args: vec!["-selection".to_owned(), "clipboard".to_owned()],
                },
                UtilitySpec {
                    program: "xsel".to_owned(),
                    args: vec!["--clipboard".to_owned(), "--input".to_owned()],
                },
                UtilitySpec {
                    program: "pbcopy".to_owned(),
                    args: Vec::new(),
                },
            ],
        }
    }

    /// Construct with an explicit utility chain so tests can point at fake
    /// scripts without a desktop session.
    #[cfg(test)]
    pub fn with_utilities(utilities: Vec<UtilitySpec>) -> Self {
        Self { utilities }
    }
}

impl Default for HostClipboard {
    fn default() -> Self {
        Self::new()
    }
}

impl Clipboard for HostClipboard {
    fn copy(&mut self, text: &str) -> Result<(), String> {
        // One explicit copy action has a single absolute deadline shared
        // across the whole utility chain. A wedged utility consumes the
        // remaining budget rather than restarting it, so the total action is
        // bounded by CLIPBOARD_TIMEOUT, not by N * CLIPBOARD_TIMEOUT.
        let deadline = Instant::now() + CLIPBOARD_TIMEOUT;
        let mut last_error = String::from("no clipboard utility available");
        for utility in &self.utilities {
            // Do not spawn another utility if the shared deadline has
            // already passed; return the last error immediately.
            if Instant::now() >= deadline {
                break;
            }
            match run_utility(utility, text, deadline) {
                Ok(()) => return Ok(()),
                Err(error) => last_error = error,
            }
        }
        Err(last_error)
    }
}

/// Run one utility within the shared copy deadline: write the exact text
/// bytes to its stdin, close stdin, then wait for exit. The utility is
/// spawned in its own Unix process group so a timeout, a stdin write/flush
/// failure, or a wait failure can terminate the whole group and reap the
/// leader without orphaning a descendant. Returns `Ok(())` only on a
/// successful exit; every other outcome is a visible error that never
/// includes the transcript text.
fn run_utility(utility: &UtilitySpec, text: &str, deadline: Instant) -> Result<(), String> {
    let mut command = Command::new(&utility.program);
    command
        .args(&utility.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        // Spawn in a new process group so the whole utility (including any
        // descendants it forks) can be terminated and reaped as a unit.
        .process_group(0);
    let mut child = match spawn_with_etxtbsy_retry(&mut command, utility.program.as_ref()) {
        Ok(child) => child,
        Err(error) => return Err(format!("could not run {}: {error}", utility.program)),
    };
    let pid = match i32::try_from(child.id()) {
        Ok(raw) => Pid::from_raw(raw),
        Err(_) => {
            terminate_group(&mut child, None);
            return Err(format!(
                "could not resolve PID for {}: child PID exceeds i32",
                utility.program
            ));
        }
    };
    // Write stdin in a bounded manner: the write is performed in a thread
    // so that a child that never reads (or reads slowly) cannot block the
    // UI thread beyond the deadline. If the write has not completed by the
    // deadline, the group is terminated (which unblocks the writer with
    // EPIPE) and the writer thread is joined before returning.
    if let Some(mut stdin) = child.stdin.take() {
        let bytes = text.as_bytes().to_vec();
        let (tx, rx) = std::sync::mpsc::channel();
        let writer = std::thread::spawn(move || {
            let result = stdin
                .write_all(&bytes)
                .and_then(|()| stdin.flush())
                .map_err(|e| format!("{e}"));
            let _ = tx.send(result);
        });
        match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(Ok(())) => {
                // Write completed; join the writer thread.
                let _ = writer.join();
            }
            Ok(Err(e)) => {
                // Write failed (e.g. EPIPE); join the writer, then clean up.
                let _ = writer.join();
                terminate_group(&mut child, Some(pid));
                return Err(format!("could not write to {}: {e}", utility.program));
            }
            Err(_) => {
                // Deadline expired while writing; terminate the group. The
                // kill unblocks the writer (EPIPE on the dead child's
                // stdin), so the join below is bounded. Return directly so
                // cleanup happens exactly once.
                terminate_group(&mut child, Some(pid));
                let _ = writer.join();
                return Err(format!("{} timed out during stdin write", utility.program));
            }
        }
    }
    // stdin is dropped here, closing it so the utility sees end-of-input.
    // Spawn a thread to drain stderr concurrently so the pipe never fills
    // and the child never blocks on a write to stderr.
    let stderr_pipe = child.stderr.take();
    let stderr_handle = stderr_pipe.map(|mut stderr| {
        std::thread::spawn(move || {
            let mut buffer = String::new();
            use std::io::Read;
            stderr.read_to_string(&mut buffer).ok();
            buffer
        })
    });
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                // The leader has exited and been reaped. A forked
                // descendant may still hold the stderr pipe open, so signal
                // the (still-existing) process group to ensure all writers
                // die before we join the drainer.
                let _ = killpg(pid, Signal::SIGTERM);
                std::thread::sleep(Duration::from_millis(20));
                let _ = killpg(pid, Signal::SIGKILL);
                let stderr = join_stderr(stderr_handle);
                if status.success() {
                    return Ok(());
                }
                return Err(if stderr.is_empty() {
                    format!("{} exited with {}", utility.program, status)
                } else {
                    format!("{}: {stderr}", utility.program)
                });
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    // Timeout: terminate the whole group and reap the leader
                    // so no descendant is orphaned, then drain stderr.
                    terminate_group(&mut child, Some(pid));
                    let stderr = join_stderr(stderr_handle);
                    return Err(format!(
                        "{} timed out after {} ms and was killed{}",
                        utility.program,
                        CLIPBOARD_TIMEOUT.as_millis(),
                        if stderr.is_empty() {
                            String::new()
                        } else {
                            format!(": {stderr}")
                        }
                    ));
                }
                std::thread::sleep(CLIPBOARD_POLL);
            }
            Err(error) => {
                // A wait failure leaves the group alive; terminate it, reap
                // the leader, and drain stderr before surfacing the error.
                terminate_group(&mut child, Some(pid));
                let stderr = join_stderr(stderr_handle);
                return Err(format!(
                    "could not wait for {}: {error}{}",
                    utility.program,
                    if stderr.is_empty() {
                        String::new()
                    } else {
                        format!(": {stderr}")
                    }
                ));
            }
        }
    }
}

/// Join the stderr drainer thread and return its trimmed output. Every
/// caller must have already signaled/terminated the process group (or the
/// leader exited and the group was signaled) before calling this, so the
/// stderr writers have been killed and the drainer will reach EOF. The join
/// is direct (no timeout wrapper) because the group was terminated first.
fn join_stderr(handle: Option<std::thread::JoinHandle<String>>) -> String {
    handle
        .and_then(|handle| handle.join().ok())
        .map(|buffer| buffer.trim().to_owned())
        .unwrap_or_default()
}

/// Terminate the utility's process group and reap the leader. Sends SIGTERM
/// to the group, sleeps a fixed 50ms grace (the leader is still unreaped, so
/// its PID cannot be reused), sends SIGKILL to the same group, and finally
/// reaps the leader with a blocking `child.wait()`. Stderr ownership does
/// not affect `wait()`, so a descendant holding the pipe open cannot make
/// this block.
fn terminate_group(child: &mut Child, pid: Option<Pid>) {
    let Some(pid) = pid else {
        let _ = child.wait();
        return;
    };
    // SIGTERM the group, sleep a fixed grace while the leader is still
    // unreaped (so its PID cannot be reused), then SIGKILL the same group.
    // Finally reap the leader with a blocking wait: stderr ownership does
    // not affect wait(), so this cannot hang on a descendant holding the
    // pipe open.
    let _ = killpg(pid, Signal::SIGTERM);
    std::thread::sleep(Duration::from_millis(50));
    let _ = killpg(pid, Signal::SIGKILL);
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    fn fake_script(directory: &std::path::Path, name: &str, body: &str) -> PathBuf {
        let path = directory.join(name);
        fs::write(
            &path,
            format!("#!/usr/bin/env bash\nset -euo pipefail\n{body}\n"),
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[test]
    fn writes_exact_text_to_stdin_and_succeeds() {
        let directory = tempfile::tempdir().unwrap();
        let out = directory.path().join("captured");
        let script = fake_script(
            directory.path(),
            "clip",
            &format!("cat > {}", out.display()),
        );
        let mut clipboard = HostClipboard::with_utilities(vec![UtilitySpec {
            program: script.to_string_lossy().into_owned(),
            args: Vec::new(),
        }]);
        assert!(clipboard.copy("hello world").is_ok());
        assert_eq!(fs::read_to_string(out).unwrap(), "hello world");
    }

    #[test]
    fn passes_fixed_args_and_reports_nonzero_failure() {
        let directory = tempfile::tempdir().unwrap();
        let args_log = directory.path().join("args");
        let script = fake_script(
            directory.path(),
            "clip",
            &format!(
                "printf '%s\\n' \"$@\" > {}; cat >/dev/null; exit 3",
                args_log.display()
            ),
        );
        let mut clipboard = HostClipboard::with_utilities(vec![UtilitySpec {
            program: script.to_string_lossy().into_owned(),
            args: vec!["-selection".to_owned(), "clipboard".to_owned()],
        }]);
        let error = clipboard.copy("text").unwrap_err();
        assert!(error.contains("exited with"));
        assert!(error.contains("3"));
        // The fixed args were passed (one per line); the text was not (it
        // went to stdin).
        assert_eq!(
            fs::read_to_string(args_log).unwrap().trim(),
            "-selection\nclipboard"
        );
    }

    #[test]
    fn surfaces_stderr_on_failure() {
        let directory = tempfile::tempdir().unwrap();
        let script = fake_script(
            directory.path(),
            "clip",
            "cat >/dev/null; printf 'boom\\n' >&2; exit 1",
        );
        let mut clipboard = HostClipboard::with_utilities(vec![UtilitySpec {
            program: script.to_string_lossy().into_owned(),
            args: Vec::new(),
        }]);
        let error = clipboard.copy("text").unwrap_err();
        assert!(error.contains("boom"));
    }

    #[test]
    fn kills_a_wedged_utility_at_the_deadline() {
        let directory = tempfile::tempdir().unwrap();
        // The utility reads stdin (cat) then sleeps briefly. The deadline
        // fires while it is still alive; the process group is terminated and
        // reaped so nothing long-lived survives the test.
        let script = fake_script(directory.path(), "clip", "cat >/dev/null; sleep 2");
        let mut clipboard = HostClipboard::with_utilities(vec![UtilitySpec {
            program: script.to_string_lossy().into_owned(),
            args: Vec::new(),
        }]);
        let started = Instant::now();
        let error = clipboard.copy("text").unwrap_err();
        // The bounded wait must kill the wedged utility well before the
        // 2 s sleep completes, and report a visible timeout failure.
        assert!(error.contains("timed out"));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn total_fallback_chain_respects_single_deadline() {
        let directory = tempfile::tempdir().unwrap();
        // Two utilities that each wedge. The first consumes the full
        // CLIPBOARD_TIMEOUT budget; the second must NOT be spawned because
        // the deadline has already passed. Total elapsed must be close to
        // one CLIPBOARD_TIMEOUT (500ms) plus cleanup, well under two
        // deadlines (1000ms).
        let script_a = fake_script(directory.path(), "clip_a", "cat >/dev/null; sleep 2");
        let script_b = fake_script(directory.path(), "clip_b", "cat >/dev/null; sleep 2");
        let mut clipboard = HostClipboard::with_utilities(vec![
            UtilitySpec {
                program: script_a.to_string_lossy().into_owned(),
                args: Vec::new(),
            },
            UtilitySpec {
                program: script_b.to_string_lossy().into_owned(),
                args: Vec::new(),
            },
        ]);
        let started = Instant::now();
        let error = clipboard.copy("text").unwrap_err();
        assert!(error.contains("timed out"));
        // The second utility must not have been spawned (deadline check),
        // so total time is ~one deadline + group cleanup, not two.
        assert!(
            started.elapsed() < Duration::from_millis(900),
            "total fallback chain took {:?}, expected < 900ms (one deadline + cleanup)",
            started.elapsed()
        );
    }

    #[test]
    fn no_surviving_descendant_after_timeout() {
        let directory = tempfile::tempdir().unwrap();
        let pid_file = directory.path().join("descendant_pid");
        // The utility forks a background child that inherits the process
        // group and records its PID. After the deadline kills the group,
        // the descendant must be dead (kill yields ESRCH).
        let script = fake_script(
            directory.path(),
            "clip",
            &format!(
                "cat >/dev/null; sleep 2 & echo $! > {}; sleep 2",
                pid_file.display()
            ),
        );
        let mut clipboard = HostClipboard::with_utilities(vec![UtilitySpec {
            program: script.to_string_lossy().into_owned(),
            args: Vec::new(),
        }]);
        let error = clipboard.copy("text").unwrap_err();
        assert!(error.contains("timed out"));
        // Read the descendant PID and verify it is dead.
        let pid_str = fs::read_to_string(&pid_file).expect("descendant PID file");
        let descendant_pid: i32 = pid_str.trim().parse().expect("valid PID");
        // Give the kernel a moment to finish reaping.
        std::thread::sleep(Duration::from_millis(100));
        // kill(pid, 0) returns ESRCH if the process does not exist.
        let result = nix::sys::signal::kill(Pid::from_raw(descendant_pid), None);
        assert!(
            matches!(result, Err(nix::errno::Errno::ESRCH)),
            "descendant PID {descendant_pid} should be dead, got {result:?}"
        );
    }

    #[test]
    fn leader_exit_with_descendant_holding_stderr_is_bounded() {
        let directory = tempfile::tempdir().unwrap();
        // The leader exits 0 immediately, but a background descendant keeps
        // the stderr pipe open (by sleeping with stderr inherited). The
        // copy action must remain bounded: it signals the group (SIGTERM/
        // SIGKILL) before directly joining the stderr drainer, so the join
        // cannot block on the descendant.
        let script = fake_script(directory.path(), "clip", "cat >/dev/null; sleep 2 & exit 0");
        let mut clipboard = HostClipboard::with_utilities(vec![UtilitySpec {
            program: script.to_string_lossy().into_owned(),
            args: Vec::new(),
        }]);
        let started = Instant::now();
        let result = clipboard.copy("text");
        assert!(result.is_ok(), "expected Ok, got: {result:?}");
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "leader-exit-with-descendant took too long: {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn large_input_to_nonreader_is_bounded_by_deadline() {
        let directory = tempfile::tempdir().unwrap();
        // A utility that never reads stdin (sleeps instead). A large input
        // (exceeding the pipe buffer) will block the write thread, which
        // must be bounded by the deadline. The group is terminated and the
        // action returns in bounded time.
        let script = fake_script(directory.path(), "clip", "sleep 2");
        let mut clipboard = HostClipboard::with_utilities(vec![UtilitySpec {
            program: script.to_string_lossy().into_owned(),
            args: Vec::new(),
        }]);
        // 256 KiB of input: far exceeds the typical 64 KiB pipe buffer, so
        // the write will block until the deadline fires.
        let large_text = "x".repeat(256 * 1024);
        let started = Instant::now();
        let error = clipboard.copy(&large_text).unwrap_err();
        assert!(
            error.contains("timed out"),
            "expected timeout, got: {error}"
        );
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "large-input write took too long: {:?}",
            started.elapsed()
        );
    }
}
