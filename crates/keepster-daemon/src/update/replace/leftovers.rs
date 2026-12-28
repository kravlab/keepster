//! The files an Update puts beside an installed binary: what they are named, and the removing of those
//! that runs left.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};

/// Remove what runs left beside `installed`: the previous files kept aside, and the copies of runs that
/// died before they could remove them. Only for who holds the installation's marker with no unfinished
/// Update in it (see [`marker`](super::super::marker)): the files kept aside are that Update's way back.
pub(in crate::update) fn clear(installed: &Path) {
    for prefix in prefixes(installed) {
        remove(installed, &prefix);
    }
}

/// Whether runs left anything beside `installed` that [`clear`] would remove.
pub(in crate::update) fn are_left(installed: &Path) -> bool {
    prefixes(installed)
        .iter()
        .any(|prefix| !left(installed, prefix).is_empty())
}

/// Remove the copies of new files staged for `installed` by runs that died.
pub(super) fn clear_staged(installed: &Path) {
    remove(installed, &staged_prefix(installed));
}

/// Where the file staged for `installed` by the run of `suffix` is.
pub(super) fn staged(installed: &Path, suffix: &str) -> PathBuf {
    named(installed, staged_prefix(installed), suffix)
}

/// Where the run of `suffix` keeps the previous `installed` aside.
pub(super) fn aside(installed: &Path, suffix: &str) -> PathBuf {
    named(installed, aside_prefix(installed), suffix)
}

/// Where the run of `suffix` makes a copy of `installed`, until it is whole and goes by the name of
/// [`aside`].
pub(super) fn copying(installed: &Path, suffix: &str) -> PathBuf {
    named(installed, copying_prefix(installed), suffix)
}

/// The path beside `installed` whose name is `prefix` and then `suffix`.
fn named(installed: &Path, mut prefix: OsString, suffix: &str) -> PathBuf {
    prefix.push(suffix);

    installed.with_file_name(prefix)
}

/// What the names of all the files an Update puts beside `installed` begin with.
fn prefixes(installed: &Path) -> [OsString; 3] {
    [
        aside_prefix(installed),
        copying_prefix(installed),
        staged_prefix(installed),
    ]
}

/// What the name of a file staged for `installed` begins with, its suffix following.
fn staged_prefix(installed: &Path) -> OsString {
    prefix(&[OsStr::new("."), file_name(installed), OsStr::new(".new-")])
}

/// What the name `installed` is kept aside under begins with, its suffix following.
fn aside_prefix(installed: &Path) -> OsString {
    prefix(&[file_name(installed), OsStr::new(".old-")])
}

/// What the name of an unfinished copy of `installed` begins with, its suffix following.
fn copying_prefix(installed: &Path) -> OsString {
    prefix(&[OsStr::new("."), file_name(installed), OsStr::new(".copy-")])
}

/// `parts` one after another.
fn prefix(parts: &[&OsStr]) -> OsString {
    parts.iter().copied().collect()
}

/// The last part of `path`, which every installed file has.
fn file_name(path: &Path) -> &OsStr {
    path.file_name().unwrap_or(path.as_os_str())
}

/// Remove the files beside `installed` that [`left`] finds.
fn remove(installed: &Path, prefix: &OsStr) {
    for path in left(installed, prefix) {
        // One that will not go is in the way of nothing: each run's files have a suffix of their own.
        let _ = fs::remove_file(path);
    }
}

/// The files beside `installed` that are named `prefix` followed by the 16 hexadecimal digits an Update's
/// suffix is. None in a directory that cannot be read.
fn left(installed: &Path, prefix: &OsStr) -> Vec<PathBuf> {
    let Some(entries) = installed.parent().and_then(|bin| fs::read_dir(bin).ok()) else {
        return Vec::new();
    };

    entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            let suffix = name
                .as_encoded_bytes()
                .strip_prefix(prefix.as_encoded_bytes());
            suffix.is_some_and(|it| it.len() == 16 && it.iter().all(u8::is_ascii_hexdigit))
        })
        .map(|entry| entry.path())
        .collect()
}
