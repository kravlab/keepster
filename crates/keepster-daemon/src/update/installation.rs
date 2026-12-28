//! The installation an Update replaces: the binaries beside the running `keepster`.

use std::env::consts::EXE_SUFFIX;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use keepster_service::autostart::tray;

use super::replace::{Replaced, Replacement, leftovers};

/// The name of the CLI's binary in a release, without the platform's ending.
const CLI: &str = "keepster";

/// The file names of a release's two binaries, the tray's first, as they are replaced.
pub(super) fn binaries() -> [String; 2] {
    [tray::BINARY, CLI].map(|name| format!("{name}{EXE_SUFFIX}"))
}

/// The running `keepster`, and the directory it is in.
#[derive(Debug, Clone)]
pub(super) struct Installation {
    /// The running program's file, which keeps whatever name it has.
    keepster: PathBuf,
}

/// Which file the installed `keepster` is, by what every platform tells of a file: enough to see that
/// another was put in its place, not what is in it.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Identity {
    /// Its device and inode, which only Unix has.
    #[cfg(unix)]
    inode: (u64, u64),
    /// Its length in bytes.
    length: u64,
    /// When it was last written, where the filesystem says.
    modified: Option<SystemTime>,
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

    /// Where the tray of this installation is, or would be.
    pub(super) fn tray(&self) -> PathBuf {
        tray::beside(&self.keepster)
    }

    /// Which file the installed `keepster` is now.
    pub(super) fn identity(&self) -> Result<Identity, String> {
        let file = self
            .keepster
            .metadata()
            .map_err(|error| format!("{} could not be read: {error}", self.keepster.display()))?;

        Ok(Identity {
            #[cfg(unix)]
            inode: {
                use std::os::unix::fs::MetadataExt;

                (file.dev(), file.ino())
            },
            length: file.len(),
            modified: file.modified().ok(),
        })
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

    /// The files of this installation to replace with the release's, unpacked into `from`, in the order
    /// to replace them in: the tray first and `keepster` last. The next run after one that was killed goes by
    /// its own version: the new one says that every file was replaced, which only this order makes true
    /// (see [`recovery`](super::recovery)).
    pub(super) fn replacements(&self, from: &Path) -> Vec<Replacement> {
        self.installed()
            .map(|(name, installed)| Replacement {
                new: from.join(name),
                installed,
            })
            .collect()
    }

    /// What the run of `suffix`, which is no more, replaced here and can still be put back.
    pub(super) fn left_of(&self, suffix: &str) -> Replaced {
        // Whether installed now or not: killed between two renames on Windows, a run leaves none there.
        Replaced::left_of(&[self.tray(), self.keepster.clone()], suffix, cfg!(windows))
    }

    /// Whether `replaced` holds the previous `keepster`.
    pub(super) fn has_previous_in(&self, replaced: &Replaced) -> bool {
        replaced.holds(&self.keepster)
    }

    /// Remove what Updates left beside the binaries: the previous releases' files kept aside, and what was
    /// staged or half copied by a run that died. Only for who holds the marker with no unfinished Update
    /// in it, as [`Marker::end`](super::marker::Marker::end) does, and only for a binary that is itself
    /// there: otherwise what was kept aside may be all there is of it. What will not go, such as a file
    /// still running on Windows, is left for the next time.
    pub(super) fn clear(&self) {
        for (_, installed) in self.installed() {
            leftovers::clear(&installed);
        }
    }

    /// Whether there is anything [`clear`](Self::clear) would remove.
    pub(super) fn has_leftovers(&self) -> bool {
        self.installed()
            .any(|(_, installed)| leftovers::are_left(&installed))
    }

    /// The installed binaries, each with the name it has in a release, in the order of [`binaries`]. One
    /// that is not there was never installed, and is left out.
    fn installed(&self) -> impl Iterator<Item = (String, PathBuf)> {
        let [tray_name, cli_name] = binaries();

        [(tray_name, self.tray()), (cli_name, self.keepster.clone())]
            .into_iter()
            .filter(|(_, installed)| installed.is_file())
    }
}

#[cfg(test)]
mod tests;
