//! Which `keepster` the daemon's unit runs: the daemon of another installation is left alone, and that of
//! this one, however the unit names it, is restarted.

use super::*;

/// Have the unit of `sandbox`, already installed and enabled, run `program` instead.
fn unit_runs(sandbox: &Sandbox, program: &Path) {
    let unit = sandbox.unit_dir().join("keepster.service");
    std::fs::write(unit, keepster_service::autostart::systemd_unit(program)).expect("the unit");
}

/// Another installation's `keepster`, as a file of `sandbox` nothing runs.
fn another_keepster(sandbox: &Sandbox) -> PathBuf {
    let another = sandbox.scratch("another").join("keepster");
    std::fs::write(&another, "#!/bin/sh\n").expect("another keepster");
    another
}

/// What a person is told of an Update to 99.0.0 that leaves the daemon of `another` alone, up to what
/// is said of the tray.
fn left_alone(another: &Path) -> String {
    format!(
        "updated Keepster from {INSTALLED} to 99.0.0\n\
         the daemon's autostart runs another Keepster, {}, so that daemon was left alone\n",
        another.display()
    )
}

#[tokio::test]
async fn the_daemon_of_another_installation_is_left_alone() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let systemctl = Systemctl::new(&sandbox, &installation, false);
    let another = another_keepster(&sandbox);
    unit_runs(&sandbox, &another);
    let releases = release(&sandbox, "99.0.0", &NEW);

    let run = installation.update(&sandbox, &releases).await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    assert_eq!(
        text(&run.stdout),
        format!(
            "{}no tray is running or starts at login, so none was started\n",
            left_alone(&another)
        )
    );
    assert_eq!(systemctl.calls(), Vec::<String>::new());
    assert_new(&installation.contents(), &NEW);
}

#[tokio::test]
async fn without_a_runtime_directory_another_installations_daemon_is_no_reason_to_refuse() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let systemctl = Systemctl::new(&sandbox, &installation, false);
    let another = another_keepster(&sandbox);
    unit_runs(&sandbox, &another);
    let releases = release(&sandbox, "99.0.0", &NEW);
    let mut update = installation.command(&sandbox, &releases);
    update.env_remove("XDG_RUNTIME_DIR");

    let run = update.output().await.expect("keepster update runs");

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    let stdout = text(&run.stdout);
    assert!(stdout.starts_with(&left_alone(&another)), "{stdout}");
    assert_eq!(systemctl.calls(), Vec::<String>::new());
    assert_new(&installation.contents(), &NEW);
}

#[tokio::test]
async fn a_unit_naming_this_installation_through_a_link_has_its_daemon_restarted() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let systemctl = Systemctl::new(&sandbox, &installation, false);
    let link = sandbox.scratch("linked").join("keepster");
    std::os::unix::fs::symlink(&installation.program.keepster, &link).expect("a link");
    unit_runs(&sandbox, &link);
    let up = sandbox.scratch("records").join("up");
    let keepster = coming_up(&up);
    answer_for_it(&sandbox, up, "99.0.0");
    let releases = release(&sandbox, "99.0.0", &[("keepster", &keepster), NEW[1]]);

    let run = installation.update(&sandbox, &releases).await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    let stdout = text(&run.stdout);
    assert!(
        stdout.contains("the daemon was restarted, and is running 99.0.0\n"),
        "{stdout}"
    );
    assert_eq!(
        systemctl.calls(),
        [
            "--user reset-failed keepster.service",
            "--user restart keepster.service"
        ]
    );
}
