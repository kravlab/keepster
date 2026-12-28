//! `keepster update` beside a tray that is running or starts at login: it is replaced by the release's.

#[cfg(target_os = "linux")]
use keepster_service::autostart::tray::desktop_entry;
#[cfg(target_os = "linux")]
use keepster_service::{PidLockHolder, pid_lock_holder};

#[cfg(target_os = "linux")]
use super::output;
use super::{Installation, assert_new};
use crate::cli_lifecycle::Sandbox;
use crate::cli_service::text;
use crate::cli_service::tray_replacement::{STAND_IN_TRAY, new_tray, old_tray, started, tray_lock};
use crate::cli_update::fixture::{NEW, release};

/// A release's `keepster-tray` that is the stand-in tray.
fn new_tray_binary() -> String {
    format!("#!/bin/sh\nexec '{STAND_IN_TRAY}'\n")
}

/// Write `text` as `sandbox`'s autostart entry of the tray, and return where it is.
#[cfg(target_os = "linux")]
fn write_entry(sandbox: &Sandbox, text: &str) -> std::path::PathBuf {
    let entry = sandbox.tray_entry();
    std::fs::create_dir_all(entry.parent().expect("a parent")).expect("its directory");
    std::fs::write(&entry, text).expect("the entry");
    entry
}

/// Write an autostart entry of the tray that is the person's own, not what `keepster install` writes, and
/// that runs the tray of `installation`; return where it is and what it holds.
#[cfg(target_os = "linux")]
fn own_entry(sandbox: &Sandbox, installation: &Installation) -> (std::path::PathBuf, String) {
    let tray = installation.files.directory.join("keepster-tray");
    let text = format!("[Desktop Entry]\n# mine\nExec=\"{}\"\n", tray.display());

    (write_entry(sandbox, &text), text)
}

#[tokio::test]
async fn a_running_tray_is_ended_and_the_new_one_holds_the_lock() {
    use std::os::unix::process::ExitStatusExt;

    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let (mut old, old_pid) = old_tray(&sandbox, false).await;
    let tray = new_tray_binary();
    let binaries = [NEW[0], ("keepster-tray", tray.as_str())];
    let releases = release(&sandbox, "99.0.0", &binaries);

    let run = installation.update(&sandbox, &releases).await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    let ended = old.wait().await.expect("the old tray is reaped");
    assert_eq!(ended.signal(), Some(15), "asked to end: {ended}");
    let new = new_tray(&tray_lock(&sandbox), Some(old_pid)).await;
    assert_eq!(started(&sandbox), [old_pid, new.0], "one new tray");
    assert_new(&installation.contents(), &binaries);
    assert!(!sandbox.tray_entry().exists(), "no entry is written");
    let stdout = text(&run.stdout);
    assert!(stdout.contains("the new tray was started"), "{stdout}");
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_tray_that_starts_at_login_is_started_and_its_entry_is_as_it_was() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let (entry, written) = own_entry(&sandbox, &installation);
    let tray = new_tray_binary();
    let releases = release(&sandbox, "99.0.0", &[NEW[0], ("keepster-tray", &tray)]);

    let run = installation.update(&sandbox, &releases).await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    let new = new_tray(&tray_lock(&sandbox), None).await;
    assert_eq!(started(&sandbox), [new.0], "started once");
    assert_eq!(std::fs::read_to_string(&entry).expect("the entry"), written);
}

/// What an Update says of the tray where its autostart runs the one at `another`.
#[cfg(target_os = "linux")]
fn another_installations_tray(another: &std::path::Path) -> String {
    format!(
        "the tray's autostart runs another Keepster, {}, so no tray was ended or started\n",
        another.display()
    )
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn the_tray_of_another_installation_is_left_running_and_that_is_said() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let (mut old, old_pid) = old_tray(&sandbox, false).await;
    // The autostart runs the tray that is running, which is not the one beside the `keepster` updated.
    let another = sandbox.scratch("old").join("keepster-tray");
    let written = desktop_entry(&another);
    let entry = write_entry(&sandbox, &written);
    let releases = release(&sandbox, "99.0.0", &NEW);

    let run = installation.update(&sandbox, &releases).await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    assert_new(&installation.contents(), &NEW);
    assert!(old.try_wait().expect("its status").is_none(), "it runs on");
    assert_eq!(
        pid_lock_holder(&tray_lock(&sandbox)),
        PidLockHolder::Held { pid: Some(old_pid) }
    );
    assert_eq!(started(&sandbox), [old_pid], "no new tray was started");
    assert_eq!(std::fs::read_to_string(&entry).expect("the entry"), written);
    let stdout = text(&run.stdout);
    assert!(
        stdout.ends_with(&another_installations_tray(&another)),
        "{stdout}"
    );
}

