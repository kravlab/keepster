//! Releases faked for the tests of `keepster update`: the archives, and a folder of GitHub's layout
//! that one is published in.
//!
//! Nothing here is taken from the code under test: the caller names the version and the target, so
//! that they stay the test's own expectation.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use lzma_rust2::{XzOptions, XzWriter};
use sha2::{Digest, Sha256};

/// The format of a release's archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// What every platform but Windows has.
    TarXz,
    /// What Windows has.
    Zip,
}

impl Format {
    /// The format of the release for the platform the tests run on.
    pub const NATIVE: Self = if cfg!(windows) {
        Self::Zip
    } else {
        Self::TarXz
    };

    /// Write at `path` an archive of this format holding `entries`, each a path in it and what the
    /// file there says, every one of them executable where the format records it.
    ///
    /// Panics when the archive cannot be written.
    pub fn write<N: AsRef<str>>(self, path: &Path, entries: &[(N, &str)]) {
        let file = File::create(path).expect("the archive");
        match self {
            Self::TarXz => {
                let xz = XzWriter::new(file, XzOptions::default()).expect("xz");
                let mut tar = tar::Builder::new(xz);
                for (name, content) in entries {
                    let mut header = tar::Header::new_gnu();
                    header.set_size(content.len() as u64);
                    header.set_mode(0o755);
                    tar.append_data(&mut header, name.as_ref(), content.as_bytes())
                        .expect("an entry");
                }
                tar.into_inner().expect("the tar").finish().expect("the xz");
            }
            Self::Zip => {
                let mut zip = zip::ZipWriter::new(file);
                let deflated = zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated);
                for (name, content) in entries {
                    zip.start_file(name.as_ref(), deflated).expect("an entry");
                    zip.write_all(content.as_bytes()).expect("its content");
                }
                zip.finish().expect("the zip");
            }
        }
    }

    /// The ending of an archive's name.
    const fn suffix(self) -> &'static str {
        match self {
            Self::TarXz => ".tar.xz",
            Self::Zip => ".zip",
        }
    }
}

/// Where [`publish`] puts the archive of the release `version` for `target` in the releases folder
/// `releases`.
pub fn archive_path(releases: &Path, version: &str, target: &str, format: Format) -> PathBuf {
    releases.join(format!(
        "download/v{version}/keepster-{version}-{target}{}",
        format.suffix()
    ))
}

/// Publish in the releases folder `releases` the release `version` for `target`, holding `binaries`,
/// each a file name and what the file says, and make it the latest.
///
/// Panics when a file of the release cannot be written.
pub fn publish<N: AsRef<str>>(
    releases: &Path,
    version: &str,
    target: &str,
    format: Format,
    binaries: &[(N, &str)],
) {
    let archive = archive_path(releases, version, target, format);
    let folder = archive.parent().expect("the release's folder");
    std::fs::create_dir_all(folder).expect("the release");
    let entries: Vec<(String, &str)> = binaries
        .iter()
        .map(|(name, content)| {
            let path = format!("keepster-{version}-{target}/{}", name.as_ref());
            (path, *content)
        })
        .collect();
    format.write(&archive, &entries);

    let file = archive.file_name().expect("a name").to_string_lossy();
    let listed = checksum(&std::fs::read(&archive).expect("the archive"));
    let sums = format!("{listed}  {file}\n");
    std::fs::write(folder.join("SHA256SUMS"), &sums).expect("its checksums");
    let latest = releases.join("latest/download");
    std::fs::create_dir_all(&latest).expect("the latest");
    std::fs::write(latest.join("SHA256SUMS"), sums).expect("its checksums");
}

/// The SHA-256 of `bytes` in lowercase hex, as `SHA256SUMS` lists it.
pub fn checksum(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
