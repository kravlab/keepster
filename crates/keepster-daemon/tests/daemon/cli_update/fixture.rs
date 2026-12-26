//! What `keepster update` is run on: an installation in a sandbox, and releases faked in a folder of
//! GitHub's layout.

use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Output;

use keepster_testkit::release::{Format, archive_path, publish};
use tokio::process::Command;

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
pub(crate) struct Installation {
    pub(crate) directory: PathBuf,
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

    /// The installed `keepster update` against the releases at `releases`, to be run.
    pub(super) fn command(&self, sandbox: &Sandbox, releases: &str) -> Command {
        let mut command = sandbox.command_of(&self.directory.join("keepster"), &["update"]);
        command.env("KEEPSTER_RELEASES_URL", releases);
        command
    }

    /// Run the installed `keepster update` against the releases at `releases`.
    pub(super) async fn update(&self, sandbox: &Sandbox, releases: &str) -> Output {
        self.update_with(sandbox, releases, &[]).await
    }

    /// Run the installed `keepster update` with the further arguments `args` against the releases at
    /// `releases`.
    pub(super) async fn update_with(
        &self,
        sandbox: &Sandbox,
        releases: &str,
        args: &[&str],
    ) -> Output {
        self.command(sandbox, releases)
            .args(args)
            .output()
            .await
            .expect("keepster update runs")
    }

    /// Every file of the installation directory, and what it holds.
    pub(crate) fn contents(&self) -> BTreeMap<String, Vec<u8>> {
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

/// Expect the file `name` of `contents`, an installation's files, to hold `expected`. A failure names
/// the file and never prints what it holds: the installed binary is hundreds of megabytes.
pub(super) fn assert_holds(contents: &BTreeMap<String, Vec<u8>>, name: &str, expected: &str) {
    assert!(contents[name] == expected.as_bytes(), "{name} differs");
}

/// Expect `found` to be the files `expected` is, each holding the same. A failure names the files that
/// differ and `said`, and never prints what they hold, as [`assert_holds`] does not.
pub(super) fn assert_same_files(
    found: &BTreeMap<String, Vec<u8>>,
    expected: &BTreeMap<String, Vec<u8>>,
    said: &str,
) {
    let differing: BTreeSet<&String> = found
        .keys()
        .chain(expected.keys())
        .filter(|name| found.get(*name) != expected.get(*name))
        .collect();
    assert!(differing.is_empty(), "{differing:?} differ: {said}");
}

/// The releases folder of `sandbox`, and the `SHA256SUMS` of its latest release.
pub(super) fn latest_sums(sandbox: &Sandbox) -> PathBuf {
    sandbox
        .scratch("releases")
        .join("latest/download/SHA256SUMS")
}

/// Put a FIFO nothing writes to in place of the archive of the release `version` that [`release`]
/// published in `sandbox`, so that fetching it never ends. Returns the FIFO, and the archive to write into
/// it for the fetching to end after all.
pub(super) fn hold_archive(sandbox: &Sandbox, version: &str) -> (PathBuf, Vec<u8>) {
    let releases = sandbox.scratch("releases");
    let archive = archive_path(&releases, version, target(), Format::NATIVE);
    let held = std::fs::read(&archive).expect("the archive");
    std::fs::remove_file(&archive).expect("the archive");
    let made = std::process::Command::new("mkfifo")
        .arg(&archive)
        .status()
        .expect("mkfifo runs");
    assert!(made.success(), "mkfifo {}", archive.display());

    (archive, held)
}

/// Publish the release `version`, holding `binaries`, in the releases folder of `sandbox`, make it the
/// latest, and return that folder's URL.
pub(super) fn release(sandbox: &Sandbox, version: &str, binaries: &[(&str, &str)]) -> String {
    let releases = sandbox.scratch("releases");
    publish(&releases, version, target(), Format::NATIVE, binaries);

    format!("file://{}", releases.display())
}
