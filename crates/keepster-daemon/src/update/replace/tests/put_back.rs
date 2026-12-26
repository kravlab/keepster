//! Putting back what one run replaced, once a later step of the Update failed.

use super::*;

/// Replace both binaries of `installation` in Windows' way when `windows`, and otherwise in the others'.
fn replaced(installation: &Installation, windows: bool) -> Replaced {
    replace(
        &installation.replacements(),
        "s",
        windows,
        &mut hard_link,
        &mut |from, to| std::fs::rename(from, to),
    )
    .expect("replaced")
}

/// A rename that refuses to replace a file, as Windows does where that file is a running program.
fn rename_over_nothing(from: &Path, to: &Path) -> io::Result<()> {
    if to.exists() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }

    std::fs::rename(from, to)
}

#[test]
fn what_was_replaced_can_be_put_back_with_nothing_left_of_the_new() {
    for windows in [true, false] {
        let installation = Installation::new();
        let before = installation.contents();
        let replaced = replaced(&installation, windows);

        // On Windows the new daemon may be running from the installed path by then.
        let put_back = if windows {
            replaced.put_back(&mut rename_over_nothing)
        } else {
            replaced.put_back(&mut |from, to| std::fs::rename(from, to))
        };

        assert_eq!(put_back, Ok(()), "windows {windows}");
        assert_eq!(installation.contents(), before, "windows {windows}");
    }
}

#[cfg(unix)]
#[test]
fn off_windows_putting_back_leaves_a_binary_at_each_installed_path_at_every_moment() {
    let installation = Installation::new();
    let replaced = replaced(&installation, false);

    replaced
        .put_back(&mut |from, to| {
            let renamed = std::fs::rename(from, to);
            for name in Installation::NAMES {
                assert!(installation.bin().join(name).is_file(), "{name}");
            }
            renamed
        })
        .expect("put back");
}

#[test]
fn a_file_that_cannot_be_put_back_is_named_and_the_others_are_put_back() {
    for windows in [true, false] {
        let installation = Installation::new();
        let replaced = replaced(&installation, windows);

        let kept = replaced
            .put_back(&mut |from, to| {
                if from.ends_with("keepster-tray.old-s") {
                    return Err(io::Error::other("refused"));
                }
                std::fs::rename(from, to)
            })
            .expect_err("the tray cannot be put back");

        let tray = installation.bin().join("keepster-tray");
        let aside = installation.bin().join("keepster-tray.old-s");
        let said = format!(
            "the previous {} is at {}, and could not be put back: refused",
            tray.display(),
            aside.display()
        );
        assert_eq!(kept, said, "windows {windows}");
        // The new tray is left in place, as it is better than none.
        assert_eq!(
            installation.contents(),
            files(&[
                ("keepster", "the old keepster"),
                ("keepster-tray", "the new keepster-tray"),
                ("keepster-tray.old-s", "the old keepster-tray"),
            ]),
            "windows {windows}"
        );
    }
}
