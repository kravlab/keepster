//! `keepster update` where an earlier Update was broken off. The one killed is stood for by its marker and
//! its copies, written by hand with the version of the binary under test as the one it came from or went to.

use std::process::Output;

use super::*;
use crate::cli_update::broken_off::{OTHER, leave_aside, leave_marker};

/// An installation of the binary under test, whose daemon's autostart is installed, and what an Update
/// broken off left in it.
struct BrokenOff {
    /// Before the sandbox, as fields are dropped in this order: the daemon it kills is named by a file
    /// there.
    systemctl: Systemctl,
    installation: Installation,
    sandbox: Sandbox,
    /// The installation's files without what was left.
    installed: std::collections::BTreeMap<String, Vec<u8>>,
}

impl BrokenOff {
    /// An Update `from` a version `to` another, at `phase`, with the previous files `aside`.
    fn new(from: &str, to: &str, phase: &str, aside: &[(&str, &str)]) -> Self {
        let sandbox = Sandbox::new();
        let installation = Installation::new(&sandbox);
        let systemctl = Systemctl::new(&sandbox, &installation, false);
        let installed = installation.contents();
        let directory = &installation.files.directory;
        leave_marker(directory, from, to, phase);
        for (name, content) in aside {
            leave_aside(directory, name, content);
        }

        Self {
            systemctl,
            installation,
            sandbox,
            installed,
        }
    }

    /// Have the previous `keepster` kept aside be one that comes up as the daemon of [`OTHER`], and return
    /// what it holds.
    fn previous_comes_up(&self) -> String {
        let up = self.sandbox.scratch("records").join("up");
        let keepster = coming_up(&up);
        leave_aside(&self.installation.files.directory, "keepster", &keepster);
        answer_for_it(&self.sandbox, up, OTHER);

        keepster
    }

    /// Run `keepster update` with the further arguments `args`. Nothing is published, so anything fetched
    /// would be what is complained about.
    async fn update(&self, args: &[&str]) -> Output {
        let releases = format!("file://{}", self.sandbox.scratch("nothing-here").display());
        let mut update = self.installation.command(&self.sandbox, &releases);
        update.args(args).output().await.expect("it runs")
    }
}

/// The previous binaries of an Update, where nothing of them is run.
const PREVIOUS: [(&str, &str); 2] = [
    ("keepster", "#!/bin/sh\n# the previous keepster\n"),
    ("keepster-tray", "#!/bin/sh\n# the previous tray\n"),
];

/// What is said of an Update from [`OTHER`] that is finished.
fn finished() -> String {
    format!(
        "the update from {OTHER} to {INSTALLED} that was broken off was finished\n\
         the daemon was restarted, and is running {INSTALLED}\n\
         no tray is running or starts at login, so none was started\n\
         run `keepster update` again to look for a newer release\n"
    )
}

#[tokio::test]
async fn an_update_broken_off_once_the_files_were_replaced_is_finished() {
    let left = BrokenOff::new(OTHER, INSTALLED, "replacing", &PREVIOUS);

    let run = left.update(&[]).await;

    let stderr = text(&run.stderr);
    assert_eq!(run.status.code(), Some(0), "{stderr}");
    assert_eq!(text(&run.stdout), finished());
    assert_eq!(answering(&left.sandbox).await, INSTALLED);
    assert_eq!(left.systemctl.calls().len(), 2, "restarted once");
    assert_same_files(&left.installation.contents(), &left.installed, &stderr);
}

#[tokio::test]
async fn finishing_an_update_does_not_install_another_version_that_was_named() {
    let left = BrokenOff::new(OTHER, INSTALLED, "replacing", &PREVIOUS);

    let run = left.update(&["--version", "98.0.0"]).await;

    let stderr = text(&run.stderr);
    assert_eq!(run.status.code(), Some(1), "{stderr}");
    assert_eq!(text(&run.stdout), finished());
    assert_eq!(
        stderr,
        "keepster: Keepster 98.0.0 was not installed; run `keepster update --version 98.0.0` again\n"
    );
}

#[tokio::test]
async fn an_update_broken_off_between_its_files_is_put_back_said_so_and_the_one_asked_for_goes_on()
{
    let left = BrokenOff::new(INSTALLED, OTHER, "replacing", &PREVIOUS[1..]);

    // Naming the installed version, which needs nothing to be published.
    let run = left.update(&["--version", INSTALLED]).await;

    let stderr = text(&run.stderr);
    assert_eq!(run.status.code(), Some(0), "{stderr}");
    assert_eq!(
        text(&run.stdout),
        format!(
            "the update from {INSTALLED} to {OTHER} that was broken off was undone: the previous files \
             are back in place\n\
             Keepster {INSTALLED} is already installed; nothing was changed\n"
        )
    );
    assert_eq!(left.systemctl.calls(), Vec::<String>::new());
    let mut expected = left.installed.clone();
    expected.insert("keepster-tray".to_owned(), PREVIOUS[1].1.into());
    assert_same_files(&left.installation.contents(), &expected, &stderr);
}

