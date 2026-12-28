//! An interrupt from the terminal once an Update has begun replacing files: it waits for the confirmation
//! or the rollback, so it must not reach the service manager either.

use std::process::{Output, Stdio};

use tokio::process::Command;

use super::*;
use crate::cli_update::broken_off::{OTHER, leave_aside, leave_marker};

/// Send `SIGINT` to every process of the group `group`, as a terminal does on Ctrl-C.
fn interrupt_group(group: u32) {
    let sent = std::process::Command::new("kill")
        .args(["-s", "INT", "--", &format!("-{group}")])
        .status()
        .expect("kill runs");
    assert!(sent.success(), "the group was not signalled");
}

/// Run `update`, interrupt it as a terminal does while its restart of the daemon is held by `systemctl`,
/// let that go on, and return what came of it.
async fn interrupted_during_the_restart(mut update: Command, systemctl: &Systemctl) -> Output {
    systemctl.hold_restarts();
    // A group of its own, as a shell gives a command, so the interrupt misses the test runner.
    update
        .process_group(0)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let update = update.spawn().expect("keepster update runs");
    let group = update.id().expect("running");
    systemctl.restart_begun().await;

    interrupt_group(group);
    systemctl.release_restarts();
    update.wait_with_output().await.expect("its output")
}

#[tokio::test]
async fn an_interrupt_leaves_an_update_broken_off_before_to_be_finished_too() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let systemctl = Systemctl::new(&sandbox, &installation, false);
    let before = installation.contents();
    let directory = &installation.files.directory;
    leave_marker(directory, OTHER, INSTALLED, "replacing");
    leave_aside(directory, "keepster", "#!/bin/sh\n");
    let update = installation.command(&sandbox, "file:///nothing-is-fetched");

    let run = interrupted_during_the_restart(update, &systemctl).await;

    let stderr = text(&run.stderr);
    assert_eq!(run.status.code(), Some(0), "{stderr}");
    assert!(
        text(&run.stdout).contains("that was broken off was finished\n"),
        "{}",
        text(&run.stdout)
    );
    assert_same_files(&installation.contents(), &before, &stderr);
}

#[tokio::test]
async fn an_interrupt_of_the_terminal_during_the_restart_leaves_it_to_confirm_the_update() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let systemctl = Systemctl::new(&sandbox, &installation, false);
    let up = sandbox.scratch("records").join("up");
    let keepster = coming_up(&up);
    answer_for_it(&sandbox, up, "99.0.0");
    let binaries = [("keepster", keepster.as_str()), NEW[1]];
    let releases = release(&sandbox, "99.0.0", &binaries);
    let update = installation.command(&sandbox, &releases);

    let run = interrupted_during_the_restart(update, &systemctl).await;

    let stderr = text(&run.stderr);
    assert_eq!(run.status.code(), Some(0), "{stderr}");
    assert!(
        text(&run.stdout).contains("the daemon was restarted, and is running 99.0.0\n"),
        "{}",
        text(&run.stdout)
    );
    assert_new(&installation.contents(), &binaries);
}
