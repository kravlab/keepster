//! What `keepster update` does with the daemon and the tray once the release is in place (issue 52). The
//! installation is that of `cli_service::tray_replacement`: a copy of the binary under test with the
//! stand-in tray beside it, and a stand-in service manager first on `PATH`, so that the machine's own is
//! never asked anything. The tests of an unreachable one ask the machine's own from a sandbox it cannot be
//! reached from, as the rest of the suite does.

#[cfg(target_os = "linux")]
mod supervised;
mod tray;

use std::collections::BTreeMap;
use std::process::Output;

use keepster_service::{PidLockHolder, pid_lock_holder};
use tokio::process::Command;

use super::INSTALLED;
use super::fixture::{self, NEW, assert_holds, assert_same_files, release};
use crate::cli_lifecycle::Sandbox;
#[cfg(target_os = "linux")]
use crate::cli_service::installed_unit_running;
use crate::cli_service::text;
use crate::cli_service::tray_replacement::{self, started, tray_lock};
use crate::jobs::install_script;

/// An installation in a sandbox whose user is in a graphical session.
struct Installation {
    program: tray_replacement::Installation,
    files: fixture::Installation,
}

impl Installation {
    /// A copy of `keepster` with the stand-in tray beside it, and a stand-in service manager on its `PATH`.
    fn new(sandbox: &Sandbox) -> Self {
        let program = tray_replacement::Installation::new(sandbox);
        let directory = program.keepster.parent().expect("its directory").to_owned();

        Self {
            program,
            files: fixture::Installation { directory },
        }
    }

    /// The installed `keepster update` against the releases at `releases`, to be run.
    fn command(&self, sandbox: &Sandbox, releases: &str) -> Command {
        let mut command = self.program.command(sandbox, &["update"]);
        command.env("KEEPSTER_RELEASES_URL", releases);
        command
    }

    /// Run the installed `keepster update` against the releases at `releases`.
    async fn update(&self, sandbox: &Sandbox, releases: &str) -> Output {
        output(self.command(sandbox, releases)).await
    }

    /// Every file of the installation directory, and what it holds.
    fn contents(&self) -> BTreeMap<String, Vec<u8>> {
        self.files.contents()
    }
}

/// Run `update` to its end.
async fn output(mut update: Command) -> Output {
    update.output().await.expect("keepster update runs")
}

/// Expect `contents`, an installation's files, to be the release's `binaries` and nothing else: no copy of
/// the previous ones.
fn assert_new(contents: &BTreeMap<String, Vec<u8>>, binaries: &[(&str, &str)]) {
    for (binary, content) in binaries {
        assert_holds(contents, binary, content);
    }
    let names: Vec<&String> = contents.keys().collect();
    assert_eq!(names, ["keepster", "keepster-tray"], "nothing is left over");
}

#[tokio::test]
async fn with_no_autostart_both_binaries_are_replaced_and_nothing_is_started() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let asked = sandbox.scratch("records").join("asked");
    let records = format!("#!/bin/sh\necho \"$0 $*\" >> '{}'\n", asked.display());
    install_script(&sandbox.scratch("stubs").join("systemctl"), &records);
    // Waiting until it could be run was a call too.
    std::fs::remove_file(&asked).expect("the call of the installing");
    let releases = release(&sandbox, "99.0.0", &NEW);

    let run = installation.update(&sandbox, &releases).await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    assert_new(&installation.contents(), &NEW);
    assert!(!asked.exists(), "the service manager was asked");
    assert!(!sandbox.control_path().exists(), "no daemon");
    assert_eq!(pid_lock_holder(&tray_lock(&sandbox)), PidLockHolder::Free);
    assert_eq!(started(&sandbox), [], "no tray");
    assert_eq!(
        text(&run.stdout),
        format!(
            "updated Keepster from {INSTALLED} to 99.0.0\n\
             the daemon's autostart is not installed, so no daemon was started\n\
             no tray is running or starts at login, so none was started\n"
        )
    );
}

#[tokio::test]
async fn up_to_date_it_removes_the_copies_an_earlier_update_left() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let releases = release(&sandbox, INSTALLED, &NEW);
    let before = installation.contents();
    for left in [
        "keepster.old-0123456789abcdef",
        "keepster-tray.old-0123456789abcdef",
    ] {
        std::fs::write(installation.files.directory.join(left), "previous").expect("a copy");
    }

    let run = installation.update(&sandbox, &releases).await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    let stdout = text(&run.stdout);
    assert!(stdout.contains("already up to date"), "{stdout}");
    assert_same_files(&installation.contents(), &before, &stdout);
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn with_the_service_manager_out_of_reach_the_update_is_undone() {
    let sandbox = Sandbox::new();
    // Without the stand-in service manager.
    let installation = fixture::Installation::new(&sandbox);
    installed_unit_running(&sandbox, &installation.directory.join("keepster"));
    let releases = release(&sandbox, "99.0.0", &NEW);
    let before = installation.contents();

    let run = installation.update(&sandbox, &releases).await;

    let stderr = text(&run.stderr);
    assert_eq!(run.status.code(), Some(1), "{stderr}");
    assert_same_files(&installation.contents(), &before, &stderr);
    assert!(
        stderr.starts_with(
            "keepster: the update to 99.0.0 was undone: the service manager did not restart the \
             daemon: "
        ),
        "{stderr}"
    );
    assert!(stderr.contains("systemctl"), "{stderr}");
    assert!(stderr.contains("daemon is not running"), "{stderr}");
    assert!(
        !stderr.contains("store_too_new"),
        "no new daemon was started: {stderr}"
    );
    assert_eq!(text(&run.stdout), "", "nothing is said to be updated");
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn without_a_runtime_directory_it_works_where_no_daemon_is_to_be_restarted() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let releases = release(&sandbox, "99.0.0", &NEW);
    let mut update = installation.command(&sandbox, &releases);
    update.env_remove("XDG_RUNTIME_DIR");

    let run = output(update).await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    assert_new(&installation.contents(), &NEW);
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn without_a_runtime_directory_a_daemon_to_restart_is_refused_before_anything_is_fetched() {
    // With nothing published, anything fetched first would be what is complained about.
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    installed_unit_running(&sandbox, &installation.program.keepster);
    let releases = format!("file://{}", sandbox.scratch("nothing-here").display());
    let before = installation.contents();
    let mut update = installation.command(&sandbox, &releases);
    update.env_remove("XDG_RUNTIME_DIR");

    let run = output(update).await;

    let stderr = text(&run.stderr);
    assert_eq!(run.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("--control-path <PATH>"), "{stderr}");
    assert!(stderr.ends_with("; nothing was changed\n"), "{stderr}");
    assert_same_files(&installation.contents(), &before, &stderr);
}
