//! `keepster install` beside a tray already running (issue 49): the tray left running is the one beside
//! the `keepster` installed. The installation is a copy of the binary under test with a copy of
//! `keepster-stand-in-tray` beside it as `keepster-tray`, and the service manager it asks — `systemctl`
//! and `loginctl` on Linux, `launchctl` on macOS — is a stand-in too, first on `PATH`, so that the
//! machine's own is never asked anything.
//!
//! The stand-in tray is built only with the `test-stand-ins` feature, which the merge gate's
//! `--all-features` enables; without it these tests are left out.

#[cfg(target_os = "linux")]
mod session;
mod stand_in;

use std::ffi::OsString;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};

use keepster_service::{PidLockHolder, pid_lock_holder};

use self::stand_in::tray_starts;
pub(crate) use self::stand_in::{Detached, STAND_IN_TRAY, new_tray, old_tray, started, tray_lock};
#[cfg(target_os = "linux")]
use super::installed_unit;
use super::text;
use crate::cli_lifecycle::{Sandbox, install_copy};
use crate::jobs::install_script;

/// `keepster` as installed into the sandbox, and the `PATH` it runs with.
pub(crate) struct Installation {
    pub(crate) keepster: PathBuf,
    path: OsString,
}

impl Installation {
    /// A copy of the binary under test in the sandbox's `bin`, the stand-in tray beside it, and the
    /// platform's service manager stand-in first on `PATH`.
    pub(crate) fn new(sandbox: &Sandbox) -> Self {
        let bin = sandbox.scratch("bin");
        let keepster = bin.join("keepster");
        install_copy(Path::new(env!("CARGO_BIN_EXE_keepster")), &keepster);
        let tray = bin.join("keepster-tray");
        install_copy(Path::new(STAND_IN_TRAY), &tray);

        let stubs = sandbox.scratch("stubs");
        service_manager(sandbox, &stubs, &keepster, &tray);
        let mut path = OsString::from(stubs);
        if let Some(inherited) = std::env::var_os("PATH") {
            path.push(":");
            path.push(inherited);
        }

        Self { keepster, path }
    }

    /// The installed `keepster` with `args` in `sandbox`, in a graphical session, with every tray it
    /// starts recording its start in [`tray_starts`], to be run.
    pub(crate) fn command(&self, sandbox: &Sandbox, args: &[&str]) -> tokio::process::Command {
        let mut command = sandbox.command_of(&self.keepster, args);
        command
            .env("PATH", &self.path)
            .env("DISPLAY", ":0-sandbox")
            .env_remove("WAYLAND_DISPLAY")
            .env("KEEPSTER_STAND_IN_STARTS", tray_starts(sandbox));
        command
    }

    /// Run the installed `keepster` with `args` in `sandbox`, as [`Installation::command`] has it.
    async fn run(&self, sandbox: &Sandbox, args: &[&str]) -> std::process::Output {
        self.command(sandbox, args)
            .output()
            .await
            .unwrap_or_else(|error| panic!("running keepster {args:?}: {error}"))
    }
}

/// A `systemctl` and a `loginctl` in `stubs` that succeed at doing nothing: no unit is enabled, so
/// the install ends without waiting for a daemon.
#[cfg(target_os = "linux")]
fn service_manager(_sandbox: &Sandbox, stubs: &Path, _keepster: &Path, _tray: &Path) {
    for program in ["systemctl", "loginctl"] {
        install_script(&stubs.join(program), "#!/bin/sh\nexit 0\n");
    }
}

/// A `launchctl` in `stubs` that says this is an Aqua session, records every call in
/// [`launchctl_calls`], and does what launchd would when an agent is loaded: starts `keepster
/// daemon` for the daemon's agent, and `tray` for the tray's, each in the background with nothing of
/// the install's output. `bootout` and anything else succeed at doing nothing.
#[cfg(target_os = "macos")]
fn service_manager(sandbox: &Sandbox, stubs: &Path, keepster: &Path, tray: &Path) {
    install_script(
        &stubs.join("launchctl"),
        &format!(
            "#!/bin/sh\n\
             [ \"$1\" = --version ] && exit 0\n\
             echo \"$*\" >> '{calls}'\n\
             case \"$1\" in\n\
             managername) echo Aqua ;;\n\
             bootstrap)\n\
             case \"$3\" in\n\
             *{daemon_agent}.plist) '{keepster}' daemon </dev/null >/dev/null 2>&1 & ;;\n\
             *{tray_agent}.plist) '{tray}' </dev/null >/dev/null 2>&1 & ;;\n\
             esac ;;\n\
             esac\n\
             exit 0\n",
            calls = launchctl_calls(sandbox).display(),
            daemon_agent = keepster_service::autostart::LAUNCH_AGENT,
            tray_agent = keepster_service::autostart::tray::LAUNCH_AGENT,
            keepster = keepster.display(),
            tray = tray.display(),
        ),
    );
}

