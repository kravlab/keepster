//! What a marker says after each way a run may leave it, and who may lock it.

use super::*;

/// An Update from 1.0.0 to 2.0.0 at `phase`.
fn at(phase: Phase) -> Record {
    Record {
        from: Version::new(1, 0, 0),
        to: Version::new(2, 0, 0),
        newer: true,
        suffix: "0123456789abcdef".to_owned(),
        phase,
    }
}

#[test]
fn a_change_of_phase_cut_short_anywhere_leaves_the_phase_before_it() {
    let directory = tempfile::tempdir().expect("a directory");
    let path = Marker::path_in(directory.path());
    let mut marker = Marker::lock(directory.path()).expect("the marker");
    marker.record(&at(Phase::Replacing)).expect("the first");
    let before = fs::read(&path).expect("it").len();
    marker.record(&at(Phase::Undoing)).expect("the second");
    let whole = fs::read(&path).expect("it").len();
    drop(marker);

    // From the end, as each cut leaves less. The ending of the line is not needed for it to be whole.
    for length in (before..=whole).rev() {
        let marker = Marker::lock(directory.path()).expect("released by the one before");
        marker.file.set_len(length as u64).expect("cut");

        let expected = if length >= whole - 1 {
            Phase::Undoing
        } else {
            Phase::Replacing
        };
        let recorded = marker.recorded().expect("read");
        assert_eq!(recorded, Some(at(expected)), "{length} of {whole}");
    }
}

#[test]
fn a_change_of_phase_after_one_cut_short_is_read() {
    let directory = tempfile::tempdir().expect("a directory");
    let mut marker = Marker::lock(directory.path()).expect("the marker");
    marker.record(&at(Phase::Replacing)).expect("the first");
    marker.file.write_all(b"\n{\"from\":\"1.").expect("a part");

    marker.record(&at(Phase::Undoing)).expect("the second");

    assert_eq!(marker.recorded().expect("read"), Some(at(Phase::Undoing)));
}

#[test]
fn a_replacing_that_could_not_be_put_back_is_left_as_one_to_undo() {
    let directory = tempfile::tempdir().expect("a directory");
    let keepster = directory.path().join("keepster");
    let aside = directory.path().join("keepster.old-0123456789abcdef");
    fs::write(&keepster, "new").expect("a binary");
    fs::write(&aside, "previous").expect("a copy");
    let installation = Installation::of(&keepster).expect("an installation");
    let record = at(Phase::Replacing);
    let mut marker = Marker::lock(directory.path()).expect("the marker");
    marker.record(&record).expect("written");
    let why = "the previous keepster could not be put back".to_owned();
    let failed = Failed::told_as_is(why, exit::OTHER);

    marker.replacing_failed(&installation, &record, &failed);

    // The new `keepster` may be the one left there, and would be taken for a whole Update otherwise.
    let marker = Marker::lock(directory.path()).expect("released");
    assert_eq!(marker.recorded().expect("read"), Some(at(Phase::Undoing)));
    assert!(aside.exists(), "the way back");
}

#[test]
fn a_line_that_names_no_version_is_no_record() {
    let directory = tempfile::tempdir().expect("a directory");
    let line = concat!(
        r#"{"from":"1.0.0","to":"two","newer":true,"#,
        r#""suffix":"0123456789abcdef","phase":"replacing"}"#
    );
    fs::write(Marker::path_in(directory.path()), line).expect("a marker");

    let marker = Marker::lock(directory.path()).expect("the marker");

    assert_eq!(marker.recorded().expect("read"), None);
}

#[test]
fn a_marker_never_written_whole_says_that_nothing_had_begun() {
    let directory = tempfile::tempdir().expect("a directory");
    for written in ["", "\n", "\n{\"from\":\"1."] {
        fs::write(Marker::path_in(directory.path()), written).expect("a marker");

        let marker = Marker::lock(directory.path()).expect("the marker");

        assert_eq!(marker.recorded().expect("read"), None, "{written:?}");
    }
}
