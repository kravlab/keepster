//! `keepster install` over an installation an Update left copies in (ADR 0015), with the installation and
//! the stand-in service manager of [`tray_replacement`](super::tray_replacement).

use std::process::Output;

use tokio::process::Child;

use super::tray_replacement::Installation;
use super::{installed_unit, text};
use crate::cli_lifecycle::Sandbox;
use crate::cli_update::INSTALLED;
use crate::cli_update::broken_off::{MARKER, OTHER, leave_aside, leave_marker};
use crate::cli_update::fixture;

/// An installation with a daemon that answers, and the copies an Update kept aside.
struct Left {
    sandbox: Sandbox,
    installation: Installation,
    files: fixture::Installation,
    _daemon: Option<Child>,
}

impl Left {
    /// One whose daemon answers.
    async fn new() -> Self {
        let mut left = Self::without_a_daemon();
        installed_unit(&left.sandbox);
        left._daemon = Some(left.sandbox.daemon().await);

        left
    }

    /// One whose daemon never comes up.
    fn without_a_daemon() -> Self {
        let sandbox = Sandbox::new();
        let installation = Installation::new(&sandbox);
        let directory = installation.keepster.parent().expect("its directory");
        for name in ["keepster", "keepster-tray"] {
            leave_aside(directory, name, "#!/bin/sh\n");
        }

        Self {
            files: fixture::Installation {
                directory: directory.to_owned(),
            },
            sandbox,
            installation,
            _daemon: None,
        }
    }

    /// Run `keepster install`, with no tray to start.
    async fn install(&self) -> Output {
        self.installation
            .command(&self.sandbox, &["install", "--no-tray"])
            .output()
            .await
            .expect("keepster install runs")
    }

    /// The names of the installation's files.
    fn names(&self) -> Vec<String> {
        self.files.contents().into_keys().collect()
    }
}

#[tokio::test]
async fn install_removes_the_copies_updates_kept_aside_and_nothing_else() {
    let left = Left::new().await;
    for name in ["keepster.old", "another.old-0123456789abcdef"] {
        std::fs::write(left.files.directory.join(name), "left").expect("a file");
    }

    let run = left.install().await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    assert_eq!(
        left.names(),
        [
            "another.old-0123456789abcdef",
            "keepster",
            "keepster-tray",
            "keepster.old"
        ]
    );
}

#[tokio::test]
async fn the_copies_stay_when_the_daemon_does_not_come_up() {
    let left = Left::without_a_daemon();
    let before = left.names();

    let run = left.install().await;

    assert_eq!(run.status.code(), Some(1), "{}", text(&run.stderr));
    assert_eq!(left.names(), before);
}

#[tokio::test]
async fn install_clears_nothing_beside_an_update_that_runs() {
    let left = Left::new().await;
    let marker = left.files.directory.join(MARKER);
    let _update = keepster_service::lock_file(&marker).expect("the marker");
    let before = left.names();

    let run = left.install().await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    assert_eq!(left.names(), before);
}

#[tokio::test]
async fn install_ends_an_update_that_was_broken_off_once_its_files_were_replaced_and_a_stale_one() {
    for (from, to, phase) in [
        (OTHER, INSTALLED, "replacing"),
        ("0.0.7", "0.0.8", "replacing"),
        ("0.0.7", "0.0.8", "undoing"),
    ] {
        let left = Left::new().await;
        leave_marker(&left.files.directory, from, to, phase);

        let run = left.install().await;

        let stderr = text(&run.stderr);
        assert_eq!(run.status.code(), Some(0), "{stderr}");
        assert_eq!(stderr, "", "from {from} to {to}, {phase}");
        assert_eq!(
            left.names(),
            ["keepster", "keepster-tray"],
            "{from} {phase}"
        );
    }
}

#[tokio::test]
async fn install_leaves_an_update_that_was_broken_off_half_way_to_keepster_update_and_says_so() {
    for (from, to, phase) in [
        (INSTALLED, OTHER, "replacing"),
        (INSTALLED, OTHER, "undoing"),
        (OTHER, INSTALLED, "undoing"),
    ] {
        let left = Left::new().await;
        leave_marker(&left.files.directory, from, to, phase);
        let before = left.names();

        let run = left.install().await;

        let stderr = text(&run.stderr);
        assert_eq!(run.status.code(), Some(0), "{stderr}");
        assert_eq!(
            stderr,
            format!(
                "keepster: an update to {to} was broken off; `keepster update` finishes or undoes it\n"
            )
        );
        assert_eq!(left.names(), before, "from {from} to {to}, {phase}");
    }
}
