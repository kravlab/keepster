//! What `keepster update` is run on: an installation in a sandbox, and releases faked in a folder of
//! GitHub's layout.

use std::collections::BTreeMap;
use std::fs::File;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Output;

use lzma_rust2::{XzOptions, XzWriter};
use sha2::{Digest, Sha256};

use crate::cli_lifecycle::{Sandbox, install_copy};

/// What the stand-in tray of the installation says.
const OLD_TRAY: &str = "#!/bin/sh\n# the old tray\n";

/// The binaries of a release the tests publish.
pub(super) const NEW: [(&str, &str); 2] = [
    ("keepster", "#!/bin/sh\n# the new keepster\n"),
    ("keepster-tray", "#!/bin/sh\n# the new tray\n"),
];

/// The release target of the platform the tests run on.
fn target() -> &'static str {
    if cfg!(target_os = "macos") {
        "aarch64-apple-darwin"
    } else if cfg!(target_arch = "aarch64") {
        "aarch64-unknown-linux-musl"
    } else {
        "x86_64-unknown-linux-musl"
    }
}

/// An installation in a sandbox.
pub(super) struct Installation {
    pub(super) directory: PathBuf,
}

impl Installation {
    /// A copy of `keepster` in the sandbox's `bin`, and the stand-in tray beside it.
    pub(super) fn new(sandbox: &Sandbox) -> Self {
        let directory = sandbox.scratch("bin");
        install_copy(
            Path::new(env!("CARGO_BIN_EXE_keepster")),
            &directory.join("keepster"),
        );
        let tray = directory.join("keepster-tray");
        std::fs::write(&tray, OLD_TRAY).expect("the tray");
        std::fs::set_permissions(&tray, std::fs::Permissions::from_mode(0o755)).expect("its mode");

        Self { directory }
    }

    /// Run the installed `keepster update` against the releases at `releases`.
    pub(super) async fn update(&self, sandbox: &Sandbox, releases: &str) -> Output {
        sandbox
            .command_of(&self.directory.join("keepster"), &["update"])
            .env("KEEPSTER_RELEASES_URL", releases)
            .output()
            .await
            .expect("keepster update runs")
    }

    /// Every file of the installation directory, and what it holds.
    pub(super) fn contents(&self) -> BTreeMap<String, Vec<u8>> {
        std::fs::read_dir(&self.directory)
            .expect("the installation directory")
            .map(|entry| {
                let entry = entry.expect("an entry");
                let content = std::fs::read(entry.path()).expect("a file");
                (entry.file_name().into_string().expect("UTF-8"), content)
            })
            .collect()
    }

    /// Whether the file `name` of the installation may be run.
    pub(super) fn is_executable(&self, name: &str) -> bool {
        let mode = std::fs::metadata(self.directory.join(name))
            .expect("the file")
            .permissions()
            .mode();
        mode & 0o111 == 0o111
    }
}

/// The releases folder of `sandbox`, and the `SHA256SUMS` of its latest release.
pub(super) fn latest_sums(sandbox: &Sandbox) -> PathBuf {
    sandbox
        .scratch("releases")
        .join("latest/download/SHA256SUMS")
}

/// Publish the release `version`, holding `binaries`, in the releases folder of `sandbox`, make it the
/// latest, and return that folder's URL.
pub(super) fn release(sandbox: &Sandbox, version: &str, binaries: &[(&str, &str)]) -> String {
    let releases = sandbox.scratch("releases");
    let folder = releases.join(format!("download/v{version}"));
    std::fs::create_dir_all(&folder).expect("the release");
    let name = format!("keepster-{version}-{}", target());
    let archive = folder.join(format!("{name}.tar.xz"));

    let file = File::create(&archive).expect("the archive");
    let xz = XzWriter::new(file, XzOptions::default()).expect("xz");
    let mut tar = tar::Builder::new(xz);
    for (binary, content) in binaries {
        let mut header = tar::Header::new_gnu();
        header.set_size(content.len() as u64);
        header.set_mode(0o755);
        tar.append_data(&mut header, format!("{name}/{binary}"), content.as_bytes())
            .expect("an entry");
    }
    tar.into_inner().expect("the tar").finish().expect("the xz");

    let checksum: String = Sha256::digest(std::fs::read(&archive).expect("the archive"))
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let sums = format!("{checksum}  {name}.tar.xz\n");
    std::fs::write(folder.join("SHA256SUMS"), &sums).expect("its checksums");
    let latest = latest_sums(sandbox);
    std::fs::create_dir_all(latest.parent().expect("a parent")).expect("the latest");
    std::fs::write(latest, sums).expect("its checksums");

    format!("file://{}", releases.display())
}
