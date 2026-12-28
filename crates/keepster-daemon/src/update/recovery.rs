//! What is done about an Update that was broken off, killed or half undone, which its
//! [`marker`](super::marker) tells of; and the clearing of what finished ones left.

use std::path::Path;

use keepster_cli::exit;
use semver::Version;

use super::installation::{Identity, Installation};
use super::interrupt::Attempt;
use super::marker::{Marker, Phase, Record};
use super::replace::{Replaced, rename_file};
use super::restart::{self, Daemon, Standing};
use super::{Failed, INSTALLED, Swapped, undo};

/// What is left of an Update that was broken off, by its marker, its copies and this build's version.
enum Left {
    /// Every file was replaced, and this is the release it put in place, not confirmed yet.
    Replaced,
    /// Some of the files may have been replaced, and this is the previous release.
    PartlyReplaced,
    /// It was being undone, or was and the previous daemon is not confirmed yet.
    PartlyUndone,
    /// Nothing: another `keepster` was installed by hand since.
    Stale,
}

impl Left {
    /// What is left in `installation` of the Update `record` is of, whose previous files are `replaced`.
    fn of(record: &Record, installation: &Installation, replaced: &Replaced) -> Self {
        let is_new = is_installed(&record.to);
        // Without the previous `keepster` there is no way back from the new one, and an Update never
        // removes it before it is done.
        let stale = if is_new {
            !installation.has_previous_in(replaced)
        } else {
            !is_installed(&record.from)
        };
        if stale {
            return Self::Stale;
        }

        match record.phase {
            Phase::Undoing => Self::PartlyUndone,
            Phase::Replacing if is_new => Self::Replaced,
            Phase::Replacing => Self::PartlyReplaced,
        }
    }
}

/// Whether `version` is this build's, build metadata included.
fn is_installed(version: &Version) -> bool {
    Version::parse(INSTALLED).is_ok_and(|installed| installed == *version)
}

/// What [`recover`] did, or left to do.
pub(super) enum Recovered {
    /// Nothing of an earlier Update is left, and the installed `keepster` is this file.
    Clear(Identity),
    /// An Update whose daemon is to be restarted, by [`finish`].
    Unfinished(Box<Swapped>),
}

/// See to the Update of `installation` that a marker there tells of, if there is one, as far as no daemon
/// is to be restarted for it; `daemon` is what is to be done with that. Refused while another process
/// holds the marker, and once `attempt` was interrupted.
pub(super) fn recover(
    attempt: &Attempt,
    installation: &Installation,
    daemon: &Daemon,
) -> Result<Recovered, Failed> {
    if !Marker::is_in(installation.directory()) {
        return Ok(Recovered::Clear(installation.identity()?));
    }
    let marker = Marker::of(installation)?;
    let Some(record) = marker.unfinished()? else {
        return attempt.uninterrupted(|| drop_marker(marker, installation));
    };
    let files = installation.left_of(&record.suffix);

    match Left::of(&record, installation, &files) {
        Left::Replaced | Left::PartlyUndone => {
            // As the Update itself, it is seen to its end from here on whatever interrupts it.
            attempt.begin_replacing()?;
            Ok(Recovered::Unfinished(Box::new(Swapped {
                record,
                installation: installation.clone(),
                files,
                daemon: daemon.clone(),
                marker,
            })))
        }
        Left::PartlyReplaced => attempt.uninterrupted(|| {
            let Record { from, to, .. } = &record;
            let broken_off = format!("the update from {from} to {to} that was broken off");
            files
                .put_back(&mut rename_file)
                // The marker stays, with what is still kept aside, for the next run to try again.
                .map_err(|kept| {
                    let why = format!("{broken_off} could not be undone: {kept}");
                    Failed::told_as_is(why, exit::OTHER)
                })?;
            if !files.is_empty() {
                println!("{broken_off} was undone: the previous files are back in place");
            }
            drop_marker(marker, installation)
        }),
        Left::Stale => attempt.uninterrupted(|| drop_marker(marker, installation)),
    }
}

/// End what `marker` tells of `installation`, there being nothing more to do about it.
fn drop_marker(marker: Marker, installation: &Installation) -> Result<Recovered, Failed> {
    // Asked while the marker is held, so that no other Update can have replaced it in between.
    let program = installation.identity()?;
    marker.end(installation);

    Ok(Recovered::Clear(program))
}

/// Finish the Update `swapped`, which was broken off, or its undoing, instead of the Update asked for,
/// which `named` the version to install, if it did.
pub(super) async fn finish(swapped: Swapped, named: Option<Version>) -> Result<Standing, Failed> {
    if swapped.record.phase == Phase::Undoing {
        return Err(undo::resume(swapped).await);
    }
    let Record { from, to, .. } = swapped.record.clone();
    let done = format!("the update from {from} to {to} that was broken off was finished");
    let mut standing = restart::finish(swapped, &done).await?;
    standing
        .said
        .push_str("\nrun `keepster update` again to look for a newer release");
    if let Some(named) = named.filter(|named| *named != to) {
        standing.not_done.push(format!(
            "Keepster {named} was not installed; run `keepster update --version {named}` again"
        ));
    }

    Ok(standing)
}

/// Remove what finished Updates left in `installation`, such as a file then running on Windows. What
/// belongs to an Update that runs, or was broken off, stays.
pub(super) fn clear_moved_aside(installation: &Installation) {
    if let Some(marker) = marker_to_clear(installation) {
        if matches!(marker.recorded(), Ok(None)) {
            marker.end(installation);
        }
    }
}

/// The marker of `installation`, held for clearing what Updates left there. None when nothing was left,
/// which is no reason to make one, and when it cannot be locked, whatever the reason: another Update may
/// hold it.
fn marker_to_clear(installation: &Installation) -> Option<Marker> {
    let directory = installation.directory();
    if !Marker::is_in(directory) && !installation.has_leftovers() {
        return None;
    }

    Marker::lock(directory).ok()
}

/// What `keepster install` does about Updates of the installation `exe` is run from, once its daemon
/// answers: remove what finished ones left, and with it what is left of one that was broken off when only
/// that answer was missing, or when it was replaced by hand. One that is half done, or half undone, stays
/// as it is, and the person is told.
pub(crate) fn after_install(exe: &Path) {
    // One that cannot be resolved has no directory to look in.
    let Ok(installation) = Installation::of(exe) else {
        return;
    };
    let Some(marker) = marker_to_clear(&installation) else {
        return;
    };
    // One that cannot be read may tell of an Update, and stays.
    let Ok(recorded) = marker.recorded() else {
        return;
    };
    if let Some(record) = recorded {
        let files = installation.left_of(&record.suffix);
        match Left::of(&record, &installation, &files) {
            Left::Replaced | Left::Stale => {}
            Left::PartlyReplaced | Left::PartlyUndone => {
                eprintln!(
                    "keepster: an update to {} was broken off; `keepster update` finishes or undoes it",
                    record.to
                );
                return;
            }
        }
    }
    marker.end(&installation);
}

#[cfg(test)]
mod tests;
