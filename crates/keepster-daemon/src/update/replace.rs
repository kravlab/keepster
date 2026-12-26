//! Putting new binaries in place of installed ones, all of them or none.
//!
//! A running executable cannot be written over everywhere, and on Windows cannot be replaced, but it can
//! be renamed. So on Windows each installed file is moved aside and the new one renamed into its place.
//! Elsewhere the new one is renamed over the installed file, which is atomic, so there is a program at the
//! installed path at every moment, and the old file is kept aside first: by a hard link, or by a copy
//! where that is refused. The files kept aside stay, as the previous release, so that an Update whose
//! daemon does not come up can put them back, until they are cleared.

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

/// The files one run replaced, and where each previous one is kept.
#[derive(Debug)]
pub(super) struct Replaced {
    /// In the order they were replaced in.
    files: Vec<Moved>,
    /// Whether they were replaced in Windows' way, and are to be put back in it.
    windows: bool,
}

/// One installed file that was moved aside.
#[derive(Debug)]
struct Moved {
    /// Where it was, and where the new one is.
    installed: PathBuf,
    /// Where it is kept.
    aside: PathBuf,
    /// The name the new file was staged under, free once that is in place.
    staged: PathBuf,
}

/// Replace every installed file of `files`, one after another in the order given, keeping each old one as
/// `<name>.old-<suffix>`, and return them as they can be put back. A failure leaves the directory as it
/// was, unless putting an old file back fails too, which the error says, with where that file is. What
/// earlier runs that died left staged for these files is removed first.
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
) -> Result<Replaced, Failed> {
    for file in files {
        remove_leftovers(&file.installed, &staged_prefix(&file.installed));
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
    // What to put back should a later step fail.
    let mut replaced = Replaced {
        files: Vec::new(),
        windows,
    };
    let swapped = files.iter().zip(&staged).try_for_each(|(file, staged)| {
        let mut name = aside_prefix(&file.installed);
        name.push(suffix);
        let aside = file.installed.with_file_name(name);
        let moved = Moved {
            installed: file.installed.clone(),
            aside,
            staged: staged.clone(),
        };
        let failed = |error| format!("could not replace {}: {error}", file.installed.display());
        if windows {
            rename(&file.installed, &moved.aside).map_err(failed)?;
            replaced.files.push(moved);
            rename(staged, &file.installed).map_err(failed)
        } else {
            keep(&file.installed, &moved.aside, link).map_err(failed)?;
            // Over the installed file, atomically: its path is never without a program.
            rename(staged, &file.installed).map_err(|error| {
                // The installed file is as it was, so what was kept of it goes rather than back.
                let _ = fs::remove_file(&moved.aside);
                failed(error)
            })?;
            replaced.files.push(moved);
            Ok(())
        }
    });
    let Err(mut why) = swapped else {
        return Ok(replaced);
    };
    let put_back = replaced.put_back(rename);
    if let Err(kept) = &put_back {
        why.push_str(&format!("; {kept}"));
    }
    remove(&staged);

    Err(Failed {
        why,
        say_unchanged: put_back.is_ok(),
        code: exit::OTHER,
    })
}

impl Replaced {
    /// Put every previous file back in place of the new one, the last replaced first, with `rename` as
    /// [`replace`] takes it. One that cannot be put back keeps none of the others from it, and the error
    /// says where it is.
    pub(super) fn put_back(
        &self,
        rename: &mut dyn FnMut(&Path, &Path) -> io::Result<()>,
    ) -> Result<(), String> {
        let kept: Vec<String> = self
            .files
            .iter()
            .rev()
            .filter_map(|file| {
                let error = file.put_back(self.windows, rename).err()?;
                Some(format!(
                    "the previous {} is at {}, and could not be put back: {error}",
                    file.installed.display(),
                    file.aside.display()
                ))
            })
            .collect();

        if kept.is_empty() {
            Ok(())
        } else {
            Err(kept.join("; "))
        }
    }
}

impl Moved {
    /// Put the previous file back in place of the new one, with `rename`, in Windows' way when `windows`.
    fn put_back(
        &self,
        windows: bool,
        rename: &mut dyn FnMut(&Path, &Path) -> io::Result<()>,
    ) -> io::Result<()> {
        if !windows {
            // Over the new file, so that there is a program at the installed path at every moment.
            return rename(&self.aside, &self.installed);
        }
        // The new file may be running by now, and is then renamed but not replaced. It is not there when
        // putting it in place is what failed.
        if self.installed.exists() {
            rename(&self.installed, &self.staged)?;
        }
        rename(&self.aside, &self.installed).inspect_err(|_| {
            // Better the new program at the installed path than none.
            let _ = rename(&self.staged, &self.installed);
        })?;
        // One still running does not go, and is removed as a leftover by a later run.
        let _ = fs::remove_file(&self.staged);

        Ok(())
    }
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

/// Remove what earlier runs left beside `installed`: the previous files kept aside, and the copies staged
/// by runs that died before they could remove them.
pub(super) fn clear(installed: &Path) {
    for prefix in [aside_prefix(installed), staged_prefix(installed)] {
        remove_leftovers(installed, &prefix);
    }
}

/// Remove the files beside `installed` that are named `prefix` followed by the 16 hexadecimal digits an
/// Update's suffix is.
fn remove_leftovers(installed: &Path, prefix: &OsStr) {
    let Some(entries) = installed.parent().and_then(|bin| fs::read_dir(bin).ok()) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let suffix = name
            .as_encoded_bytes()
            .strip_prefix(prefix.as_encoded_bytes());
        if suffix.is_some_and(|it| it.len() == 16 && it.iter().all(u8::is_ascii_hexdigit)) {
            // One that will not go is in the way of nothing: each run's files have a suffix of their own.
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

/// What the name `installed` is kept aside under begins with, its suffix following.
fn aside_prefix(installed: &Path) -> OsString {
    let mut name = file_name(installed).to_owned();
    name.push(".old-");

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
