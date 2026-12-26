//! Restarting the tray for an Update (issue 52, ADR 0015): `keepster update` has put a new `keepster-tray`
//! in place of the old one, and the tray that is running, or that starts at the next login, must be that
//! release too. The set of running parts is kept, so an installation without a tray does not gain one.

use std::path::Path;

use super::super::ServiceError;
use super::TrayStart;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use super::platform::in_graphical_session;
#[cfg(target_os = "macos")]
use super::replace::replace_through_agent;
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
use super::{
    existing,
    replace::{replace_running_tray, tray_lock},
    spawn_detached,
};
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
use crate::{PidLockHolder, pid_lock_holder};

/// What [`restart`] came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayRestart {
    /// The installation has no tray: none holds the tray's lock and there is no autostart entry. Nothing
    /// was ended or started.
    NoTray,
    /// There is no graphical session to show a tray in, so nothing was ended or started.
    NextLogin {
        /// Whether a tray is running now, which was left alone. When none is, the installation has a
        /// tray by its autostart entry, which starts it at the next graphical login.
        running: bool,
    },
    /// What starting the new tray came to. It is [`TrayStart::RunningUnknown`] also when there is no
    /// per-user runtime directory, in which case nothing else was checked.
    Start(TrayStart),
}

/// End the tray running now and start the one at `tray` in its place, as `keepster update` does once it
/// has replaced that file. The autostart entry is never written, changed or removed, not even when the
/// start fails.
///
/// [`TrayRestart::NoTray`] is an installation without a tray: no autostart entry exists and nobody holds
/// the tray's lock. Without a graphical session a running tray is left alone, and
/// [`TrayRestart::NextLogin`] says so, and whether there is one.
///
/// Without a per-user runtime directory — no `XDG_RUNTIME_DIR` on Linux, as under cron or `su` — the
/// answer is [`TrayStart::RunningUnknown`], whatever the autostart says and with nothing else checked: a
/// running tray cannot be found, and one started from here would find no directory for its lock and exit.
///
/// Fails, with nothing ended, when there is no file at `tray`, or when whether an autostart entry exists
/// could not be read: that the installation has no tray is not claimed on a guess, and no tray is started
/// on one either. Fails too when the new tray could not be started, the old one having been ended.
pub fn restart(tray: &Path) -> Result<TrayRestart, ServiceError> {
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    {
        let Some(lock) = tray_lock() else {
            return Ok(TrayRestart::Start(TrayStart::RunningUnknown));
        };
        let running = tray_runs(&lock);
        if !is_part_of_installation(running, entry_exists)? {
            return Ok(TrayRestart::NoTray);
        }

        replace_in_session(tray, running, in_graphical_session, || replace(tray))
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        let _ = tray;
        Ok(TrayRestart::NoTray)
    }
}

/// Whether a tray holds the lock at `lock`.
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
fn tray_runs(lock: &Path) -> bool {
    pid_lock_holder(lock) != PidLockHolder::Free
}

/// Whether the installation has a tray: one is `running` now, or `entry_exists` finds its autostart
/// entry. The entry is not looked for when the running tray already answers.
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
fn is_part_of_installation(
    running: bool,
    entry_exists: impl FnOnce() -> Result<bool, ServiceError>,
) -> Result<bool, ServiceError> {
    if running {
        return Ok(true);
    }

    entry_exists()
}

/// `replace` the running tray by the one at `tray`, provided that it is there and that `in_session` finds
/// a graphical session to show it in. `running` says whether a tray is running now.
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
fn replace_in_session(
    tray: &Path,
    running: bool,
    in_session: impl FnOnce() -> bool,
    replace: impl FnOnce() -> Result<TrayStart, ServiceError>,
) -> Result<TrayRestart, ServiceError> {
    existing(tray)?;
    if !in_session() {
        return Ok(TrayRestart::NextLogin { running });
    }

    replace().map(TrayRestart::Start)
}

/// Whether the autostart entry's file is there. Without a home directory there is no place for one.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn entry_exists() -> Result<bool, ServiceError> {
    let Some(entry) = super::entry_location() else {
        return Ok(false);
    };

    entry.try_exists().map_err(|error| {
        ServiceError::new(
            "look for the tray's autostart entry",
            format!("{}: {error}", entry.display()),
        )
    })
}

