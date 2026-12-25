//! `keepster update` (ADR 0015), against releases faked in a folder of GitHub's layout. The installation
//! it updates is a copy of the binary under test with a stand-in `keepster-tray` beside it, in a
//! sandbox directory, so no binary the suite runs is ever replaced, and nothing is asked of the network.
//!
//! Unix only, as the sandbox is.
#![cfg(unix)]

mod fixture;

use std::os::unix::fs::PermissionsExt;

use crate::cli_lifecycle::Sandbox;
#[cfg(target_os = "linux")]
use crate::cli_service::installed_unit;
use crate::cli_service::text;
use fixture::{Installation, NEW, latest_sums, release};

/// This build's version: what the installation under test is.
const INSTALLED: &str = env!("CARGO_PKG_VERSION");

#[tokio::test]
async fn a_newer_release_replaces_both_binaries_and_says_from_which_to_which() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let releases = release(&sandbox, "99.0.0", &NEW);

    let run = installation.update(&sandbox, &releases).await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    let contents = installation.contents();
    for (binary, content) in NEW {
        assert_eq!(contents[binary], content.as_bytes(), "{binary}");
        assert!(installation.is_executable(binary), "{binary}");
    }
    let stdout = text(&run.stdout);
    assert!(
        stdout.contains(&format!("from {INSTALLED} to 99.0.0")),
        "{stdout}"
    );
}

/// Run `keepster update` in `installation` against `releases`, and expect it to exit with `code`, to
/// say each of `words` and to change nothing.
async fn expect_unchanged(
    sandbox: &Sandbox,
    installation: &Installation,
    releases: &str,
    code: i32,
    words: &[&str],
) {
    let before = installation.contents();

    let run = installation.update(sandbox, releases).await;

    let said = format!("{}{}", text(&run.stdout), text(&run.stderr));
    assert_eq!(run.status.code(), Some(code), "{said}");
    for word in words {
        assert!(said.contains(word), "{word}: {said}");
    }
    assert_eq!(installation.contents(), before, "{said}");
}

#[tokio::test]
async fn with_the_latest_release_installed_it_says_so_and_changes_nothing() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let releases = release(&sandbox, INSTALLED, &NEW);

    expect_unchanged(
        &sandbox,
        &installation,
        &releases,
        0,
        &["already up to date", INSTALLED],
    )
    .await;
}

#[tokio::test]
async fn a_latest_release_older_than_the_installed_one_changes_nothing() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let releases = release(&sandbox, "0.0.1", &NEW);

    expect_unchanged(
        &sandbox,
        &installation,
        &releases,
        0,
        &["newer than the latest release", "nothing was changed"],
    )
    .await;
}

#[tokio::test]
async fn an_archive_that_does_not_match_its_checksum_is_refused() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let releases = release(&sandbox, "99.0.0", &NEW);
    let latest = latest_sums(&sandbox);
    let sums = std::fs::read_to_string(&latest).expect("the checksums");
    let (_, file) = sums.split_once(' ').expect("a line");
    std::fs::write(latest, format!("{} {file}", "0".repeat(64))).expect("another checksum");

    expect_unchanged(
        &sandbox,
        &installation,
        &releases,
        1,
        &["does not match its checksum", "nothing was changed"],
    )
    .await;
}

#[tokio::test]
async fn an_unreachable_releases_root_is_named_with_the_reason() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let releases = format!("file://{}", sandbox.scratch("nothing-here").display());

    expect_unchanged(
        &sandbox,
        &installation,
        &releases,
        1,
        &[
            &format!("keepster: could not fetch {releases}/latest/download/SHA256SUMS: "),
            "nothing was changed",
        ],
    )
    .await;
}

#[tokio::test]
async fn a_releases_root_that_is_neither_https_nor_a_file_is_refused() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);

    expect_unchanged(
        &sandbox,
        &installation,
        "http://example.com/releases",
        1,
        &["https:// or file://", "nothing was changed"],
    )
    .await;
}

#[tokio::test]
async fn an_installation_directory_that_is_not_writable_is_refused_before_anything_is_fetched() {
    // With nothing published, anything fetched first would be what is complained about.
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let releases = format!("file://{}", sandbox.scratch("nothing-here").display());
    let mode = |mode| {
        let permissions = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(&installation.directory, permissions).expect("its mode");
    };
    mode(0o555);

    let run = installation.update(&sandbox, &releases).await;
    mode(0o755);

    assert_eq!(run.status.code(), Some(1), "{}", text(&run.stderr));
    let stderr = text(&run.stderr);
    assert!(
        stderr.contains(&format!(
            "the installation directory {} is not writable",
            installation.directory.display()
        )),
        "{stderr}"
    );
}

#[tokio::test]
async fn a_tray_that_was_never_installed_is_not_added() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    std::fs::remove_file(installation.directory.join("keepster-tray")).expect("no tray");
    let releases = release(&sandbox, "99.0.0", &NEW);

    let run = installation.update(&sandbox, &releases).await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    let contents = installation.contents();
    assert_eq!(contents["keepster"], NEW[0].1.as_bytes());
    assert!(!contents.contains_key("keepster-tray"));
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn it_starts_neither_a_daemon_nor_a_tray_even_with_autostart_installed() {
    let sandbox = Sandbox::new();
    installed_unit(&sandbox);
    let installation = Installation::new(&sandbox);
    let started = sandbox.scratch("records").join("started");
    let records = format!("#!/bin/sh\necho \"$0 $*\" >> '{}'\n", started.display());
    let releases = release(
        &sandbox,
        "99.0.0",
        &[("keepster", &records), ("keepster-tray", &records)],
    );

    let run = installation.update(&sandbox, &releases).await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    assert!(
        !text(&run.stderr).contains("asking the service manager"),
        "{}",
        text(&run.stderr)
    );
    assert!(!sandbox.control_path().exists(), "no daemon");
    let tray_lock = sandbox
        .control_path()
        .with_file_name(keepster_service::TRAY_PID_FILE);
    assert!(!tray_lock.exists(), "no tray");
    assert!(!started.exists(), "neither new binary was run");
}
