use std::collections::BTreeMap;

use super::*;

mod put_back;

/// An installation of the old binaries, and the new ones outside it.
struct Installation {
    directory: tempfile::TempDir,
}

impl Installation {
    const NAMES: [&str; 2] = ["keepster", "keepster-tray"];

    /// The old binaries in the folder `bin` of a directory of its own, and the new ones in `new`.
    fn new() -> Self {
        let directory = tempfile::tempdir().expect("a directory");
        for (folder, age) in [("bin", "old"), ("new", "new")] {
            std::fs::create_dir(directory.path().join(folder)).expect("a folder");
            for name in Self::NAMES {
                let path = directory.path().join(folder).join(name);
                std::fs::write(path, format!("the {age} {name}")).expect("a binary");
            }
        }

        Self { directory }
    }

    /// The installation directory.
    fn bin(&self) -> PathBuf {
        self.directory.path().join("bin")
    }

    /// Each installed binary with the new one to replace it, in the order of [`Self::NAMES`].
    fn replacements(&self) -> Vec<Replacement> {
        Self::NAMES
            .iter()
            .map(|name| Replacement {
                new: self.directory.path().join("new").join(name),
                installed: self.bin().join(name),
            })
            .collect()
    }

    /// Every file of the installation directory, and what it says.
    fn contents(&self) -> BTreeMap<String, String> {
        std::fs::read_dir(self.bin())
            .expect("the installation")
            .map(|entry| {
                let entry = entry.expect("an entry");
                let content = std::fs::read_to_string(entry.path()).expect("a file");
                (entry.file_name().into_string().expect("UTF-8"), content)
            })
            .collect()
    }
}

/// `files` as [`Installation::contents`] reads them.
fn files(files: &[(&str, &str)]) -> BTreeMap<String, String> {
    files
        .iter()
        .map(|(name, content)| ((*name).to_owned(), (*content).to_owned()))
        .collect()
}

#[test]
fn each_new_binary_takes_its_place_and_the_old_one_is_kept_aside() {
    for windows in [true, false] {
        let installation = Installation::new();

        replace(
            &installation.replacements(),
            "s",
            windows,
            &mut hard_link,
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
            ]),
            "windows {windows}"
        );
        #[cfg(unix)]
        for name in Installation::NAMES {
            use std::os::unix::fs::PermissionsExt;

            let installed = installation.bin().join(name);
            let mode = std::fs::metadata(installed)
                .expect("it")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o755, "{name}");
        }
    }
}

/// A rename that fails on the calls `failing` picks, counted from 0, saying `refused`.
fn failing_rename(failing: impl Fn(usize) -> bool) -> impl FnMut(&Path, &Path) -> io::Result<()> {
    let mut calls = 0;
    move |from, to| {
        let call = calls;
        calls += 1;
        if failing(call) {
            return Err(io::Error::other("refused"));
        }
        std::fs::rename(from, to)
    }
}

#[test]
fn a_rename_failing_at_any_point_leaves_the_installation_as_it_was() {
    // Each binary takes two renames on Windows, the old one aside and the new one into place, and
    // elsewhere one, the new one over the old.
    for (windows, renames) in [(true, 2), (false, 1)] {
        for failing in 0..renames * Installation::NAMES.len() {
            let installation = Installation::new();
            let before = installation.contents();

            let failed = replace(
                &installation.replacements(),
                "s",
                windows,
                &mut hard_link,
                &mut failing_rename(|call| call == failing),
            )
            .expect_err("a rename failed");

            let case = format!("windows {windows}, rename {failing}");
            assert_eq!(installation.contents(), before, "{case}");
            assert!(failed.say_unchanged, "{case}");
            let replaced = installation
                .bin()
                .join(Installation::NAMES[failing / renames]);
            let said = format!("could not replace {}: refused", replaced.display());
            assert_eq!(failed.why, said, "{case}");
        }
    }
}

