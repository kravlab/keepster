//! Putting new binaries in place of installed ones, all of them or none.
//!
//! A running executable cannot be written over everywhere, and on Windows cannot be replaced, but it can
//! be renamed. So on Windows each installed file is moved aside and the new one renamed into its place.
//! Elsewhere the new one is renamed over the installed file, which is atomic, so there is a program at the
//! installed path at every moment, and the old file is kept aside first: by a hard link, or by a copy
//! where that is refused. The files kept aside stay, as the previous release, so that an Update whose
//! daemon does not come up can put them back, until they are cleared.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use keepster_cli::exit;

use super::Failed;

pub(super) mod leftovers;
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

/// `std::fs::rename`, as [`replace`] and [`Replaced::put_back`] take it: what they are given everywhere
/// but in a test of a rename failing.
pub(super) fn rename_file(from: &Path, to: &Path) -> io::Result<()> {
    fs::rename(from, to)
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
        leftovers::clear_staged(&file.installed);
    }
    // Every new file is beside its final name before any installed one is touched, so what can fail
    // for lack of space or of permission fails with the installation as it was.
    let staged: Vec<PathBuf> = files
        .iter()
        .map(|file| leftovers::staged(&file.installed, suffix))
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
        let moved = Moved::of(&file.installed, suffix);
        let failed = |error| format!("could not replace {}: {error}", file.installed.display());
        if windows {
            rename(&file.installed, &moved.aside).map_err(failed)?;
            replaced.files.push(moved);
            rename(staged, &file.installed).map_err(failed)
        } else {
            let copying = leftovers::copying(&file.installed, suffix);
            keep(&file.installed, &moved.aside, &copying, link, rename).map_err(failed)?;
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

    Err(match put_back {
        Ok(()) => Failed::from(why),
        Err(_) => Failed::told_as_is(why, exit::OTHER),
    })
}

impl Replaced {
    /// What the run of `suffix`, which is no more, replaced of the files `installed`, in the order it did,
    /// as far as it can still be put back: the files whose previous one is still kept aside. `windows` is
    /// as [`replace`] takes it.
    pub(super) fn left_of(installed: &[PathBuf], suffix: &str, windows: bool) -> Self {
        let files = installed
            .iter()
            .map(|installed| Moved::of(installed, suffix))
            .filter(|moved| moved.aside.exists())
            .collect();

        Self { files, windows }
    }

    /// Whether there is nothing to put back.
    pub(super) fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Whether the previous `installed` can be put back.
    pub(super) fn holds(&self, installed: &Path) -> bool {
        self.files.iter().any(|moved| moved.installed == installed)
    }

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
    /// `installed` as the run of `suffix` moves it aside.
    fn of(installed: &Path, suffix: &str) -> Self {
        Self {
            installed: installed.to_owned(),
            aside: leftovers::aside(installed, suffix),
            staged: leftovers::staged(installed, suffix),
        }
    }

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
/// or where that is refused by a copy. That is made at `copying` and renamed with `rename` once it is
/// whole and on the disk: half of one at `aside` would be put back over the good file.
fn keep(
    installed: &Path,
    aside: &Path,
    copying: &Path,
    link: &mut dyn FnMut(&Path, &Path) -> io::Result<()>,
    rename: &mut dyn FnMut(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    // Whatever the refusal: a filesystem with no hard links does not say so in one way only.
    if link(installed, aside).is_ok() {
        return Ok(());
    }

    fs::copy(installed, copying)
        .and_then(|_| sync(copying))
        .and_then(|()| rename(copying, aside))
        .inspect_err(|_| {
            // What was copied before it stopped; nothing can be done about one that will not go.
            let _ = fs::remove_file(copying);
        })
}

/// Remove the staged copies that are still there.
fn remove(staged: &[PathBuf]) {
    for path in staged {
        // One renamed into place is gone already, and nothing can be done about one that will not go.
        let _ = fs::remove_file(path);
    }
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

    sync(staged)
}

/// Have what is in the file at `path` on the disk.
fn sync(path: &Path) -> io::Result<()> {
    // Windows flushes only a file opened for writing, which elsewhere a program's mode may not allow.
    fs::OpenOptions::new()
        .read(true)
        .write(cfg!(windows))
        .open(path)?
        .sync_all()
}
