//! Keeping the old binaries aside where there are no hard links: by copies.

use super::*;

/// The hard link of a filesystem that has none.
fn no_hard_links(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

#[test]
fn where_there_are_no_hard_links_the_old_binary_is_copied_aside() {
    let installation = Installation::new();

    replace(
        &installation.replacements(),
        "s",
        false,
        &mut no_hard_links,
        &mut |from, to| std::fs::rename(from, to),
    )
    .expect("replaced");

    assert_eq!(
        installation.contents(),
        files(&[
            ("keepster", "the new keepster"),
            ("keepster-tray", "the new keepster-tray"),
            ("keepster.old-s", "the old keepster"),
            ("keepster-tray.old-s", "the old keepster-tray"),
        ])
    );
}

/// A run killed in the middle of a copy must not leave half a program under the name the next run puts
/// back from.
#[test]
fn a_copy_takes_the_name_it_is_put_back_from_only_once_it_is_whole() {
    let installation = Installation::new();
    let mut renamed = Vec::new();

    replace(
        &installation.replacements(),
        "s",
        false,
        &mut no_hard_links,
        &mut |from, to| {
            let name = to.file_name().expect("a name").to_string_lossy();
            if name.ends_with(".old-s") {
                assert!(!to.exists(), "{name} is there before it is whole");
                renamed.push((
                    name.into_owned(),
                    std::fs::read_to_string(from).expect("it"),
                ));
            }
            std::fs::rename(from, to)
        },
    )
    .expect("replaced");

    assert_eq!(
        renamed,
        [
            ("keepster.old-s".to_owned(), "the old keepster".to_owned()),
            (
                "keepster-tray.old-s".to_owned(),
                "the old keepster-tray".to_owned()
            ),
        ]
    );
}

#[cfg(unix)]
#[test]
fn a_copy_aside_that_fails_leaves_nothing_of_itself() {
    let installation = Installation::new();
    let before = installation.contents();
    let copy = installation.bin().join(".keepster-tray.copy-s");

    // No hard link for the second binary, and in the copy's way a link leading nowhere, standing for
    // what a copy that stops half way leaves.
    let failed = replace(
        &installation.replacements(),
        "s",
        false,
        &mut |original, link| {
            if original.ends_with("keepster-tray") {
                std::os::unix::fs::symlink("no-such-folder/file", &copy)?;
                return no_hard_links(original, link);
            }
            hard_link(original, link)
        },
        &mut |from, to| std::fs::rename(from, to),
    )
    .expect_err("nothing to copy into");

    assert!(!copy.is_symlink(), "{} is left", copy.display());
    assert_eq!(installation.contents(), before);
    assert!(failed.say_unchanged);
    assert!(failed.why.contains("keepster-tray"), "{}", failed.why);
}
