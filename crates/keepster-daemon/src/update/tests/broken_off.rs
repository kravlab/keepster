//! `keepster update` where an earlier Update was broken off before a daemon was restarted. One that is
//! killed is an Update whose outcome is dropped: it ends after replacing the files, with nothing
//! confirmed. This build's version is the previous one then, whatever the stand-in binaries say.

use super::*;

impl Fixture {
    /// Update to 99.0.0 and be killed once the files are replaced, and then have this version published
    /// as the latest, so that a further Update has nothing to do.
    fn break_off(&self) {
        self.publish("99.0.0");
        self.update().expect("replaced");
        assert_eq!(self.binary("keepster"), "new");
        self.publish(INSTALLED);
    }

    /// Leave the marker of an Update `from` a version `to` another.
    fn leave_marker(&self, from: &str, to: &str) {
        let record = Record {
            from: from.parse().expect("a version"),
            to: to.parse().expect("a version"),
            newer: true,
            suffix: "0123456789abcdef".to_owned(),
            phase: Phase::Replacing,
        };
        Marker::lock(self.installation.path())
            .expect("the marker")
            .record(&record)
            .expect("written");
    }

    /// Leave a previous file of the binary `name`.
    fn leave_aside(&self, name: &str) {
        let aside = format!("{name}{EXE_SUFFIX}.old-0123456789abcdef");
        std::fs::write(self.installation.path().join(aside), "previous").expect("a copy");
    }
}

#[test]
fn the_files_of_an_update_broken_off_are_put_back_and_the_one_asked_for_goes_on() {
    let fixture = Fixture::new();
    let before = fixture.contents();
    fixture.break_off();

    let said = fixture.update().expect("nothing left to do");

    assert!(said.contains("already up to date"), "{said}");
    assert_eq!(fixture.contents(), before);
}

#[test]
fn a_file_only_linked_aside_when_the_update_was_broken_off_leaves_no_copy() {
    let fixture = Fixture::new();
    fixture.publish(INSTALLED);
    let before = fixture.contents();
    fixture.leave_marker(INSTALLED, "99.0.0");
    let tray = fixture
        .installation
        .path()
        .join(format!("keepster-tray{EXE_SUFFIX}"));
    let aside = tray.with_file_name(format!("keepster-tray{EXE_SUFFIX}.old-0123456789abcdef"));
    // Renaming one of two links to a file over the other does nothing, and leaves both.
    std::fs::hard_link(&tray, aside).expect("a link");

    fixture.update().expect("nothing left to do");

    assert_eq!(fixture.contents(), before);
}

#[test]
fn a_marker_that_says_nothing_is_dropped_with_the_copies() {
    let fixture = Fixture::new();
    fixture.publish(INSTALLED);
    let before = fixture.contents();
    drop(Marker::lock(fixture.installation.path()).expect("an empty marker"));
    fixture.leave_aside("keepster");

    fixture.update().expect("nothing left to do");

    assert_eq!(fixture.contents(), before);
}

#[test]
fn a_marker_neither_of_whose_versions_is_installed_is_dropped_with_its_copies() {
    let fixture = Fixture::new();
    fixture.publish(INSTALLED);
    let before = fixture.contents();
    fixture.leave_marker("0.0.8", "0.0.9");
    fixture.leave_aside("keepster");

    fixture.update().expect("nothing left to do");

    assert_eq!(fixture.contents(), before);
}

#[test]
fn a_marker_of_an_update_to_this_version_with_no_keepster_to_go_back_to_is_dropped() {
    let fixture = Fixture::new();
    fixture.publish(INSTALLED);
    let before = fixture.contents();
    fixture.leave_marker("0.0.9", INSTALLED);
    fixture.leave_aside("keepster-tray");

    let said = fixture.update().expect("nothing left to do");

    assert!(said.contains("already up to date"), "{said}");
    assert_eq!(fixture.contents(), before);
}

#[test]
fn an_interrupt_before_the_recovery_leaves_it_for_the_next_run() {
    let fixture = Fixture::new();
    fixture.break_off();
    let before = fixture.contents();
    let attempt = Attempt::default();
    assert!(attempt.interrupt());
    let keepster = format!("keepster{EXE_SUFFIX}");
    let installation =
        Installation::of(&fixture.installation.path().join(keepster)).expect("an installation");

    let refused = recovery::recover(&attempt, &installation, &unsupervised())
        .err()
        .expect("interrupted");

    assert_eq!(refused.why, INTERRUPTED);
    assert_eq!(fixture.contents(), before);
}

#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_put_back_keeps_the_marker_and_its_copy() {
    let fixture = Fixture::new();
    fixture.break_off();
    // A folder, which no file is renamed over.
    let tray = fixture.installation.path().join("keepster-tray");
    std::fs::remove_file(&tray).expect("gone");
    std::fs::create_dir(&tray).expect("a folder");

    let failed = fixture.update().expect_err("the tray cannot be put back");

    assert!(!failed.say_unchanged);
    assert!(
        failed.why.starts_with(&format!(
            "the update from {INSTALLED} to 99.0.0 that was broken off could not be undone: the \
             previous {} is at ",
            tray.canonicalize().expect("it resolves").display()
        )),
        "{}",
        failed.why
    );
    std::fs::remove_dir(&tray).expect("gone");
    fixture.update().expect("put back now");
    assert_eq!(fixture.binary("keepster-tray"), "the old keepster-tray");
    assert_eq!(fixture.contents().len(), 2, "nothing is left over");
}
