//! Replacing a running tray (issue 49): the tray holding the tray's lock is ended before the one beside
//! the new `keepster` is started, which would otherwise find the lock held and leave at once. `keepster
//! install` does this, and so does `keepster update` (ADR 0015).

use std::path::Path;
use std::time::{Duration, Instant};

use crate::{Pid, PidLockHolder};

/// How long a running tray asked to end has to release its lock before `keepster install` or `keepster
/// update` gives up on replacing it: the tray leaves at once when asked, so this is room for a loaded
/// machine, not for work.
pub const END_PATIENCE: Duration = Duration::from_secs(5);

/// How often the lock is looked at while waiting for it.
const POLL: Duration = Duration::from_millis(50);

/// What [`end_running`] found and did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEnded {
    /// No tray held the lock: there was nothing to end.
    NoneRunning,
    /// The tray holding the lock was asked to end — or was found gone already — and its lock was
    /// released in time.
    Ended {
        /// The pid it had written into its lock.
        pid: Pid,
    },
}

/// A tray holds the lock and was not ended: it would not end in time, could not be asked to, or wrote no
/// pid to ask by. A tray started now would find the lock held and leave at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrayNotEnded {
    /// The pid written into the lock, or `None` when there was none to read.
    pub pid: Option<Pid>,
}

/// End the tray holding the tray's lock at `lock`, and wait for the lock to be released: the tray
/// started next must find it free, or it leaves at once and the old one goes on running from wherever
/// the previous install put it. `patience` bounds the whole of it, the waits below included.
///
/// The process ended is the one whose pid the lock's holder wrote. A tray writes its pid just after it
/// takes the lock, so a holder that wrote none yet is waited for; one that still has not when patience
/// runs out is not ended, since a guess could end a stranger. A lock released before any pid was read is
/// [`TrayEnded::NoneRunning`]: nothing was asked to end.
///
/// A holder already gone when asked — exiting on its own meanwhile — is not a refusal: its lock follows
/// it, and is waited for as an ended tray's is.
pub fn end_running(lock: &Path, patience: Duration) -> Result<TrayEnded, TrayNotEnded> {
    let deadline = Instant::now() + patience;
    let pid = loop {
        match crate::pid_lock_holder(lock) {
            PidLockHolder::Free => return Ok(TrayEnded::NoneRunning),
            PidLockHolder::Held { pid: Some(pid) } => break pid,
            PidLockHolder::Held { pid: None } if Instant::now() >= deadline => {
                return Err(TrayNotEnded { pid: None });
            }
            PidLockHolder::Held { pid: None } => std::thread::sleep(POLL),
        }
    };
    let not_ended = TrayNotEnded { pid: Some(pid) };
    match crate::end_process(pid) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(not_ended),
    }

    // The lock, not the process, is what the next tray needs: it is released when the process is gone,
    // even while nobody has reaped it yet.
    loop {
        if crate::pid_lock_holder(lock) == PidLockHolder::Free {
            return Ok(TrayEnded::Ended { pid });
        }
        if Instant::now() >= deadline {
            return Err(not_ended);
        }
        std::thread::sleep(POLL);
    }
}

/// The tray's lock in this user's runtime directory, or `None` without such a directory, where whether a
/// tray is running cannot be told.
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
pub(super) fn tray_lock() -> Option<std::path::PathBuf> {
    crate::default_runtime_dir().map(|runtime| runtime.join(crate::TRAY_PID_FILE))
}

/// Whether a tray holds the lock at `lock`.
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
pub(super) fn tray_runs(lock: &Path) -> bool {
    crate::pid_lock_holder(lock) != PidLockHolder::Free
}

/// What installing comes to without a graphical session: nothing is ended or started, and whether a tray
/// runs on is read from its lock. Without a per-user runtime directory there is none to look at.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(super) fn left_without_session() -> super::TrayStart {
    tray_lock().map_or(super::TrayStart::RunningUnknown, |lock| {
        super::TrayStart::NextLogin {
            running: tray_runs(&lock),
        }
    })
}

/// End the tray holding `lock`, if any, waiting [`END_PATIENCE`].
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
fn end_running_tray(lock: &Path) -> Result<(), TrayNotEnded> {
    end_running(lock, END_PATIENCE).map(drop)
}