/// What is said of an Update to `to` whose undoing was broken off, and is finished.
fn undone(to: &str, at_risk: bool) -> String {
    let at_risk = if at_risk {
        "; the new daemon may have started far enough that some Roots read as Unavailable \
         (`store_too_new`) until a later update succeeds"
    } else {
        ""
    };
    format!(
        "keepster: the update to {to} was undone: undoing it had been broken off; the previous binaries \
         are back in place, and the previous daemon is running{at_risk}\n"
    )
}

#[tokio::test]
async fn an_undoing_broken_off_after_keepster_was_put_back_is_finished_and_nothing_else() {
    let left = BrokenOff::new(INSTALLED, OTHER, "undoing", &PREVIOUS[1..]);

    let run = left.update(&[]).await;

    let stderr = text(&run.stderr);
    assert_eq!(run.status.code(), Some(1), "{stderr}");
    assert_eq!(stderr, undone(OTHER, false));
    assert_eq!(text(&run.stdout), "");
    assert_eq!(answering(&left.sandbox).await, INSTALLED);
    let mut expected = left.installed.clone();
    expected.insert("keepster-tray".to_owned(), PREVIOUS[1].1.into());
    assert_same_files(&left.installation.contents(), &expected, &stderr);
}

#[tokio::test]
async fn an_undoing_broken_off_before_keepster_was_put_back_is_finished() {
    let left = BrokenOff::new(OTHER, INSTALLED, "undoing", &PREVIOUS);
    let previous = left.previous_comes_up();

    let run = left.update(&[]).await;

    let stderr = text(&run.stderr);
    assert_eq!(run.status.code(), Some(1), "{stderr}");
    assert_eq!(stderr, undone(INSTALLED, true));
    assert_new(
        &left.installation.contents(),
        &[("keepster", &previous), PREVIOUS[1]],
    );
}

#[tokio::test]
async fn an_undoing_is_finished_without_a_daemon_that_is_no_longer_this_installations() {
    let left = BrokenOff::new(INSTALLED, OTHER, "undoing", &PREVIOUS[1..]);
    std::fs::remove_dir_all(left.sandbox.unit_dir()).expect("no unit any more");

    let run = left.update(&[]).await;

    let stderr = text(&run.stderr);
    assert_eq!(run.status.code(), Some(1), "{stderr}");
    assert_eq!(
        stderr,
        format!(
            "keepster: the update to {OTHER} was undone: undoing it had been broken off; the previous \
             binaries are back in place; the daemon's autostart is not installed, so the daemon was \
             left alone\n"
        )
    );
    assert_eq!(left.systemctl.calls(), Vec::<String>::new());
    assert_eq!(left.installation.contents().len(), 2, "nothing is left");
}

#[tokio::test]
async fn an_update_that_could_not_be_put_back_whole_is_put_back_by_the_next_one() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let systemctl = Systemctl::new(&sandbox, &installation, false);
    systemctl.hold_restarts();
    systemctl.refuse_next_restart();
    let releases = release(&sandbox, "99.0.0", &NEW);
    let before = installation.contents();
    let mut update = installation.command(&sandbox, &releases);
    update
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let update = update.spawn().expect("keepster update runs");
    systemctl.restart_begun().await;
    // A folder, which no file is renamed over.
    let tray = installation.files.directory.join("keepster-tray");
    std::fs::remove_file(&tray).expect("the new tray");
    std::fs::create_dir(&tray).expect("a folder in its place");
    systemctl.release_restarts();
    let first = update.wait_with_output().await.expect("its output");
    let stderr = text(&first.stderr);
    assert_eq!(first.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("could not be undone"), "{stderr}");
    std::fs::remove_dir(&tray).expect("the folder");

    let run = installation.update(&sandbox, &releases).await;

    let stderr = text(&run.stderr);
    assert_eq!(run.status.code(), Some(1), "{stderr}");
    assert_eq!(stderr, undone("99.0.0", true));
    assert_eq!(answering(&sandbox).await, INSTALLED);
    assert_same_files(&installation.contents(), &before, &stderr);
}

#[tokio::test]
async fn an_update_broken_off_whose_daemon_does_not_come_up_is_undone() {
    let left = BrokenOff::new(OTHER, INSTALLED, "replacing", &PREVIOUS);
    let previous = left.previous_comes_up();
    left.systemctl.refuse_next_restart();

    let run = left.update(&[]).await;

    let stderr = text(&run.stderr);
    assert_eq!(run.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.starts_with(&format!(
            "keepster: the update to {INSTALLED} was undone: the service manager did not restart the \
             daemon: "
        )),
        "{stderr}"
    );
    assert!(
        stderr.ends_with(
            "; the previous binaries are back in place, and the previous daemon is running\n"
        ),
        "{stderr}"
    );
    assert_new(
        &left.installation.contents(),
        &[("keepster", &previous), PREVIOUS[1]],
    );
}
