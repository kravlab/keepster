//! `keepster update --version`: the release it names, rather than the latest, against a releases
//! folder holding several.

use super::fixture::{Installation, NEW, assert_holds, release};
use super::{INSTALLED, expect_unchanged_with};
use crate::cli_lifecycle::Sandbox;
use crate::cli_service::text;

#[tokio::test]
async fn a_named_newer_release_is_installed_from_its_own_folder_not_from_latest() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    release(&sandbox, "98.0.0", &NEW);
    let releases = release(
        &sandbox,
        "99.0.0",
        &[("keepster", "the latest"), ("keepster-tray", "the latest")],
    );

    let run = installation
        .update_with(&sandbox, &releases, &["--version", "98.0.0"])
        .await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    let contents = installation.contents();
    for (binary, content) in NEW {
        assert_holds(&contents, binary, content);
    }
    let stdout = text(&run.stdout);
    assert!(stdout.contains("to 98.0.0"), "{stdout}");
}

#[tokio::test]
async fn a_named_release_that_does_not_exist_is_said_so_and_changes_nothing() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let releases = release(&sandbox, "99.0.0", &NEW);

    expect_unchanged_with(
        &sandbox,
        &installation,
        &releases,
        &["--version", "98.0.0"],
        4,
        &[&format!(
            "keepster: there is no release 98.0.0: could not fetch \
             {releases}/download/v98.0.0/SHA256SUMS: "
        )],
    )
    .await;
}

#[tokio::test]
async fn a_named_release_under_a_root_that_does_not_exist_is_not_said_to_be_missing() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let root = sandbox.scratch("nothing-here").join("no-such-folder");
    let releases = format!("file://{}", root.display());

    expect_unchanged_with(
        &sandbox,
        &installation,
        &releases,
        &["--version", "98.0.0"],
        1,
        &[
            &format!("keepster: could not fetch {releases}/download/v98.0.0/SHA256SUMS: "),
            "; nothing was changed\n",
        ],
    )
    .await;
}

#[tokio::test]
async fn naming_the_installed_version_says_so_and_fetches_nothing() {
    // With nothing published, anything fetched would be what is complained about.
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let releases = format!("file://{}", sandbox.scratch("nothing-here").display());

    let run = expect_unchanged_with(
        &sandbox,
        &installation,
        &releases,
        &["--version", INSTALLED],
        0,
        &[],
    )
    .await;

    assert_eq!(
        text(&run.stdout),
        format!("Keepster {INSTALLED} is already installed; nothing was changed\n")
    );
}

#[tokio::test]
async fn the_installed_version_with_other_build_metadata_is_looked_up() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let releases = release(&sandbox, INSTALLED, &NEW);
    let typed = format!("{INSTALLED}+typo");

    expect_unchanged_with(
        &sandbox,
        &installation,
        &releases,
        &["--version", &typed],
        4,
        &[&format!("keepster: there is no release {typed}: ")],
    )
    .await;
}

#[tokio::test]
async fn an_older_release_that_does_not_exist_is_said_so_and_asks_for_no_consent() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let releases = release(&sandbox, "99.0.0", &NEW);

    let run = expect_unchanged_with(
        &sandbox,
        &installation,
        &releases,
        &["--version", "0.0.1"],
        4,
        &["there is no release 0.0.1"],
    )
    .await;

    let stderr = text(&run.stderr);
    assert!(!stderr.contains("--yes"), "{stderr}");
}

#[tokio::test]
async fn consent_where_none_is_needed_leaves_an_older_latest_release_uninstalled() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let releases = release(&sandbox, "0.0.1", &NEW);

    let run = expect_unchanged_with(&sandbox, &installation, &releases, &["--yes"], 0, &[]).await;

    assert_eq!(
        text(&run.stdout),
        format!(
            "this Keepster, {INSTALLED}, is newer than the latest release, 0.0.1; nothing was \
             changed\n"
        )
    );
    assert_eq!(text(&run.stderr), "");
}

/// What a person is told of going back to the release `0.0.1`.
fn older_warning() -> String {
    format!(
        "Keepster 0.0.1 is older than the installed {INSTALLED}: history written in a newer store \
         or Segment format stays unreadable to it"
    )
}

/// Publish the release `0.0.1`, and after it a latest one holding other contents, so that only the
/// older one's own folder leads to it, and return the releases' URL.
fn older_release(sandbox: &Sandbox) -> String {
    release(sandbox, "0.0.1", &NEW);
    release(
        sandbox,
        "99.0.0",
        &[("keepster", "the latest"), ("keepster-tray", "the latest")],
    )
}

#[tokio::test]
async fn an_older_release_without_consent_is_warned_of_and_refused() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let releases = older_release(&sandbox);

    let run = expect_unchanged_with(
        &sandbox,
        &installation,
        &releases,
        &["--version", "0.0.1"],
        2,
        &[],
    )
    .await;

    assert_eq!(
        text(&run.stderr),
        format!(
            "keepster: {}; nothing was changed. Pass --yes as well to confirm\n",
            older_warning()
        )
    );
}

#[tokio::test]
async fn an_older_release_with_consent_is_warned_of_and_installed() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let releases = older_release(&sandbox);

    let run = installation
        .update_with(&sandbox, &releases, &["--version", "0.0.1", "--yes"])
        .await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    assert_eq!(
        text(&run.stderr),
        format!("keepster: {}\n", older_warning())
    );
    let contents = installation.contents();
    for (binary, content) in NEW {
        assert_holds(&contents, binary, content);
    }
    let stdout = text(&run.stdout);
    assert!(
        stdout.contains(&format!("from {INSTALLED} to 0.0.1")),
        "{stdout}"
    );
}