/// Whether the tray's `Run` value is there.
#[cfg(windows)]
fn entry_exists() -> Result<bool, ServiceError> {
    crate::windows::has_run_value(super::RUN_VALUE)
        .map_err(|error| ServiceError::new("look for the tray's Run value", error.to_string()))
}

/// Always so on Windows, where no graphical session is looked for, as `install` looks for none.
#[cfg(windows)]
fn in_graphical_session() -> bool {
    true
}

/// End the running tray and start `tray` on its own.
#[cfg(any(target_os = "linux", windows))]
fn replace(tray: &Path) -> Result<TrayStart, ServiceError> {
    replace_running_tray(|| spawn_detached(tray))
}

/// End the running tray and start the new one: through its agent when that is installed, so that launchd
/// goes on keeping it alive — see [`replace_through_agent`] — and otherwise `tray` on its own, as the one
/// started by hand was.
#[cfg(target_os = "macos")]
fn replace(tray: &Path) -> Result<TrayStart, ServiceError> {
    let Some(plist) = super::entry_location().filter(|plist| plist.exists()) else {
        return replace_running_tray(|| spawn_detached(tray));
    };

    replace_through_agent(&plist.to_string_lossy())
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos", windows)))]
mod tests {
    use super::super::TrayNotEnded;
    use super::*;

    /// What a platform says when the autostart entry could not be looked for.
    fn unreadable() -> ServiceError {
        ServiceError::new("look for the tray's autostart entry", "access denied")
    }

    #[test]
    fn with_no_entry_and_nobody_holding_the_lock_the_tray_is_no_part_of_the_installation() {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let lock = directory.path().join("tray.pid");

        assert!(
            !is_part_of_installation(tray_runs(&lock), || Ok(false))
                .expect("the entry could be looked for")
        );
    }

    #[test]
    fn a_tray_holding_the_lock_is_part_of_the_installation_whatever_its_entry_says() {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let lock = directory.path().join("tray.pid");
        let _held = crate::lock_pid_file(&lock).expect("the lock");

        for entry in [Ok(false), Err(unreadable())] {
            let part = is_part_of_installation(tray_runs(&lock), || entry);

            assert!(part.expect("the lock is enough"));
        }
    }

    #[test]
    fn a_tray_missing_beside_the_new_keepster_is_refused_before_anything_is_ended() {
        let directory = tempfile::tempdir().expect("a temporary directory");

        let refused = replace_in_session(
            &directory.path().join("keepster-tray"),
            true,
            || true,
            || panic!("a running tray was ended for one that is not there"),
        )
        .expect_err("no tray to start");

        assert_eq!(refused.step, "find the tray");
    }

    #[test]
    fn without_a_graphical_session_a_running_tray_is_left_alone_until_the_next_login() {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let tray = directory.path().join("keepster-tray");
        std::fs::write(&tray, b"").expect("a tray to start");

        for running in [true, false] {
            let restarted = replace_in_session(
                &tray,
                running,
                || false,
                || panic!("a running tray was ended with nowhere to show the new one"),
            );

            assert_eq!(
                restarted.expect("nothing failed"),
                TrayRestart::NextLogin { running }
            );
        }
    }

    #[test]
    fn an_entry_that_could_not_be_looked_for_is_not_taken_for_none() {
        let refused = is_part_of_installation(false, || Err(unreadable()))
            .expect_err("whether there is an entry is not known");

        assert_eq!(refused.step, unreadable().step);
    }

    #[test]
    fn in_a_graphical_session_the_answer_is_what_replacing_the_tray_came_to() {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let tray = directory.path().join("keepster-tray");
        std::fs::write(&tray, b"").expect("a tray to start");
        let not_ended = TrayNotEnded { pid: None };

        for came_to in [TrayStart::Started, TrayStart::NotReplaced(not_ended)] {
            let restarted = replace_in_session(&tray, true, || true, || Ok(came_to));

            assert_eq!(
                restarted.expect("nothing failed"),
                TrayRestart::Start(came_to)
            );
        }
    }
}
