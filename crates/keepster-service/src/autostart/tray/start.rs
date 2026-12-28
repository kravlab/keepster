//! Starting the tray: what `keepster install` and `keepster update` come to in trying to, and starting it
//! directly, where no service manager is what starts it now.

use super::TrayNotEnded;

/// What installing the tray's autostart did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayInstalled {
    /// What was written, for a person: the entry's file, or the registry value.
    pub entry: String,
    /// Whether the tray was started now, and if not, why.
    pub start: TrayStart,
}

/// Whether installing the tray's autostart, or replacing the running tray, started the tray now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayStart {
    /// The tray beside the new `keepster` was started, after any tray running before was ended.
    Started,
    /// There is no graphical session to show it in, so none was started and a tray already running was
    /// left alone: the autostart entry, where there is one, starts it at the next graphical login.
    NextLogin {
        /// Whether a tray is running now, which goes on as it is until it is quit.
        running: bool,
    },
    /// Whether a tray is running could not be told: this user has no per-user runtime directory, so there
    /// is no tray's lock to look at. None was ended or started, as one started from here would find no
    /// directory for its lock and exit. The autostart entry, where there is one, starts the tray at the
    /// next graphical login.
    RunningUnknown,
    /// A tray already running was not ended — see [`TrayNotEnded`] — so no new one took its place: it
    /// would find the lock held and leave at once. The autostart entry, where there is one, starts the new
    /// one at the next login.
    NotReplaced(TrayNotEnded),
}

impl From<TrayNotEnded> for TrayStart {
    /// A tray that was not ended is one the new tray could not replace.
    fn from(not_ended: TrayNotEnded) -> Self {
        Self::NotReplaced(not_ended)
    }
}

/// Start `tray` on its own, outliving the command that started it, with nothing of the terminal's.
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
pub(super) fn spawn_detached(tray: &std::path::Path) -> Result<(), super::super::ServiceError> {
    use std::process::{Command, Stdio};

    let mut command = Command::new(tray);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // A group of its own, so the hang-up that ends the shell's jobs when its terminal closes does not
        // reach it.
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS};
        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }

    command.spawn().map(drop).map_err(|error| {
        super::super::ServiceError::new("start the tray", format!("{}: {error}", tray.display()))
    })
}
