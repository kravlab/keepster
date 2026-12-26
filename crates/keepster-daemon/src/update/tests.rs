//! A whole Update, against releases faked in a folder of GitHub's layout, of an installation of
//! stand-in binaries. Nothing is run and nothing is asked of the network.
//!
//! These scenarios repeat, on purpose, those the Sandbox runs with the real binary
//! (`tests/daemon/cli_update.rs`): the Sandbox is Unix only, so these are the only run on Windows.

use keepster_testkit::release::{Format, publish};
use std::collections::BTreeMap;
use std::env::consts::EXE_SUFFIX;
use tempfile::TempDir;

use super::releases::tests::file_url;
use super::*;

mod broken_off;
mod named;

/// This build's version: what the installation is.
const INSTALLED: &str = env!("CARGO_PKG_VERSION");

/// A daemon that is neither started nor restarted.
fn unsupervised() -> Daemon {
    Daemon::Unsupervised {
        why: "it is a test".to_owned(),
        control_path: None,
    }
}

/// An installation of the old binaries, and a releases folder with nothing published in it.
struct Fixture {
    installation: TempDir,
    releases: TempDir,
}

impl Fixture {
    /// Install the old `keepster` and `keepster-tray` in a temporary directory, beside an empty one
    /// for the releases.
    fn new() -> Self {
        let installation = tempfile::tempdir().expect("a directory");
        for name in ["keepster", "keepster-tray"] {
            let path = installation.path().join(format!("{name}{EXE_SUFFIX}"));
            std::fs::write(path, format!("the old {name}")).expect("a binary");
        }

        Self {
            installation,
            releases: tempfile::tempdir().expect("a directory"),
        }
    }

    /// Publish the release `version`, holding the new binaries, as the latest.
    fn publish(&self, version: &str) {
        let target = target::release_target(OS, ARCH).expect("a platform with releases");
        let binaries =
            ["keepster", "keepster-tray"].map(|binary| (format!("{binary}{EXE_SUFFIX}"), "new"));
        publish(
            self.releases.path(),
            version,
            target,
            Format::NATIVE,
            &binaries,
        );
    }

    /// Update the installation from the releases folder.
    fn update(&self) -> Result<String, Failed> {
        self.update_as(&Attempt::default())
    }

    /// Update the installation from the releases folder, as the Update `attempt` is.
    fn update_as(&self, attempt: &Attempt) -> Result<String, Failed> {
        self.update_of(attempt, &UpdateArgs::default())
    }

    /// Update the installation from the releases folder, as the Update `attempt` is, `asked` being
    /// what was typed, and return what is said of the binaries. Nothing is restarted.
    fn update_of(&self, attempt: &Attempt, asked: &UpdateArgs) -> Result<String, Failed> {
        run(
            attempt,
            &self
                .installation
                .path()
                .join(format!("keepster{EXE_SUFFIX}")),
            Some(file_url(self.releases.path()).into()),
            OS,
            ARCH,
            asked,
            Ok(unsupervised()),
        )
        .map(|outcome| match outcome {
            Outcome::Nothing(said) => said,
            Outcome::Swapped(swapped) | Outcome::BrokenOff(swapped, _) => swapped.said(),
        })
    }

    /// Every file of the installation directory, and what it holds.
    fn contents(&self) -> BTreeMap<String, String> {
        std::fs::read_dir(self.installation.path())
            .expect("the installation")
            .map(|entry| {
                let entry = entry.expect("an entry");
                let content = std::fs::read_to_string(entry.path()).expect("a file");
                (entry.file_name().into_string().expect("UTF-8"), content)
            })
            .collect()
    }

    /// What binary `name` of the installation holds.
    fn binary(&self, name: &str) -> String {
        self.contents()[&format!("{name}{EXE_SUFFIX}")].clone()
    }
}

#[test]
fn a_newer_release_replaces_both_binaries_and_says_from_which_to_which() {
    let fixture = Fixture::new();
    fixture.publish("99.0.0");

    let said = fixture.update().expect("updated");

    for name in ["keepster", "keepster-tray"] {
        assert_eq!(fixture.binary(name), "new", "{name}");
    }
    assert!(
        said.contains(&format!("from {INSTALLED} to 99.0.0")),
        "{said}"
    );
}

#[test]
fn with_the_latest_release_installed_nothing_changes() {
    let fixture = Fixture::new();
    fixture.publish(INSTALLED);
    let before = fixture.contents();

    let said = fixture.update().expect("nothing to do");

    assert_eq!(
        said,
        format!("Keepster is already up to date ({INSTALLED})")
    );
    assert_eq!(fixture.contents(), before);
}

