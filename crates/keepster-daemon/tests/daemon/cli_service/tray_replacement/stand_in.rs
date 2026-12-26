//! The stand-in trays of a sandbox: the one an older install left running, the ones the `keepster` under
//! test starts, and what tells them apart.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use keepster_service::{Pid, PidLockHolder, TRAY_PID_FILE, pid_lock_holder};

use crate::cli_lifecycle::{Sandbox, eventually, install_copy};

/// The stand-in for `keepster-tray`, which takes the tray's lock as the tray does.
pub(crate) const STAND_IN_TRAY: &str = env!("CARGO_BIN_EXE_keepster-stand-in-tray");

/// The tray's lock in `sandbox`'s runtime directory.
pub(crate) fn tray_lock(sandbox: &Sandbox) -> PathBuf {
    sandbox.control_path().with_file_name(TRAY_PID_FILE)
}

/// Where every stand-in tray of `sandbox` records its start.
pub(super) fn tray_starts(sandbox: &Sandbox) -> PathBuf {
    sandbox.scratch("records").join("tray-starts")
}

/// The pids of every stand-in tray started in `sandbox` so far, in the order they started.
pub(crate) fn started(sandbox: &Sandbox) -> Vec<Pid> {
    std::fs::read_to_string(tray_starts(sandbox))
        .unwrap_or_default()
        .lines()
        .map(|line| {
            line.parse()
                .ok()
                .and_then(Pid::new)
                .unwrap_or_else(|| panic!("a pid recorded: {line:?}"))
        })
        .collect()
}

/// Start a stand-in tray from an older install — one that ignores `SIGTERM` when `ignore_term` — and
/// wait until it holds the tray's lock under its own pid. Killed when dropped.
pub(crate) async fn old_tray(sandbox: &Sandbox, ignore_term: bool) -> (tokio::process::Child, Pid) {
    let old = sandbox.scratch("old").join("keepster-tray");
    let lock = tray_lock(sandbox);
    install_copy(Path::new(STAND_IN_TRAY), &old);
    let mut command = sandbox.command_of(&old, &[]);
    command
        .env("KEEPSTER_STAND_IN_STARTS", tray_starts(sandbox))
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if ignore_term {
        command.env("KEEPSTER_STAND_IN_IGNORE_TERM", "1");
    }
    let child = command.spawn().expect("the old tray starts");
    let pid = Pid::new(child.id().expect("running")).expect("a child's pid");
    eventually("the old tray to hold the lock", || async {
        (pid_lock_holder(&lock) == PidLockHolder::Held { pid: Some(pid) }).then_some(())
    })
    .await;

    (child, pid)
}

/// The tray holding the lock other than `old`, once one does.
pub(crate) async fn new_tray(lock: &Path, old: Option<Pid>) -> Detached {
    eventually("a new tray to hold the lock", || async {
        match pid_lock_holder(lock) {
            PidLockHolder::Held { pid: Some(pid) } if Some(pid) != old => Some(Detached(pid)),
            _ => None,
        }
    })
    .await
}

/// A tray — or, on macOS, a daemon — the install started on its own, which no test may leave running:
/// killed when dropped.
pub(crate) struct Detached(pub(crate) Pid);

impl Drop for Detached {
    /// Kill it outright; it is not this test's child, so whoever adopted it reaps it.
    fn drop(&mut self) {
        let _ = std::process::Command::new("kill")
            .args(["-KILL", &self.0.to_string()])
            .status();
    }
}
