//! Taking a release's files: `SHA256SUMS` as text, and an archive checked against its line in it.

use std::fmt::Write as _;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

use sha2::{Digest, Sha256};

use super::releases::{Releases, Unfetched};

/// How much of a `SHA256SUMS` is read: a release lists a handful of files.
const TEXT_LIMIT: u64 = 1024 * 1024;

/// The releases' `file` as text.
pub(super) fn text(releases: &Releases, file: &str) -> Result<String, Unfetched> {
    let mut text = String::new();
    releases
        .open(file)?
        .take(TEXT_LIMIT)
        .read_to_string(&mut text)
        .map_err(|error| Unfetched {
            why: releases.unfetched(file, error),
            missing: false,
        })?;

    Ok(text)
}

/// Save the releases' `file` at `into`, hashing it as it arrives, and refuse it unless its SHA-256 is
/// `sha256`, in hexadecimal of either case.
pub(super) fn checked(
    releases: &Releases,
    file: &str,
    sha256: &str,
    into: &Path,
) -> Result<(), String> {
    let unfetched = |error: std::io::Error| releases.unfetched(file, error);
    let unsaved = |error: std::io::Error| format!("could not save {}: {error}", into.display());
    let mut from = releases.open(file).map_err(|unfetched| unfetched.why)?;
    let mut to = File::create(into).map_err(unsaved)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 64 * 1024];
    loop {
        let read = from.read(&mut buffer).map_err(unfetched)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        to.write_all(&buffer[..read]).map_err(unsaved)?;
    }
    let found = hasher
        .finalize()
        .iter()
        .fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        });
    if !found.eq_ignore_ascii_case(sha256) {
        return Err(format!(
            "{} does not match its checksum in SHA256SUMS",
            releases.location(file)
        ));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update::releases::tests::file_url;

    /// The SHA-256 of `the archive`, as `sha256sum` prints it.
    const CHECKSUM: &str = "c8d18c54d108f4f0237eb4e1c4473cfd3dbd267afe97c2d967003bda0f546e08";

    /// A releases folder holding `archive`, a file saying `the archive`, and the releases it is.
    fn releases() -> (tempfile::TempDir, Releases) {
        let folder = tempfile::tempdir().expect("a folder");
        std::fs::write(folder.path().join("archive"), "the archive").expect("a file");
        let releases =
            Releases::from_setting(Some(file_url(folder.path()).into())).expect("a releases root");
        (folder, releases)
    }

    #[test]
    fn an_archive_that_matches_its_checksum_is_saved_whatever_the_case_of_the_hexadecimal() {
        for checksum in [CHECKSUM.to_owned(), CHECKSUM.to_uppercase()] {
            let (folder, releases) = releases();
            let into = folder.path().join("saved");

            checked(&releases, "archive", &checksum, &into).expect("it matches");

            assert_eq!(std::fs::read(&into).expect("saved"), b"the archive");
        }
    }

    #[test]
    fn an_archive_that_does_not_match_its_checksum_is_refused() {
        let (folder, releases) = releases();

        let refused = checked(
            &releases,
            "archive",
            &"0".repeat(64),
            &folder.path().join("saved"),
        )
        .expect_err("another checksum");

        assert!(
            refused.contains("archive does not match its checksum"),
            "{refused}"
        );
    }

    #[test]
    fn a_download_that_cannot_be_saved_names_where_it_could_not_go() {
        let (folder, releases) = releases();
        let into = folder.path().join("no-such-folder/saved");

        let refused = checked(&releases, "archive", CHECKSUM, &into).expect_err("nowhere to go");

        assert!(
            refused.starts_with(&format!("could not save {}: ", into.display())),
            "{refused}"
        );
    }

    #[test]
    fn a_text_file_is_read_whole() {
        let (_folder, releases) = releases();

        assert_eq!(text(&releases, "archive").as_deref(), Ok("the archive"));
    }
}
