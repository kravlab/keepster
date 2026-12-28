//! Autostart on three platforms (ticket 61): a systemd user unit on Linux, a LaunchAgent on macOS, a
//! Scheduled Task registered at logon on Windows — each written, registered and removed by Keepster
//! itself, because only code that installs a unit can verify it (ticket 05).
//!
//! Nothing here needs administrator rights, and nothing starts a daemon except by asking the service
//! manager: a running daemon is always a supervised one. Nothing here deletes history either.

use std::io;
use std::path::{Path, PathBuf};

mod command;
mod program;
pub mod tray;

use command::run;
pub use program::{launch_agent_program, scheduled_task_program, systemd_unit_program};
use program::{systemd_quoted, xml_escaped};

/// The exit code of a daemon refused because another one holds the pid file's lock, which the systemd
/// unit does not restart on, since starting it again would be refused again.
///
/// launchd's `KeepAlive` and Task Scheduler's restart cannot filter by exit code: a refused daemon there
/// is started again after their throttle interval, for as long as a daemon no manager started holds the
/// lock. `keepster install` refuses beside one; the rest is ticket 82's to observe.
pub const REFUSED_EXIT: u8 = 5;

/// The systemd unit's name.
pub const SYSTEMD_UNIT: &str = "keepster.service";

/// The LaunchAgent's label.
pub const LAUNCH_AGENT: &str = "org.keepster.daemon";

/// The Scheduled Task's name.
pub const SCHEDULED_TASK: &str = "Keepster";

/// How long a stopping daemon is given to drain and flush before the service manager kills it, in
/// seconds. Being killed past it is safe (ticket 05).
const STOP_TIMEOUT_SECONDS: u32 = 10;

/// The systemd user unit that runs `exe daemon`.
pub fn systemd_unit(exe: &Path) -> String {
    format!(
        "# Written by `keepster install`; `keepster uninstall` removes it.\n\
         [Unit]\n\
         Description=Keepster, editor-independent file history\n\
         \n\
         [Service]\n\
         Type=simple\n\
         ExecStart={} daemon\n\
         Restart=on-failure\n\
         RestartSec=2\n\
         RestartPreventExitStatus={REFUSED_EXIT}\n\
         TimeoutStopSec={STOP_TIMEOUT_SECONDS}\n\
         \n\
         [Install]\n\
         WantedBy=default.target\n",
        systemd_quoted(exe)
    )
}

/// The LaunchAgent that runs `exe daemon` at login and again whenever it dies other than cleanly.
pub fn launch_agent(exe: &Path) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <!-- Written by `keepster install`; `keepster uninstall` removes it. -->\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
         \t<key>Label</key>\n\
         \t<string>{LAUNCH_AGENT}</string>\n\
         \t<key>ProgramArguments</key>\n\
         \t<array>\n\
         \t\t<string>{}</string>\n\
         \t\t<string>daemon</string>\n\
         \t</array>\n\
         \t<key>RunAtLoad</key>\n\
         \t<true/>\n\
         \t<key>KeepAlive</key>\n\
         \t<dict>\n\
         \t\t<key>SuccessfulExit</key>\n\
         \t\t<false/>\n\
         \t</dict>\n\
         \t<key>ProcessType</key>\n\
         \t<string>Background</string>\n\
         \t<key>ExitTimeOut</key>\n\
         \t<integer>{STOP_TIMEOUT_SECONDS}</integer>\n\
         </dict>\n\
         </plist>\n",
        xml_escaped(&exe.to_string_lossy())
    )
}

/// The Scheduled Task that runs `exe daemon` at `user`'s logon, as `user`, unelevated, restarted when it
/// fails. `user` is `DOMAIN\name`.
///
/// An interactive token rather than a stored password: an ordinary task running as the user would need
/// the password kept, which ticket 27 rejected.
pub fn scheduled_task(exe: &Path, user: &str) -> String {
    let user = xml_escaped(user);

    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\n\
         <Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\n\
         \x20 <RegistrationInfo>\n\
         \x20   <Description>Keepster, editor-independent file history. Written by `keepster install`; `keepster uninstall` removes it.</Description>\n\
         \x20 </RegistrationInfo>\n\
         \x20 <Triggers>\n\
         \x20   <LogonTrigger>\n\
         \x20     <Enabled>true</Enabled>\n\
         \x20     <UserId>{user}</UserId>\n\
         \x20   </LogonTrigger>\n\
         \x20 </Triggers>\n\
         \x20 <Principals>\n\
         \x20   <Principal id=\"Author\">\n\
         \x20     <UserId>{user}</UserId>\n\
         \x20     <LogonType>InteractiveToken</LogonType>\n\
         \x20     <RunLevel>LeastPrivilege</RunLevel>\n\
         \x20   </Principal>\n\
         \x20 </Principals>\n\
         \x20 <Settings>\n\
         \x20   <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\n\
         \x20   <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\n\
         \x20   <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\n\
         \x20   <AllowHardTerminate>true</AllowHardTerminate>\n\
         \x20   <StartWhenAvailable>true</StartWhenAvailable>\n\
         \x20   <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>\n\
         \x20   <IdleSettings>\n\
         \x20     <StopOnIdleEnd>false</StopOnIdleEnd>\n\
         \x20     <RestartOnIdle>false</RestartOnIdle>\n\
         \x20   </IdleSettings>\n\
         \x20   <AllowStartOnDemand>true</AllowStartOnDemand>\n\
         \x20   <Enabled>true</Enabled>\n\
         \x20   <Hidden>false</Hidden>\n\
         \x20   <RunOnlyIfIdle>false</RunOnlyIfIdle>\n\
         \x20   <WakeToRun>false</WakeToRun>\n\
         \x20   <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>\n\
         \x20   <Priority>7</Priority>\n\
         \x20   <RestartOnFailure>\n\
         \x20     <Interval>PT1M</Interval>\n\
         \x20     <Count>999</Count>\n\
         \x20   </RestartOnFailure>\n\
         \x20 </Settings>\n\
         \x20 <Actions Context=\"Author\">\n\
         \x20   <Exec>\n\
         \x20     <Command>{}</Command>\n\
         \x20     <Arguments>daemon</Arguments>\n\
         \x20   </Exec>\n\
         \x20 </Actions>\n\
         </Task>\n",
        xml_escaped(&exe.to_string_lossy())
    )
}

