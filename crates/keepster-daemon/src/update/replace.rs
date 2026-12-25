//! Putting new binaries in place of installed ones, all of them or none.
//!
//! A running executable cannot be written over everywhere, and on Windows cannot be replaced, but it can
//! be renamed. So on Windows each installed file is moved aside and the new one renamed into its place.
//! Elsewhere the new one is renamed over the installed file, which is atomic, so there is a program at the
//! installed path at every moment, and the old file is kept aside first: by a hard link, or by a copy
//! where that is refused. The files kept aside stay, as the previous release.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use keepster_cli::exit;

use super::Failed;

#[cfg(test)]
mod tests;

/// One binary to replace.
pub(super) struct Replacement {
    /// The file to put in place.
    pub(super) new: PathBuf,
    /// The installed file it replaces.
    pub(super) installed: PathBuf,
}

/// Replace every installed file of `files`, one after another in the order given, keeping each old one as
/// `<name>.old-<suffix>`. A failure leaves the directory as it was, unless putting an old file back fails
/// too, which the error says, with where that file is. What earlier runs that died left staged for these
/// files is removed first.
///
/// `windows` picks the platform's way, and is a parameter so that both are tested on any platform. The
/// links are made with `link` and the renames with `rename`, which are `std::fs::hard_link` and
/// `std::fs::rename` but in a test of their failing.
pub(super) fn replace(
    files: &[Replacement],
    suffix: &str,
    windows: bool,
    link: &mut dyn FnMut(&Path, &Path) -> io::Result<()>,
    rename: &mut dyn FnMut(&Path, &Path) -> io::Result<()>,
) -> Result<(), Failed> {
    for file in files {
        remove_leftovers(&file.installed);
    }
    // Every new file is beside its final name before any installed one is touched, so what can fail
    // for lack of space or of permission fails with the installation as it was.
    let staged: Vec<PathBuf> = files
        .iter()
        .map(|file| {
            let mut name = staged_prefix(&file.installed);
            name.push(suffix);
            file.installed.with_file_name(name)
        })
        .collect();
    for (file, copy) in files.iter().zip(&staged) {
        if let Err(error) = stage(&file.new, copy) {
            remove(&staged);
            return Err(format!("could not write {}: {error}", copy.display()).into());
        }
    }
    // The installed files to put back should a later step fail, and where each one is kept.
    let mut moved = Vec::new();
    let swapped = files.iter().zip(&staged).try_for_each(|(file, staged)| {
        let mut name = file_name(&file.installed).to_owned();
        name.push(format!(".old-{suffix}"));
        let aside = file.installed.with_file_name(name);
        let failed = |error| format!("could not replace {}: {error}", file.installed.display());
        if windows {
            rename(&file.installed, &aside).map_err(failed)?;
            moved.push((&file.installed, aside));
            rename(staged, &file.installed).map_err(failed)
        } else {
            keep(&file.installed, &aside, link).map_err(failed)?;
            // Over the installed file, atomically: its path is never without a program.
            rename(staged, &file.installed).map_err(|error| {
                // The installed file is as it was, so what was kept of it goes rather than back.
                let _ = fs::remove_file(&aside);
                failed(error)
            })?;
            moved.push((&file.installed, aside));
            Ok(())
        }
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

    Err(Failed {
        why,
        say_unchanged: unchanged,
        code: exit::OTHER,
    })
}

/// Keep what is at `installed` at `aside` too, leaving it where it is: by a hard link made with `link`,
/// or by a copy where that is refused.
fn keep(
    installed: &Path,
    aside: &Path,
    link: &mut dyn FnMut(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    // Whatever the refusal: a filesystem with no hard links does not say so in one way only.
    if link(installed, aside).is_ok() {
        return Ok(());
    }

    fs::copy(installed, aside).map(drop).inspect_err(|_| {
        // What was copied before it stopped; nothing can be done about one that will not go.
        let _ = fs::remove_file(aside);
    })
}

/// Remove the staged copies that are still there.
fn remove(staged: &[PathBuf]) {
    for path in staged {
        // One renamed into place is gone already, and nothing can be done about one that will not go.
        let _ = fs::remove_file(path);
    }
}

/// Remove the copies staged for `installed` by runs that died before they could: the files beside it
/// named as [`staged_prefix`] has it, followed by the 16 hexadecimal digits an Update's suffix is.
fn remove_leftovers(installed: &Path) {
    let prefix = staged_prefix(installed);
    let Some(entries) = installed.parent().and_then(|bin| fs::read_dir(bin).ok()) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let suffix = name
            .as_encoded_bytes()
            .strip_prefix(prefix.as_encoded_bytes());
        if suffix.is_some_and(|it| it.len() == 16 && it.iter().all(u8::is_ascii_hexdigit)) {
            // One that will not go is in the way of nothing: this run's copies have another suffix.
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// What the name of a copy staged for `installed` begins with, its suffix following.
fn staged_prefix(installed: &Path) -> OsString {
    let mut name = OsString::from(".");
    name.push(file_name(installed));
    name.push(".new-");

    name
}

/// The last part of `path`, which every installed file has.
fn file_name(path: &Path) -> &OsStr {
    path.file_name().unwrap_or(path.as_os_str())
}

/// Copy `new` to `staged`, as a program anyone may run, and onto the disk: what takes an installed
/// file's place must not be left empty by a crash that follows.
fn stage(new: &Path, staged: &Path) -> io::Result<()> {
    fs::copy(new, staged)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        fs::set_permissions(staged, fs::Permissions::from_mode(0o755))?;
    }

    // Opened for writing, without which Windows does not flush a file.
    fs::OpenOptions::new().write(true).open(staged)?.sync_all()
}
