//! When what Updates left is cleared, and when it stays.

use std::path::PathBuf;

use super::*;

/// The name of a previous `keepster` kept aside.
const COPY: &str = "keepster.old-0123456789abcdef";

/// An installation of a stand-in `keepster` holding also the files `names`.
fn installation(names: &[&str]) -> (tempfile::TempDir, Installation) {
    let directory = tempfile::tempdir().expect("a directory");
    let keepster = directory.path().join("keepster");
    for path in names
        .iter()
        .map(|name| directory.path().join(name))
        .chain([keepster.clone()])
    {
        std::fs::write(path, "a file").expect("a file");
    }
    let installation = Installation::of(&keepster).expect("an installation");

    (directory, installation)
}

/// Where the copy [`COPY`] of `installation` is.
fn copy(installation: &Installation) -> PathBuf {
    installation.directory().join(COPY)
}

#[test]
fn copies_nobody_needs_are_cleared_with_the_marker_made_for_it() {
    let (_directory, installation) = installation(&[COPY]);

    clear_moved_aside(&installation);

    assert!(!copy(&installation).exists());
    assert!(!Marker::is_in(installation.directory()));
}

#[cfg(unix)]
#[test]
fn with_nothing_to_clear_the_directory_is_not_touched() {
    let (directory, installation) = installation(&[]);
    let opened = std::fs::File::open(directory.path()).expect("the directory");
    let long_ago = std::time::UNIX_EPOCH;
    opened.set_modified(long_ago).expect("its time");

    clear_moved_aside(&installation);

    let modified = opened.metadata().and_then(|it| it.modified());
    assert_eq!(modified.expect("its time"), long_ago, "a marker was made");
}

#[test]
fn copies_stay_while_another_process_holds_the_marker() {
    let (_directory, installation) = installation(&[COPY]);
    let _held = Marker::lock(installation.directory()).expect("the marker");

    clear_moved_aside(&installation);

    assert!(copy(&installation).exists());
}

#[test]
fn copies_stay_while_an_update_is_recorded_as_unfinished() {
    let (_directory, installation) = installation(&[COPY]);
    let mut marker = Marker::lock(installation.directory()).expect("the marker");
    marker
        .record(&Record {
            from: INSTALLED.parse().expect("a version"),
            to: Version::new(99, 0, 0),
            newer: true,
            suffix: "0123456789abcdef".to_owned(),
            phase: Phase::Undoing,
        })
        .expect("written");
    drop(marker);

    clear_moved_aside(&installation);

    assert!(copy(&installation).exists());
    assert!(Marker::is_in(installation.directory()));
}
