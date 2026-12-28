//! The marker of an Update: a file in the installation directory that says which Update has begun to
//! replace files there and how far it has come, and whose lock keeps every other one out.
//!
//! It is there from before the first file is touched until the Update stands or is put back whole, so a run
//! killed in between leaves it, unlocked, for the next one to go by (see [`recovery`](super::recovery)).

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use keepster_cli::exit;
use keepster_service::LockError;
use semver::Version;
use serde::{Deserialize, Serialize};

use super::Failed;
use super::installation::{Identity, Installation};

/// The marker's name in the installation directory.
const NAME: &str = ".keepster-update.json";

/// What a marker says of its Update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Record {
    /// The version replaced.
    pub(super) from: Version,
    /// The version put in its place.
    pub(super) to: Version,
    /// Whether that is the newer one.
    pub(super) newer: bool,
    /// What the names of the files kept aside end with.
    pub(super) suffix: String,
    /// How far the Update has come.
    pub(super) phase: Phase,
}

/// How far an Update has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Phase {
    /// The files are being replaced, or are and the new daemon is not confirmed yet.
    Replacing,
    /// The previous files are being put back, or are and the previous daemon is not confirmed yet.
    Undoing,
}

/// The marker of an installation, locked until this is dropped. Dropping it leaves the file as it is.
#[derive(Debug)]
pub(super) struct Marker {
    /// Where it is.
    path: PathBuf,
    /// The open file, which holds the lock.
    file: File,
}

impl Marker {
    /// Whether there is one in `directory`, locked or not.
    pub(super) fn is_in(directory: &Path) -> bool {
        directory.join(NAME).exists()
    }

    /// Where the one in `directory` is, or would be.
    pub(super) fn path_in(directory: &Path) -> PathBuf {
        directory.join(NAME)
    }

    /// Lock the marker in `directory`, making an empty one when there is none.
    pub(super) fn lock(directory: &Path) -> Result<Self, LockError> {
        let path = Self::path_in(directory);
        let file = keepster_service::lock_file(&path)?;

        Ok(Self { path, file })
    }

    /// Lock the marker of `installation` for an Update of it, refusing beside another one that holds it.
    pub(super) fn of(installation: &Installation) -> Result<Self, Failed> {
        Self::lock(installation.directory()).map_err(|error| match error {
            LockError::Held { .. } => conflict("another update of this installation is running"),
            LockError::Io(error) => unusable(&Self::path_in(installation.directory()), &error),
        })
    }

    /// Begin the Update `record` is of `installation`, before any file there is touched. Refused when
    /// another Update holds the marker, or has been there since `keepster` was the file `program`: that
    /// one replaced it, or was broken off. A refusal changes nothing.
    pub(super) fn begin(
        installation: &Installation,
        program: &Identity,
        record: &Record,
    ) -> Result<Self, Failed> {
        let mut marker = Self::of(installation)?;
        if marker.unfinished()?.is_some() {
            return Err(conflict(
                "another update of this installation was broken off meanwhile; run `keepster update` \
                 again",
            ));
        }
        let begun = match installation.identity() {
            Ok(now) if now == *program => marker
                .record(record)
                .map_err(|error| unusable(&marker.path, &error)),
            Ok(_) => Err(conflict(
                "another `keepster` was put in place here meanwhile; run `keepster update` again",
            )),
            Err(why) => Err(Failed::from(why)),
        };
        if let Err(failed) = begun {
            marker.end(installation);
            return Err(failed);
        }

        Ok(marker)
    }

    /// The unfinished Update it speaks of, or `None` when nothing had begun.
    pub(super) fn unfinished(&self) -> Result<Option<Record>, Failed> {
        self.recorded()
            .map_err(|error| unusable(&self.path, &error))
    }

    /// Say `record` from now on, on the disk once this returns.
    ///
    /// It is a line of its own after what was there, which counts until this one is whole: whenever the
    /// run is killed, the marker reads as one or the other.
    pub(super) fn record(&mut self, record: &Record) -> io::Result<()> {
        let line = serde_json::to_string(record)?;
        self.file.seek(SeekFrom::End(0))?;
        // A line cut short may be what is there, and is ended first.
        self.file.write_all(format!("\n{line}\n").as_bytes())?;
        self.file.sync_all()?;
        self.sync_directory();

        Ok(())
    }

    /// What it says, or `None` when no Update had begun: it is empty, or its first line was cut short. A line
    /// that is no record, as one naming something that is no version, is passed over like one cut short.
    pub(super) fn recorded(&self) -> io::Result<Option<Record>> {
        let mut said = Vec::new();
        let mut file = &self.file;
        file.seek(SeekFrom::Start(0))?;
        file.read_to_end(&mut said)?;

        Ok(said
            .rsplit(|byte| *byte == b'\n')
            .find_map(|line| serde_json::from_slice(line).ok()))
    }

    /// End the Update, or what is left of one, in `installation`: clear what runs left there and remove
    /// the marker.
    ///
    /// In this order, so that a run killed in between leaves nothing to go on with, and all of it while
    /// the marker is locked, so that no copy of another Update is cleared. A marker that cannot be emptied
    /// stays with the copies it speaks of.
    pub(super) fn end(self, installation: &Installation) {
        // What the files were renamed to comes onto the disk before the marker stops speaking of it.
        self.sync_directory();
        if self
            .file
            .set_len(0)
            .and_then(|()| self.file.sync_all())
            .is_err()
        {
            return;
        }
        installation.clear();
        // One that will not go is empty, which is as good as none.
        if cfg!(windows) {
            // Nothing held by this lock can be removed there. Whoever takes it first keeps the file.
            drop(self.file);
            let _ = fs::remove_file(&self.path);
        } else {
            let _ = fs::remove_file(&self.path);
        }
    }

    /// Say that the Update `record` is of is being undone from now on.
    ///
    /// A phase that cannot be written, on a full disk perhaps, is no reason to leave the new files there:
    /// a run killed after this is then taken for one that was still replacing.
    pub(super) fn undoing(&mut self, record: &Record) {
        let _ = self.record(&Record {
            phase: Phase::Undoing,
            ..record.clone()
        });
    }

    /// End the Update `record` is of `installation`, whose replacing of the files ended with `failed`. With a
    /// file not put back, the marker and the copies stay for the next run, as those of an Update to undo:
    /// the new `keepster` may be the one left there, and would say that every file was replaced.
    pub(super) fn replacing_failed(
        mut self,
        installation: &Installation,
        record: &Record,
        failed: &Failed,
    ) {
        if failed.say_unchanged {
            self.end(installation);
        } else {
            self.undoing(record);
        }
    }

    /// Have the names in the installation directory on the disk, where the platform can be asked to. A
    /// filesystem that refuses keeps them as it does.
    fn sync_directory(&self) {
        #[cfg(unix)]
        if let Some(directory) = self.path.parent() {
            let _ = File::open(directory).and_then(|directory| directory.sync_all());
        }
    }
}

/// An Update refused because of another one, `why` saying so.
fn conflict(why: &str) -> Failed {
    Failed::with_code(why.to_owned(), exit::STATE_CONFLICT)
}

/// An Update stopped because the marker at `path` could not be written or read for `error`.
fn unusable(path: &Path, error: &io::Error) -> Failed {
    Failed::from(format!(
        "the marker of an update, {}, could not be used: {error}",
        path.display()
    ))
}

#[cfg(test)]
mod tests;
