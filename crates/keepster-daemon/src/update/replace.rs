//! Putting new binaries in place of installed ones, all of them or none.
//!
//! A running executable cannot be written over everywhere, and on Windows cannot be replaced, but it can
//! be renamed: so each installed file is moved aside and the new one renamed into its place. The files
//! moved aside stay, as the previous release.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::Failed;

/// One binary to replace.
pub(super) struct Replacement {
    /// The file to put in place.
    pub(super) new: PathBuf,
    /// The installed file it replaces.
    pub(super) installed: PathBuf,
}

/// Replace every installed file of `files`, moving each aside as `<name>.old-<suffix>`. The renames
/// are made with `rename`, which is `std::fs::rename` but in a test of its failing.
pub(super) fn replace(
    files: &[Replacement],
    suffix: &str,
    rename: &mut dyn FnMut(&Path, &Path) -> io::Result<()>,
) -> Result<(), Failed> {
    // Every new file is beside its final name before any installed one is touched, so what can fail
    // for lack of space or of permission fails with the installation as it was.
    let staged: Vec<PathBuf> = files
        .iter()
        .map(|file| {
            let mut name = OsString::from(".");
            name.push(file_name(&file.installed));
            name.push(format!(".new-{suffix}"));
            file.installed.with_file_name(name)
        })
        .collect();
    for (file, copy) in files.iter().zip(&staged) {
        if let Err(error) = stage(&file.new, copy) {
            remove(&staged);
            return Err(format!("could not write {}: {error}", copy.display()).into());
        }
    }
    // The installed files moved aside so far, and where to.
    let mut moved = Vec::new();
    let swapped = files.iter().zip(&staged).try_for_each(|(file, staged)| {
        let mut name = file_name(&file.installed).to_owned();
        name.push(format!(".old-{suffix}"));
        let aside = file.installed.with_file_name(name);
        let failed = |error| format!("could not replace {}: {error}", file.installed.display());
        rename(&file.installed, &aside).map_err(failed)?;
        moved.push((&file.installed, aside));
        rename(staged, &file.installed).map_err(failed)
    });
    let Err(mut why) = swapped else {
        return Ok(());
    };
    let mut unchanged = true;
    for (installed, aside) in moved.iter().rev() {
        if let Err(error) = rename(aside, installed) {
            unchanged = false;
            why.push_str(&format!(
                "; the previous {} is at {}, and could not be put back: {error}",
                installed.display(),
                aside.display()
            ));
        }
    }
    remove(&staged);

    Err(Failed { why, unchanged })
}

/// Remove the staged copies that are still there.
fn remove(staged: &[PathBuf]) {
    for path in staged {
        // One renamed into place is gone already, and nothing can be done about one that will not go.
        let _ = fs::remove_file(path);
    }
}

/// The last part of `path`, which every installed file has.
fn file_name(path: &Path) -> &OsStr {
    path.file_name().unwrap_or(path.as_os_str())
}

/// Copy `new` to `staged`, as a program anyone may run.
fn stage(new: &Path, staged: &Path) -> io::Result<()> {
    fs::copy(new, staged)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        fs::set_permissions(staged, fs::Permissions::from_mode(0o755))?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    /// An installation of the old binaries, and the new ones outside it.
    struct Installation {
        directory: tempfile::TempDir,
    }

    impl Installation {
        const NAMES: [&str; 2] = ["keepster", "keepster-tray"];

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

        fn bin(&self) -> PathBuf {
            self.directory.path().join("bin")
        }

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
    fn each_new_binary_takes_its_place_and_the_old_one_is_moved_aside() {
        let installation = Installation::new();

        replace(&installation.replacements(), "s", &mut |from, to| {
            std::fs::rename(from, to)
        })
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

    /// A rename that fails on the calls `failing` picks, counted from 0, saying `refused`.
    fn failing_rename(
        failing: impl Fn(usize) -> bool,
    ) -> impl FnMut(&Path, &Path) -> io::Result<()> {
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
        // Each binary takes two renames: the old one aside, the new one into place.
        for failing in 0..4 {
            let installation = Installation::new();
            let before = installation.contents();

            let failed = replace(
                &installation.replacements(),
                "s",
                &mut failing_rename(|call| call == failing),
            )
            .expect_err("a rename failed");

            assert_eq!(installation.contents(), before, "rename {failing}");
            assert!(failed.unchanged, "rename {failing}");
            let replaced = installation.bin().join(Installation::NAMES[failing / 2]);
            let said = format!("could not replace {}: refused", replaced.display());
            assert_eq!(failed.why, said, "rename {failing}");
        }
    }

    #[test]
    fn a_previous_binary_that_cannot_be_put_back_is_said_to_be_where_it_is() {
        let installation = Installation::new();

        // The last rename of the four fails, and every one after it, so nothing can be put back.
        let failed = replace(
            &installation.replacements(),
            "s",
            &mut failing_rename(|call| call >= 3),
        )
        .expect_err("a rename failed");

        assert!(!failed.unchanged);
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

    #[test]
    fn a_new_binary_that_cannot_be_copied_in_leaves_the_installation_as_it_was() {
        let installation = Installation::new();
        let before = installation.contents();
        let replacements = installation.replacements();
        std::fs::remove_file(&replacements[1].new).expect("gone");

        let failed = replace(&replacements, "s", &mut failing_rename(|_| false))
            .expect_err("nothing to copy");

        assert_eq!(installation.contents(), before);
        assert!(failed.unchanged);
        assert!(failed.why.contains("keepster-tray"), "{}", failed.why);
    }
}