#[test]
fn a_latest_release_older_than_the_installed_one_changes_nothing() {
    let fixture = Fixture::new();
    fixture.publish("0.0.1");
    let before = fixture.contents();

    let said = fixture.update().expect("nothing to do");

    assert!(
        said.contains(&format!(
            "{INSTALLED}, is newer than the latest release, 0.0.1"
        )) && said.contains("nothing was changed"),
        "{said}"
    );
    assert_eq!(fixture.contents(), before);
}

/// Expect `fixture`'s Update to be refused saying each of `words`, with its installation as it was.
fn expect_refused(fixture: &Fixture, words: &[&str]) {
    let before = fixture.contents();

    let refused = fixture.update().expect_err("refused");

    assert!(refused.say_unchanged, "{}", refused.why);
    for word in words {
        assert!(refused.why.contains(word), "{word}: {}", refused.why);
    }
    assert_eq!(fixture.contents(), before);
}

#[test]
fn an_archive_that_does_not_match_its_checksum_is_refused() {
    let fixture = Fixture::new();
    fixture.publish("99.0.0");
    let latest = fixture.releases.path().join("latest/download/SHA256SUMS");
    let sums = std::fs::read_to_string(&latest).expect("the checksums");
    let (_, file) = sums.split_once(' ').expect("a line");
    std::fs::write(latest, format!("{} {file}", "0".repeat(64))).expect("another checksum");

    expect_refused(&fixture, &["does not match its checksum"]);
}

#[test]
fn an_unreachable_releases_root_is_named_with_the_reason() {
    // Nothing was published, so there is nothing at the URL to read.
    let fixture = Fixture::new();
    let url = file_url(fixture.releases.path());

    expect_refused(
        &fixture,
        &[&format!(
            "could not fetch {url}/latest/download/SHA256SUMS: "
        )],
    );
}

#[test]
fn a_platform_with_no_release_is_refused_before_anything_is_fetched() {
    let fixture = Fixture::new();

    // With nothing published, anything fetched first would be what is complained about.
    let refused = run(
        &Attempt::default(),
        &fixture
            .installation
            .path()
            .join(format!("keepster{EXE_SUFFIX}")),
        Some(file_url(fixture.releases.path()).into()),
        "freebsd",
        ARCH,
        &UpdateArgs::default(),
        Ok(unsupervised()),
    )
    .expect_err("no release");

    assert!(
        refused.why.contains("no release build for freebsd"),
        "{}",
        refused.why
    );
}

#[test]
fn a_tray_that_was_never_installed_is_not_added() {
    let fixture = Fixture::new();
    let tray = format!("keepster-tray{EXE_SUFFIX}");
    std::fs::remove_file(fixture.installation.path().join(&tray)).expect("no tray");
    fixture.publish("99.0.0");

    fixture.update().expect("updated");

    assert_eq!(fixture.binary("keepster"), "new");
    assert!(!fixture.contents().contains_key(&tray));
}

#[test]
fn an_interrupt_is_not_acted_on_once_the_replacing_has_begun() {
    let fixture = Fixture::new();
    fixture.publish("99.0.0");
    let attempt = Attempt::default();
    fixture.update_as(&attempt).expect("updated");

    assert!(!attempt.interrupt());
}

#[test]
fn an_update_already_interrupted_writes_nothing_into_the_installation_directory() {
    // With nothing published, anything fetched first would be what is complained about.
    let fixture = Fixture::new();
    let attempt = Attempt::default();
    assert!(attempt.interrupt());

    let refused = fixture.update_as(&attempt).expect_err("interrupted");

    assert_eq!(refused.why, INTERRUPTED);
}

#[test]
fn a_failure_ends_by_saying_nothing_was_changed_only_when_that_is_true() {
    let refused = Failed::from("no release build".to_owned());
    let halfway = Failed {
        why: "the previous keepster is at a".to_owned(),
        say_unchanged: false,
        code: exit::OTHER,
    };

    assert_eq!(
        complaint(&refused),
        "keepster: no release build; nothing was changed"
    );
    assert_eq!(
        complaint(&halfway),
        "keepster: the previous keepster is at a"
    );
}

#[cfg(unix)]
#[test]
fn a_directory_that_cannot_be_written_is_refused_before_anything_is_fetched() {
    use std::os::unix::fs::PermissionsExt;

    // With nothing published, anything fetched first would be what is complained about.
    let fixture = Fixture::new();
    let directory = fixture.installation.path();
    let mode = |mode| std::fs::set_permissions(directory, std::fs::Permissions::from_mode(mode));
    mode(0o555).expect("its mode");

    let refused = fixture.update();
    mode(0o755).expect("restored, so the directory can be cleaned up");

    let refused = refused.expect_err("not writable");
    assert!(refused.why.contains("is not writable"), "{}", refused.why);
}