#[test]
fn a_previous_binary_that_cannot_be_put_back_is_said_to_be_where_it_is() {
    let installation = Installation::new();

    // The last rename of the four fails, and every one after it, so nothing can be put back.
    let failed = replace(
        &installation.replacements(),
        "s",
        true,
        &mut hard_link,
        &mut failing_rename(|call| call >= 3),
    )
    .expect_err("a rename failed");

    assert!(!failed.say_unchanged);
    for name in Installation::NAMES {
        let installed = installation.bin().join(name);
        let aside = installation.bin().join(format!("{name}.old-s"));
        let said = format!(
            "the previous {} is at {}",
            installed.display(),
            aside.display()
        );
        assert!(failed.why.contains(&said), "{}", failed.why);
    }
}

#[cfg(unix)]
#[test]
fn off_windows_there_is_a_binary_at_each_installed_path_at_every_moment() {
    // Once going through, and once failing at the second binary, with the first one put back.
    for failing in [None, Some(1)] {
        let installation = Installation::new();
        let installed = Installation::NAMES.map(|name| installation.bin().join(name));
        let mut rename = failing_rename(|call| Some(call) == failing);

        let replaced = replace(
            &installation.replacements(),
            "s",
            false,
            &mut hard_link,
            &mut |from, to| {
                let renamed = rename(from, to);
                for path in &installed {
                    assert!(path.is_file(), "{} after {}", path.display(), to.display());
                }
                renamed
            },
        );

        assert_eq!(replaced.is_ok(), failing.is_none());
    }
}

#[test]
fn off_windows_a_previous_binary_that_cannot_be_put_back_is_said_to_be_where_it_is() {
    let installation = Installation::new();

    // The second binary's rename fails, and the one putting the first back.
    let failed = replace(
        &installation.replacements(),
        "s",
        false,
        &mut hard_link,
        &mut failing_rename(|call| call >= 1),
    )
    .expect_err("a rename failed");

    assert!(!failed.say_unchanged);
    let [keepster, tray] = Installation::NAMES.map(|name| installation.bin().join(name));
    let said = format!(
        "could not replace {}: refused; the previous {} is at {}, and could not be put back: refused",
        tray.display(),
        keepster.display(),
        installation.bin().join("keepster.old-s").display()
    );
    assert_eq!(failed.why, said);
    // The second was never replaced, so nothing of it is kept aside.
    assert_eq!(
        installation.contents(),
        files(&[
            ("keepster", "the new keepster"),
            ("keepster-tray", "the old keepster-tray"),
            ("keepster.old-s", "the old keepster"),
        ])
    );
}

/// `std::fs::hard_link`, as [`replace`] takes it.
fn hard_link(original: &Path, link: &Path) -> io::Result<()> {
    std::fs::hard_link(original, link)
}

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

#[cfg(unix)]
#[test]
fn a_copy_aside_that_fails_leaves_nothing_of_itself() {
    let installation = Installation::new();
    let before = installation.contents();

    // No hard link for the second binary, and in the copy's way a link leading nowhere, standing for
    // what a copy that stops half way leaves.
    let failed = replace(
        &installation.replacements(),
        "s",
        false,
        &mut |original, link| {
            if original.ends_with("keepster-tray") {
                std::os::unix::fs::symlink("no-such-folder/file", link)?;
                return no_hard_links(original, link);
            }
            hard_link(original, link)
        },
        &mut |from, to| std::fs::rename(from, to),
    )
    .expect_err("nothing to copy into");

    let left = installation.bin().join("keepster-tray.old-s");
    assert!(!left.is_symlink(), "{} is left", left.display());
    assert_eq!(installation.contents(), before);
    assert!(failed.say_unchanged);
    assert!(failed.why.contains("keepster-tray"), "{}", failed.why);
}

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

#[test]
fn a_new_binary_that_cannot_be_copied_in_leaves_the_installation_as_it_was() {
    let installation = Installation::new();
    let before = installation.contents();
    let replacements = installation.replacements();
    std::fs::remove_file(&replacements[1].new).expect("gone");

    let failed = replace(
        &replacements,
        "s",
        true,
        &mut hard_link,
        &mut failing_rename(|_| false),
    )
    .expect_err("nothing to copy");

    assert_eq!(installation.contents(), before);
    assert!(failed.say_unchanged);
    assert!(failed.why.contains("keepster-tray"), "{}", failed.why);
}
