//! Unpacking the binaries from a release's archive.
//!
//! Each archive holds them in a folder of its own name. Both formats' readers are compiled into the
//! tests of every platform, so that neither goes untested where the other one is used.

use std::fs::File;
use std::io::{self, BufReader};
use std::path::Path;

#[cfg(any(not(windows), test))]
use lzma_rust2::XzReader;

/// The ending of this platform's release archive.
pub(super) const SUFFIX: &str = if cfg!(windows) { ".zip" } else { ".tar.xz" };

/// Unpack the files `names` of the folder `folder` of this platform's `archive` into `into`; every
/// one of them must be there.
pub(super) fn extract(
    archive: &Path,
    folder: &str,
    names: &[String],
    into: &Path,
) -> Result<(), String> {
    #[cfg(windows)]
    let read: Reader = zip_file;
    #[cfg(not(windows))]
    let read: Reader = tar_xz;

    extract_with(read, archive, folder, names, into)
}

/// Write each of the files `names` that the archive holds in its folder `folder` into `into`, under
/// that name: where a file goes is never taken from the archive.
type Reader = fn(&Path, &str, &[String], &Path) -> io::Result<()>;

/// Unpack `names` with `read`.
fn extract_with(
    read: Reader,
    archive: &Path,
    folder: &str,
    names: &[String],
    into: &Path,
) -> Result<(), String> {
    read(archive, folder, names, into).map_err(|error| error.to_string())?;
    match names.iter().find(|name| !into.join(name).is_file()) {
        Some(missing) => Err(format!("it holds no {folder}/{missing}")),
        None => Ok(()),
    }
}

/// The reader of the `.tar.xz` every platform but Windows has.
#[cfg(any(not(windows), test))]
fn tar_xz(archive: &Path, folder: &str, names: &[String], into: &Path) -> io::Result<()> {
    let xz = XzReader::new(BufReader::new(File::open(archive)?), true);
    for entry in tar::Archive::new(xz).entries()? {
        let mut entry = entry?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let wanted = {
            let path = entry.path()?;
            names
                .iter()
                .find(|name| *path == *Path::new(folder).join(name))
        };
        let Some(name) = wanted else {
            continue;
        };
        io::copy(&mut entry, &mut File::create(into.join(name))?)?;
    }

    Ok(())
}

/// The reader of the `.zip` Windows has.
#[cfg(any(windows, test))]
fn zip_file(archive: &Path, folder: &str, names: &[String], into: &Path) -> io::Result<()> {
    let mut zip = zip::ZipArchive::new(BufReader::new(File::open(archive)?))?;
    for name in names {
        match zip.by_name(&format!("{folder}/{name}")) {
            Ok(mut entry) => {
                io::copy(&mut entry, &mut File::create(into.join(name))?)?;
            }
            Err(zip::result::ZipError::FileNotFound) => {}
            Err(error) => return Err(error.into()),
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use keepster_testkit::release::Format;

    use super::*;

    const FOLDER: &str = "keepster-1.2.3-some-target";

    /// The two binaries' names.
    fn names() -> [String; 2] {
        ["keepster".to_owned(), "keepster-tray".to_owned()]
    }

    /// A release archive's entries: the binaries, and what `update` leaves in it.
    fn release() -> Vec<(String, &'static str)> {
        vec![
            (format!("{FOLDER}/LICENSE"), "MIT"),
            (format!("{FOLDER}/keepster"), "the new keepster"),
            (format!("{FOLDER}/keepster-tray"), "the new tray"),
            ("another-folder/keepster".to_owned(), "not this one"),
        ]
    }

    /// The names of the files in `directory`, in order.
    fn listing(directory: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(directory)
            .expect("a directory")
            .map(|entry| {
                entry
                    .expect("an entry")
                    .file_name()
                    .into_string()
                    .expect("UTF-8")
            })
            .collect();
        names.sort();
        names
    }

    /// Each archive format, as a test writes it, and its reader.
    const FORMATS: &[(Format, Reader)] = &[(Format::TarXz, tar_xz), (Format::Zip, zip_file)];

    #[test]
    fn only_the_two_binaries_of_the_releases_folder_are_unpacked() {
        for (format, read) in FORMATS {
            let directory = tempfile::tempdir().expect("a directory");
            let archive = directory.path().join("release");
            format.write(&archive, &release());
            let into = directory.path().join("into");
            std::fs::create_dir(&into).expect("the destination");

            extract_with(*read, &archive, FOLDER, &names(), &into).expect("unpacked");

            assert_eq!(listing(&into), ["keepster", "keepster-tray"]);
            for (name, content) in [
                ("keepster", "the new keepster"),
                ("keepster-tray", "the new tray"),
            ] {
                let unpacked = std::fs::read_to_string(into.join(name)).expect("it");
                assert_eq!(unpacked, content);
            }
        }
    }

    #[test]
    fn a_binary_the_archive_does_not_hold_is_an_error_naming_it() {
        for (format, read) in FORMATS {
            let directory = tempfile::tempdir().expect("a directory");
            let archive = directory.path().join("release");
            let mut entries = release();
            entries.retain(|(name, _)| !name.ends_with("keepster-tray"));
            format.write(&archive, &entries);
            let into = tempfile::tempdir().expect("a destination");

            let refused = extract_with(*read, &archive, FOLDER, &names(), into.path())
                .expect_err("a binary is missing");

            assert!(
                refused.contains(&format!("no {FOLDER}/keepster-tray")),
                "{refused}"
            );
        }
    }

    #[test]
    fn an_archive_that_cannot_be_read_is_an_error_saying_why() {
        for (_, read) in FORMATS {
            let directory = tempfile::tempdir().expect("a directory");
            let archive = directory.path().join("release");
            std::fs::write(&archive, "not an archive at all").expect("a file");

            let refused = extract_with(*read, &archive, FOLDER, &names(), directory.path())
                .expect_err("unreadable");

            assert!(!refused.contains("it holds no"), "{refused}");
        }
    }
}
