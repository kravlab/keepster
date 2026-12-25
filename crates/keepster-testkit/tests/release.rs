//! The releases faked for the tests of `keepster update`: what is published where, and what the
//! listed checksum is of.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use keepster_testkit::release::{Format, checksum, publish};
use lzma_rust2::XzReader;

mod common;

use common::scratch;

/// Every file of the archive at `path`, and what it says.
fn unpacked(format: Format, path: &Path) -> BTreeMap<String, String> {
    let file = File::open(path).expect("the archive");
    let mut files = BTreeMap::new();
    match format {
        Format::TarXz => {
            let mut tar = tar::Archive::new(XzReader::new(file, true));
            for entry in tar.entries().expect("a tar") {
                let mut entry = entry.expect("an entry");
                let name = entry.path().expect("its path").display().to_string();
                let mut content = String::new();
                entry.read_to_string(&mut content).expect("its content");
                files.insert(name, content);
            }
        }
        Format::Zip => {
            let mut zip = zip::ZipArchive::new(file).expect("a zip");
            for index in 0..zip.len() {
                let mut entry = zip.by_index(index).expect("an entry");
                let mut content = String::new();
                entry.read_to_string(&mut content).expect("its content");
                files.insert(entry.name().to_owned(), content);
            }
        }
    }
    files
}

#[test]
fn a_release_is_published_as_the_latest_in_githubs_layout() {
    for (format, file) in [
        (Format::TarXz, "keepster-1.2.3-some-target.tar.xz"),
        (Format::Zip, "keepster-1.2.3-some-target.zip"),
    ] {
        let releases = scratch();
        let binaries = [("keepster", "new"), ("keepster-tray", "new tray")];

        publish(releases.path(), "1.2.3", "some-target", format, &binaries);

        let archive = releases.path().join("download/v1.2.3").join(file);
        let folder = "keepster-1.2.3-some-target";
        assert_eq!(
            unpacked(format, &archive),
            BTreeMap::from([
                (format!("{folder}/keepster"), "new".to_owned()),
                (format!("{folder}/keepster-tray"), "new tray".to_owned()),
            ])
        );
        let listed = format!(
            "{}  {file}\n",
            checksum(&std::fs::read(&archive).expect("the archive"))
        );
        for sums in ["download/v1.2.3/SHA256SUMS", "latest/download/SHA256SUMS"] {
            let said = std::fs::read_to_string(releases.path().join(sums)).expect(sums);
            assert_eq!(said, listed, "{sums}");
        }
    }
}

#[test]
fn a_checksum_is_the_sha_256_in_lowercase_hex() {
    // The "abc" example of FIPS 180-2.
    assert_eq!(
        checksum(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}
