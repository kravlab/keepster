//! What a run that died left staged beside the binaries, and what of it the next one removes.

use super::*;

#[test]
fn what_a_run_that_died_left_staged_is_removed_and_nothing_that_only_looks_like_it() {
    let installation = Installation::new();
    let kept = [
        // Fifteen digits, seventeen, and one that is not hexadecimal.
        ".keepster.new-0123456789abcde",
        ".keepster.new-0123456789abcdef0",
        ".keepster.new-0123456789abcdeg",
        // Another binary's, an old file kept aside, and one that is not hidden.
        ".another.new-0123456789abcdef",
        ".keepster.old-0123456789abcdef",
        "keepster.new-0123456789abcdef",
    ];
    for name in kept.iter().chain(&[
        ".keepster.new-0123456789abcdef",
        ".keepster.new-fedcba9876543210",
        ".keepster-tray.new-0123456789abcdef",
    ]) {
        std::fs::write(installation.bin().join(name), "left").expect("a file");
    }

    replace(
        &installation.replacements(),
        "s",
        false,
        &mut hard_link,
        &mut |from, to| std::fs::rename(from, to),
    )
    .expect("replaced");

    let mut expected = files(&[
        ("keepster", "the new keepster"),
        ("keepster-tray", "the new keepster-tray"),
        ("keepster.old-s", "the old keepster"),
        ("keepster-tray.old-s", "the old keepster-tray"),
    ]);
    expected.extend(files(&kept.map(|name| (name, "left"))));
    assert_eq!(installation.contents(), expected);
}

#[test]
fn something_staged_that_cannot_be_removed_stays_and_fails_nothing() {
    let installation = Installation::new();
    // A folder, which removing a file never removes.
    let left = installation.bin().join(".keepster.new-0123456789abcdef");
    std::fs::create_dir(&left).expect("a folder");

    replace(
        &installation.replacements(),
        "s",
        false,
        &mut hard_link,
        &mut |from, to| std::fs::rename(from, to),
    )
    .expect("replaced");

    assert!(left.is_dir());
}
