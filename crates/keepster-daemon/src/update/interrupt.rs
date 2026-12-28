//! What the work of an Update and an interrupt of it agree on: until the replacing begins an interrupt
//! ends the Update, with nothing of it left, and from then on it waits for the replacing to be finished.

use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use tempfile::TempDir;

/// What a person is told of an Update that was interrupted.
pub(super) const INTERRUPTED: &str = "the update was interrupted";

/// One Update, as its work and an interrupt of it share it. Nothing that can block for long is done
/// while it is locked, or an interrupt would wait for that.
#[derive(Default)]
pub(super) struct Attempt(Mutex<Progress>);

/// How far an Update has come.
#[derive(Default)]
struct Progress {
    /// Which of the two came first, the replacing or an interrupt, once one has.
    stage: Stage,
    /// The Update's temporary directory, once there is one. Removed by being dropped.
    temporary: Option<TempDir>,
}

/// What an Update may still do.
#[derive(Default, PartialEq)]
enum Stage {
    /// Nothing in the installation directory is touched yet, and an interrupt may end the Update.
    #[default]
    Preparing,
    /// The replacing has begun, and is finished whatever interrupts it.
    Replacing,
    /// The Update was interrupted, and does nothing more.
    Interrupted,
}

impl Attempt {
    /// Do `step` unless the Update was interrupted. An interrupt waits for it, so what it puts down only
    /// for a moment is gone again when the Update ends, and files it puts back are all put back.
    pub(super) fn uninterrupted<T, E: From<String>>(
        &self,
        step: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
        let _progress = self.going_on()?;

        step()
    }

    /// Make the Update's temporary directory, which is removed with this or by an interrupt.
    pub(super) fn temporary_directory(&self) -> Result<PathBuf, String> {
        let mut progress = self.going_on()?;
        let temporary = tempfile::tempdir()
            .map_err(|error| format!("no temporary directory could be made: {error}"))?;
        let path = temporary.path().to_owned();
        progress.temporary = Some(temporary);

        Ok(path)
    }

    /// Begin the replacing, which no interrupt ends from here on; an error if one came first.
    pub(super) fn begin_replacing(&self) -> Result<(), String> {
        self.going_on()?.stage = Stage::Replacing;

        Ok(())
    }

    /// End the Update for an interrupt, removing its temporary directory, unless the replacing has
    /// begun. Returns whether it ended: if so, the replacing never begins.
    pub(super) fn interrupt(&self) -> bool {
        let mut progress = self.lock();
        if progress.stage == Stage::Replacing {
            return false;
        }
        progress.stage = Stage::Interrupted;
        if let Some(temporary) = progress.temporary.take() {
            remove(temporary);
        }

        true
    }

    /// The Update's progress, or an error once it was interrupted.
    fn going_on(&self) -> Result<MutexGuard<'_, Progress>, String> {
        let progress = self.lock();
        if progress.stage == Stage::Interrupted {
            return Err(INTERRUPTED.to_owned());
        }

        Ok(progress)
    }

    /// The Update's progress. Each change of it is whole, so one a panic cut short after is still true.
    fn lock(&self) -> MutexGuard<'_, Progress> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Remove `temporary`, which the work may still be writing into.
fn remove(temporary: TempDir) {
    // A file made there meanwhile keeps the directory from going, so it is tried again. The work makes
    // three at most, the archive and the two binaries, and none once the directory is gone.
    for _ in 0..=3 {
        if fs::remove_dir_all(temporary.path()).is_ok() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn once_interrupted_an_update_leaves_nothing_and_never_begins_replacing() {
        let attempt = Attempt::default();
        let temporary = attempt.temporary_directory().expect("a directory");
        fs::write(temporary.join("archive"), "half of it").expect("a file");

        assert!(attempt.interrupt());

        assert!(!temporary.exists());
        assert_eq!(attempt.begin_replacing(), Err(INTERRUPTED.to_owned()));
        assert_eq!(attempt.temporary_directory(), Err(INTERRUPTED.to_owned()));
    }
}