/// Whether the daemon comes back at login.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Autostart {
    /// The unit is installed and enabled.
    Installed,
    /// The unit is installed and switched off — on Linux, a unit nobody enabled or someone disabled.
    Disabled,
    /// No unit was ever installed, or it was uninstalled: a state of its own, never read as "stopped".
    NotInstalled,
    /// This platform, or this environment, cannot tell; why, for a person.
    Unknown(String),
}

/// Whether coverage survives the user's logout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Linger {
    /// It does: linger is on for this user (Linux).
    On,
    /// It does not, and it could: linger is off for this user (Linux).
    Off,
    /// It cannot: the platform ends a user's agents and logon tasks at logout (macOS, Windows), a gap
    /// accepted and shown rather than closed with an elevated install (ticket 05).
    LogoutGap,
    /// It cannot be told here.
    Unknown,
}

/// What `install` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    /// What was written and registered, for a person: the unit file, or the task's name.
    pub unit: String,
}

/// A step of installing or uninstalling that failed, and what the platform said.
#[derive(Debug, thiserror::Error)]
#[error("{step}: {detail}")]
pub struct ServiceError {
    /// What was being done.
    pub step: String,
    /// What failed, in the platform's words where it gave any.
    pub detail: String,
}

impl ServiceError {
    fn new(step: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            step: step.into(),
            detail: detail.into(),
        }
    }
}

/// Linger could not be switched on by the user alone; `command` is what an administrator runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LingerRefused {
    /// The exact command to run instead.
    pub command: String,
    /// What the platform said.
    pub detail: String,
}

fn write_file(step: &str, path: &Path, content: &[u8]) -> Result<(), ServiceError> {
    let failed = |error: io::Error| ServiceError::new(step, format!("{}: {error}", path.display()));
    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory).map_err(failed)?;
    }

    std::fs::write(path, content).map_err(failed)
}

fn remove_file(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

pub use platform::{
    autostart, enable_linger, install, installed_program, restart, start, stop, uninstall,
    unit_location,
};

#[cfg(target_os = "linux")]
#[path = "autostart/linux.rs"]
mod platform;

#[cfg(target_os = "macos")]
#[path = "autostart/macos.rs"]
mod platform;

#[cfg(windows)]
#[path = "autostart/windows.rs"]
mod platform;

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod platform {
    use super::*;

    const UNSUPPORTED: &str = "this platform has no service manager Keepster can register with";

    pub fn unit_location() -> Option<PathBuf> {
        None
    }

    /// Always `None`: with no service manager there is no unit whose program could be read.
    pub fn installed_program() -> Option<PathBuf> {
        None
    }

    pub fn autostart() -> Autostart {
        Autostart::Unknown(UNSUPPORTED.to_owned())
    }

    pub fn enable_linger() -> Result<(), LingerRefused> {
        Ok(())
    }

    pub fn install(_exe: &Path) -> Result<Installed, ServiceError> {
        Err(ServiceError::new("install", UNSUPPORTED))
    }

    pub fn start() -> Result<(), ServiceError> {
        Err(ServiceError::new("start", UNSUPPORTED))
    }

    pub fn stop() -> Result<(), ServiceError> {
        Err(ServiceError::new("stop", UNSUPPORTED))
    }

    pub fn restart() -> Result<(), ServiceError> {
        Err(ServiceError::new("restart", UNSUPPORTED))
    }

    pub fn uninstall() -> Result<Option<String>, ServiceError> {
        Err(ServiceError::new("uninstall", UNSUPPORTED))
    }

    pub(crate) fn linger_state() -> Linger {
        Linger::Unknown
    }
}

/// Whether coverage survives the user's logout on this platform, for this user.
pub fn linger() -> Linger {
    platform::linger_state()
}