/// Where the `launchctl` stand-in records its calls, one per line.
#[cfg(target_os = "macos")]
fn launchctl_calls(sandbox: &Sandbox) -> PathBuf {
    sandbox.scratch("records").join("launchctl")
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn install_ends_the_running_tray_and_leaves_the_new_one_holding_the_lock() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let (mut old, old_pid) = old_tray(&sandbox, false).await;

    let run = installation.run(&sandbox, &["install"]).await;

    let ended = old.wait().await.expect("the old tray is reaped");
    assert_eq!(ended.signal(), Some(15), "asked to end: {ended}");
    let new = new_tray(&tray_lock(&sandbox), Some(old_pid)).await;
    assert_ne!(new.0, old_pid);
    assert_eq!(
        started(&sandbox),
        [old_pid, new.0],
        "one new tray, started once"
    );
    let stdout = text(&run.stdout);
    assert!(stdout.contains("the tray is running"), "{stdout}");
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn with_no_tray_running_install_starts_one_as_before() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);

    let run = installation.run(&sandbox, &["install"]).await;

    let new = new_tray(&tray_lock(&sandbox), None).await;
    assert_eq!(started(&sandbox), [new.0]);
    let stdout = text(&run.stdout);
    assert!(
        stdout.contains(&format!(
            "installed {}; the tray is running",
            sandbox.tray_entry().display()
        )),
        "{stdout}"
    );
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn without_a_runtime_directory_install_writes_the_entry_and_starts_no_tray() {
    let sandbox = Sandbox::new();
    // A unit that reads as installed, and a daemon answering where the install is told to look, so
    // that nothing but the tray could keep the install from being done.
    installed_unit(&sandbox);
    let _daemon = sandbox.daemon().await;
    let installation = Installation::new(&sandbox);
    let control_path = sandbox.control_path();
    let control_path = control_path.to_str().expect("UTF-8");
    let mut install = installation.command(&sandbox, &["--control-path", control_path, "install"]);
    install.env_remove("XDG_RUNTIME_DIR");

    let run = install.output().await.expect("keepster install runs");

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    assert_eq!(started(&sandbox), [], "no tray was started");
    assert!(sandbox.tray_entry().exists());
    let stdout = text(&run.stdout);
    assert!(
        stdout.contains(&format!(
            "installed {}; whether a tray is running could not be told, for lack of a per-user \
             runtime directory, so none was ended or started, and the tray starts at the next \
             graphical login\n",
            sandbox.tray_entry().display()
        )),
        "{stdout}"
    );
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn install_with_the_no_tray_flag_neither_ends_nor_starts_a_tray() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let (mut old, old_pid) = old_tray(&sandbox, false).await;

    let run = installation.run(&sandbox, &["install", "--no-tray"]).await;

    assert!(
        old.try_wait().expect("its status").is_none(),
        "the old tray was ended: {}",
        text(&run.stderr)
    );
    assert_eq!(
        pid_lock_holder(&tray_lock(&sandbox)),
        PidLockHolder::Held { pid: Some(old_pid) }
    );
    assert_eq!(started(&sandbox), [old_pid], "no tray was started");
    assert!(!sandbox.tray_entry().exists());
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_tray_that_will_not_end_is_named_and_never_said_to_be_running() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let (mut old, old_pid) = old_tray(&sandbox, true).await;

    let run = installation.run(&sandbox, &["install"]).await;

    assert_eq!(run.status.code(), Some(1), "{}", text(&run.stderr));
    let said = format!("{}{}", text(&run.stdout), text(&run.stderr));
    assert!(said.contains(&format!("(pid {old_pid})")), "{said}");
    assert!(said.contains("was not replaced"), "{said}");
    assert!(!said.contains("the tray is running"), "{said}");
    assert!(
        old.try_wait().expect("its status").is_none(),
        "it is still running"
    );
    assert_eq!(
        pid_lock_holder(&tray_lock(&sandbox)),
        PidLockHolder::Held { pid: Some(old_pid) },
        "no new tray took its place"
    );
    assert_eq!(started(&sandbox), [old_pid], "no new tray was started");
    old.kill().await.expect("killed");
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn install_unloads_the_trays_agent_ends_the_running_tray_then_loads_the_new_one() {
    // The agent goes first, so that launchd cannot start the old tray again; a tray started outside
    // launchd, which this one is, is then ended by its pid, and only then is the new agent loaded.
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let (mut old, old_pid) = old_tray(&sandbox, false).await;

    let run = installation.run(&sandbox, &["install"]).await;

    // The daemon the stand-in `launchctl` started, killed however the test ends.
    let daemon_lock = sandbox
        .control_path()
        .with_file_name(keepster_service::PID_FILE);
    let _daemon = match pid_lock_holder(&daemon_lock) {
        PidLockHolder::Held { pid: Some(pid) } => Some(Detached(pid)),
        _ => None,
    };
    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    let ended = old.wait().await.expect("the old tray is reaped");
    assert_eq!(ended.signal(), Some(15), "asked to end: {ended}");
    let new = new_tray(&tray_lock(&sandbox), Some(old_pid)).await;
    assert_eq!(
        started(&sandbox),
        [old_pid, new.0],
        "the new tray started once, after the old one let go of the lock"
    );
    let stdout = text(&run.stdout);
    assert!(stdout.contains("the tray is running"), "{stdout}");
    let agent = keepster_service::autostart::tray::LAUNCH_AGENT;
    let calls = std::fs::read_to_string(launchctl_calls(&sandbox)).expect("launchctl was asked");
    let position = |verb: &str| {
        calls
            .lines()
            .position(|call| call.starts_with(verb) && call.contains(agent))
            .unwrap_or_else(|| panic!("no `{verb}` of {agent}: {calls}"))
    };
    assert!(position("bootout") < position("bootstrap"), "{calls}");
}