#[tokio::test]
async fn a_tray_that_will_not_end_is_named_and_the_update_stands() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let (mut old, old_pid) = old_tray(&sandbox, true).await;
    let releases = release(&sandbox, "99.0.0", &NEW);

    let run = installation.update(&sandbox, &releases).await;

    let stderr = text(&run.stderr);
    assert_eq!(run.status.code(), Some(1), "{stderr}");
    assert_new(&installation.contents(), &NEW);
    assert!(text(&run.stdout).contains("to 99.0.0"), "it is updated");
    assert_eq!(
        stderr,
        format!(
            "keepster: the tray running now (pid {old_pid}) could not be ended within 5s, and goes on \
             as the previous release; quit it, then start `keepster-tray` again\n"
        )
    );
    assert!(old.try_wait().expect("its status").is_none(), "it runs on");
    assert_eq!(started(&sandbox), [old_pid], "no new tray was started");
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn without_a_graphical_session_a_running_tray_is_left_alone_and_that_is_said() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let (mut old, old_pid) = old_tray(&sandbox, false).await;
    let releases = release(&sandbox, "99.0.0", &NEW);
    let mut update = installation.command(&sandbox, &releases);
    update.env_remove("DISPLAY");

    let run = output(update).await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    assert_new(&installation.contents(), &NEW);
    assert!(old.try_wait().expect("its status").is_none(), "it runs on");
    assert_eq!(
        pid_lock_holder(&tray_lock(&sandbox)),
        PidLockHolder::Held { pid: Some(old_pid) }
    );
    assert_eq!(started(&sandbox), [old_pid], "no new tray was started");
    let stdout = text(&run.stdout);
    assert!(
        stdout.ends_with(
            "there is no graphical session now, so no tray was started; one already running was left \
             alone, and goes on as the previous release until it is quit\n"
        ),
        "{stdout}"
    );
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn without_a_graphical_session_a_tray_not_running_is_left_to_the_next_login() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    own_entry(&sandbox, &installation);
    let releases = release(&sandbox, "99.0.0", &NEW);
    let mut update = installation.command(&sandbox, &releases);
    update.env_remove("DISPLAY");

    let run = output(update).await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    assert_eq!(started(&sandbox), [], "no tray was started");
    let stdout = text(&run.stdout);
    assert!(
        stdout.ends_with(
            "there is no graphical session now, so the tray starts at the next graphical login\n"
        ),
        "{stdout}"
    );
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn without_a_runtime_directory_another_installations_tray_is_still_told_apart() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let another = sandbox.scratch("another").join("keepster-tray");
    write_entry(&sandbox, &desktop_entry(&another));
    let releases = release(&sandbox, "99.0.0", &NEW);
    let mut update = installation.command(&sandbox, &releases);
    update.env_remove("XDG_RUNTIME_DIR");

    let run = output(update).await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    assert_eq!(started(&sandbox), [], "no tray was started");
    let stdout = text(&run.stdout);
    assert!(
        stdout.ends_with(&another_installations_tray(&another)),
        "{stdout}"
    );
}

/// What an Update says of the tray where there is no runtime directory to look for one in.
#[cfg(target_os = "linux")]
const RUNNING_UNKNOWN: &str = "whether a tray is running could not be told, for lack of a per-user \
     runtime directory, so none was ended or started; one that is running goes on as the previous \
     release until it is quit\n";

#[cfg(target_os = "linux")]
#[tokio::test]
async fn without_a_runtime_directory_a_running_tray_is_not_said_to_be_absent() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let (mut old, old_pid) = old_tray(&sandbox, false).await;
    let releases = release(&sandbox, "99.0.0", &NEW);
    let mut update = installation.command(&sandbox, &releases);
    update.env_remove("XDG_RUNTIME_DIR");

    let run = output(update).await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    assert!(old.try_wait().expect("its status").is_none(), "it runs on");
    assert_eq!(started(&sandbox), [old_pid], "no new tray was started");
    let stdout = text(&run.stdout);
    assert!(stdout.ends_with(RUNNING_UNKNOWN), "{stdout}");
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn without_a_runtime_directory_no_tray_is_started_for_an_autostart_entry() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let (entry, written) = own_entry(&sandbox, &installation);
    let releases = release(&sandbox, "99.0.0", &NEW);
    let mut update = installation.command(&sandbox, &releases);
    update.env_remove("XDG_RUNTIME_DIR");

    let run = output(update).await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    let stdout = text(&run.stdout);
    assert!(stdout.ends_with(RUNNING_UNKNOWN), "{stdout}");
    assert_eq!(started(&sandbox), [], "no tray was started");
    assert_eq!(std::fs::read_to_string(&entry).expect("the entry"), written);
}