/// End the tray running now, then `start` the new one — each platform's own way of starting it — and
/// say which happened. A running tray that is not ended is not followed by a start: the new tray would
/// find the lock held and leave at once, so the old one is reported instead, as not replaced. Without a
/// per-user runtime directory neither is done: see [`TrayStart::RunningUnknown`](super::TrayStart).
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
pub(super) fn replace_running_tray(
    start: impl FnOnce() -> Result<(), super::super::ServiceError>,
) -> Result<super::TrayStart, super::super::ServiceError> {
    let Some(lock) = tray_lock() else {
        return Ok(super::TrayStart::RunningUnknown);
    };
    if let Err(not_ended) = end_running_tray(&lock) {
        return Ok(not_ended.into());
    }
    start()?;

    Ok(super::TrayStart::Started)
}

/// [`replace_running_tray`] where the new tray is started by its LaunchAgent in `plist`, as `keepster
/// install` and `keepster update` both do on macOS.
///
/// The agent is unloaded before the lock is looked at: its tray is ended with it, and launchd, which
/// restarts a tray that dies other than by quitting, cannot start the old one again while the new one
/// waits for its lock. What then still holds the lock is a tray started outside launchd, which is ended
/// by its pid. The agent is loaded again whether or not that worked — see [`start_after_ending`].
///
/// Without a per-user runtime directory the agent is neither unloaded nor loaded, and nothing is ended:
/// see [`TrayStart::RunningUnknown`](super::TrayStart).
#[cfg(target_os = "macos")]
pub(super) fn replace_through_agent(
    plist: &str,
) -> Result<super::TrayStart, super::super::ServiceError> {
    use super::super::platform::{load_agent, unload_agent};

    let Some(lock) = tray_lock() else {
        return Ok(super::TrayStart::RunningUnknown);
    };
    unload_agent(super::LAUNCH_AGENT);

    start_after_ending(end_running_tray(&lock), || load_agent(plist))
}

/// What follows ending the running tray, `ended` saying whether that worked, where a tray is started by
/// loading its agent, which was unloaded before: `load` it in either case.
///
/// A tray that was not ended must not cost the agent until the next login. Loading it beside that tray is
/// safe: the tray it starts finds the lock held and exits successfully, which the agent's `KeepAlive`
/// does not restart. The answer stays that the tray was not replaced, so a `load` that fails then is not
/// reported: it would hide that the old tray is still the one running.
#[cfg(any(target_os = "macos", test))]
fn start_after_ending(
    ended: Result<(), TrayNotEnded>,
    load: impl FnOnce() -> Result<(), super::super::ServiceError>,
) -> Result<super::TrayStart, super::super::ServiceError> {
    match ended {
        Ok(()) => load().map(|()| super::TrayStart::Started),
        Err(not_ended) => {
            let _ = load();
            Ok(not_ended.into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::ServiceError;
    use super::super::TrayStart;
    use super::*;

    #[test]
    fn an_agent_is_loaded_again_when_the_running_tray_was_not_ended() {
        let not_ended = TrayNotEnded { pid: None };
        let mut loads = 0;

        let start = start_after_ending(Err(not_ended), || {
            loads += 1;
            Ok(())
        });

        assert_eq!(start.expect("nothing failed"), not_ended.into());
        assert_eq!(loads, 1, "the agent was left unloaded");
    }

    #[test]
    fn a_load_that_fails_does_not_hide_that_the_running_tray_was_not_ended() {
        let not_ended = TrayNotEnded { pid: None };

        let start = start_after_ending(Err(not_ended), || Err(refused()));

        assert_eq!(start.expect("the tray is what is told"), not_ended.into());
    }

    #[test]
    fn after_a_tray_was_ended_loading_its_agent_is_what_starts_the_new_one() {
        let mut loads = 0;

        let start = start_after_ending(Ok(()), || {
            loads += 1;
            Ok(())
        });
        let failed = start_after_ending(Ok(()), || Err(refused()));

        assert_eq!(start.expect("nothing failed"), TrayStart::Started);
        assert_eq!(loads, 1, "loaded once");
        assert_eq!(
            failed.expect_err("no tray was started").step,
            refused().step
        );
    }

    /// What a service manager that will not load the agent comes to.
    fn refused() -> ServiceError {
        ServiceError::new("load the agent", "refused")
    }
}
