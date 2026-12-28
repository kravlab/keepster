//! `keepster update` while another Update of the same installation runs. That one is stood for by the
//! test's own lock on its marker, and by what it would have done to the installed files.

use std::path::Path;
use std::process::{Output, Stdio};

use super::INSTALLED;
use super::broken_off::{MARKER, OTHER, leave_aside, leave_marker};
use super::fixture::{Installation, NEW, assert_same_files, hold_archive, release};
use crate::cli_lifecycle::{Sandbox, eventually, install_copy};
use crate::cli_service::text;

/// What is said while another Update holds the marker.
const RUNNING: &str =
    "keepster: another update of this installation is running; nothing was changed\n";

/// Update `installation` to 99.0.0, doing `meanwhile` once the archive is being fetched.
async fn update_with_something_meanwhile<T>(
    sandbox: &Sandbox,
    installation: &Installation,
    meanwhile: impl FnOnce() -> T,
) -> (Output, T) {
    let releases = release(sandbox, "99.0.0", &NEW);
    let (fifo, archive) = hold_archive(sandbox, "99.0.0");
    // The sandbox's `TMPDIR`, which only the Update's temporary directory is ever in.
    let temporary = sandbox.scratch("r");
    let update = installation
        .command(sandbox, &releases)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("keepster update starts");
    eventually("the Update's temporary directory", || async {
        let mut entries = std::fs::read_dir(&temporary).expect("the TMPDIR");
        entries.next().map(drop)
    })
    .await;

    let done = meanwhile();
    // Waits for the Update to read it.
    tokio::task::spawn_blocking(move || std::fs::write(fifo, archive))
        .await
        .expect("no panic")
        .expect("the archive");
    let run = update.wait_with_output().await.expect("its output");

    (run, done)
}

#[tokio::test]
async fn beside_another_update_it_is_refused_before_anything_is_fetched() {
    // With nothing published, anything fetched first would be what is complained about.
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let releases = format!("file://{}", sandbox.scratch("nothing-here").display());
    let copy = installation.directory.join("keepster.old-0123456789abcdef");
    std::fs::write(copy, "previous").expect("the other's way back");
    let _other =
        keepster_service::lock_file(&installation.directory.join(MARKER)).expect("the marker");
    let before = installation.contents();

    let run = installation.update(&sandbox, &releases).await;

    let stderr = text(&run.stderr);
    assert_eq!(run.status.code(), Some(5), "{stderr}");
    assert_eq!(stderr, RUNNING);
    assert_same_files(&installation.contents(), &before, &stderr);
}

#[tokio::test]
async fn another_update_that_began_during_the_download_is_not_disturbed() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let before = installation.contents();
    let marker = installation.directory.join(MARKER);

    let (run, _other) = update_with_something_meanwhile(&sandbox, &installation, || {
        keepster_service::lock_file(&marker).expect("the marker")
    })
    .await;

    let stderr = text(&run.stderr);
    assert_eq!(run.status.code(), Some(5), "{stderr}");
    assert_eq!(stderr, RUNNING);
    let mut contents = installation.contents();
    assert!(contents.remove(MARKER).is_some(), "the other's marker");
    assert_same_files(&contents, &before, &stderr);
}

#[tokio::test]
async fn what_another_update_broken_off_during_the_download_left_is_kept() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);

    let (run, left) = update_with_something_meanwhile(&sandbox, &installation, || {
        leave_marker(&installation.directory, INSTALLED, OTHER, "replacing");
        leave_aside(&installation.directory, "keepster-tray", "#!/bin/sh\n");
        installation.contents()
    })
    .await;

    let stderr = text(&run.stderr);
    assert_eq!(run.status.code(), Some(5), "{stderr}");
    assert_eq!(
        stderr,
        "keepster: another update of this installation was broken off meanwhile; run `keepster update` \
         again; nothing was changed\n"
    );
    assert_same_files(&installation.contents(), &left, &stderr);
}

#[tokio::test]
async fn a_keepster_another_update_put_in_place_during_the_download_is_not_replaced() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let before = installation.contents();
    let keepster = installation.directory.join("keepster");

    // The same program again, as another file, is another one all the same.
    let (run, ()) = update_with_something_meanwhile(&sandbox, &installation, || {
        install_copy(Path::new(env!("CARGO_BIN_EXE_keepster")), &keepster);
    })
    .await;

    let stderr = text(&run.stderr);
    assert_eq!(run.status.code(), Some(5), "{stderr}");
    assert_eq!(
        stderr,
        "keepster: another `keepster` was put in place here meanwhile; run `keepster update` again; \
         nothing was changed\n"
    );
    assert_same_files(&installation.contents(), &before, &stderr);
}
