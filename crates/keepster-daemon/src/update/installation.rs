//! The installation an Update replaces: the binaries beside the running `keepster`.

use std::env::consts::EXE_SUFFIX;
use std::path::{Path, PathBuf};

use super::replace::Replacement;

/// The running `keepster`, and the directory it is in.
pub(super) struct Installation {
    /// The running program's file, which keeps whatever name it has.
    keepster: PathBuf,
}

impl Installation {
    /// The installation of the program run as `exe`. A link is followed to the file it leads to,
    /// except on Windows, whose resolved paths are the verbatim `\\?\` ones.
    pub(super) fn of(exe: &Path) -> Result<Self, String> {
        let keepster = if cfg!(windows) {
            exe.to_path_buf()
        } else {
            exe.canonicalize()
                .map_err(|error| format!("{} could not be resolved: {error}", exe.display()))?
        };

        Ok(Self { keepster })
    }

    /// The directory holding the installation.
    pub(super) fn directory(&self) -> &Path {
        self.keepster.parent().unwrap_or(Path::new("."))
    }

    /// Refuse a directory nothing can be written into, found by writing a file there and removing it:
    /// permission bits alone do not say, on a read-only filesystem or under an access list.
    pub(super) fn check_writable(&self) -> Result<(), String> {
        // Removed as soon as it is made, by being dropped.
        tempfile::Builder::new()
            .prefix(".keepster-update-")
            .tempfile_in(self.directory())
            .map(drop)
            .map_err(|error| {
                format!(
                    "the installation directory {} is not writable: {error}",
                    self.directory().display()
                )
            })
    }

    /// The files of this installation to replace with the release's, unpacked into `from`.
    pub(super) fn replacements(&self, from: &Path) -> Vec<Replacement> {
        let installed = [
            ("keepster", self.keepster.clone()),
            (
                "keepster-tray",
                self.directory().join(format!("keepster-tray{EXE_SUFFIX}")),
            ),
        ];
        // A binary that is not there was never installed, and is not added.
        installed
            .into_iter()
            .filter(|(_, installed)| installed.is_file())
            .map(|(name, installed)| Replacement {
                new: from.join(format!("{name}{EXE_SUFFIX}")),
                installed,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory holding a stand-in for each of `names`, and its resolved path.
    fn directory(names: &[&str]) -> (tempfile::TempDir, PathBuf) {
        let directory = tempfile::tempdir().expect("a directory");
        for name in names {
            std::fs::write(directory.path().join(name), name).expect("a binary");
        }
        // As the temporary directory itself may be reached through a link, as on macOS.
        let resolved = if cfg!(windows) {
            directory.path().to_path_buf()
        } else {
            directory.path().canonicalize().expect("it resolves")
        };

        (directory, resolved)
    }

    /// What `installation` would replace with the files of `from`, as installed paths.
    fn replaced(installation: &Installation) -> Vec<PathBuf> {
        installation
            .replacements(Path::new("from"))
            .into_iter()
            .map(|replacement| replacement.installed)
            .collect()
    }

    #[cfg(unix)]
    #[test]
    fn the_installation_of_a_linked_keepster_is_where_the_link_leads() {
        let (_real, real) = directory(&["keepster", "keepster-tray"]);
        let (_links, links) = directory(&[]);
        let link = links.join("keepster");
        std::os::unix::fs::symlink(real.join("keepster"), &link).expect("a link");

        let installation = Installation::of(&link).expect("an installation");

        assert_eq!(installation.directory(), real);
        assert_eq!(
            replaced(&installation),
            [real.join("keepster"), real.join("keepster-tray")]
        );
    }

    #[test]
    fn a_tray_that_is_not_there_is_not_added() {
        let (_directory, directory) = directory(&["keepster"]);

        let installation = Installation::of(&directory.join("keepster")).expect("an installation");

        assert_eq!(replaced(&installation), [directory.join("keepster")]);
    }

    #[test]
    fn a_writable_installation_directory_is_left_as_it_was() {
        let (_directory, directory) = directory(&["keepster"]);
        let installation = Installation::of(&directory.join("keepster")).expect("an installation");

        installation.check_writable().expect("writable");

        let left: Vec<_> = std::fs::read_dir(&directory)
            .expect("the directory")
            .map(|entry| entry.expect("an entry").file_name())
            .collect();
        assert_eq!(left, ["keepster"]);
    }

    #[cfg(unix)]
    #[test]
    fn an_installation_directory_that_is_not_writable_is_refused_saying_why() {
        use std::os::unix::fs::PermissionsExt;

        let (_directory, directory) = directory(&["keepster"]);
        let installation = Installation::of(&directory.join("keepster")).expect("an installation");
        std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o555))
            .expect("its mode");

        let refused = installation.check_writable();
        std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o755))
            .expect("restored, so the directory can be cleaned up");

        let refused = refused.expect_err("not writable");
        assert!(
            refused.contains(&directory.display().to_string()),
            "{refused}"
        );
        assert!(refused.contains("Permission denied"), "{refused}");
    }
}
