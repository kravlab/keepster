//! An Update to a release the person named. As the scenarios of the parent module, these repeat the
//! Sandbox's (`tests/daemon/cli_update/named.rs`) on purpose: they are the only run on Windows.

use super::*;

/// What `keepster update --version <typed>` asks for.
fn asking(typed: &str) -> UpdateArgs {
    UpdateArgs {
        version: Some(typed.to_owned()),
        yes: false,
    }
}

#[test]
fn a_named_newer_release_is_installed_while_another_is_the_latest() {
    let fixture = Fixture::new();
    fixture.publish("98.0.0");
    fixture.publish("99.0.0");

    let said = fixture
        .update_of(&Attempt::default(), &asking("98.0.0"))
        .expect("updated");

    assert!(said.contains("to 98.0.0"), "{said}");
    for name in ["keepster", "keepster-tray"] {
        assert_eq!(fixture.binary(name), "new", "{name}");
    }
}

#[test]
fn naming_the_installed_version_changes_nothing_and_fetches_nothing() {
    // With nothing published, anything fetched would be what is complained about.
    let fixture = Fixture::new();
    let before = fixture.contents();

    let said = fixture
        .update_of(&Attempt::default(), &asking(INSTALLED))
        .expect("nothing to do");

    assert_eq!(
        said,
        format!("Keepster {INSTALLED} is already installed; nothing was changed")
    );
    assert_eq!(fixture.contents(), before);
}

#[test]
fn a_named_release_that_does_not_exist_is_refused_as_not_found() {
    let fixture = Fixture::new();
    fixture.publish("99.0.0");
    let before = fixture.contents();

    let refused = fixture
        .update_of(&Attempt::default(), &asking("98.0.0"))
        .expect_err("no such release");

    assert_eq!(refused.code, exit::NOT_FOUND, "{}", refused.why);
    assert!(refused.say_unchanged, "{}", refused.why);
    assert!(
        refused.why.starts_with("there is no release 98.0.0: "),
        "{}",
        refused.why
    );
    assert_eq!(fixture.contents(), before);
}

#[test]
fn the_installed_version_with_other_build_metadata_is_looked_up() {
    let fixture = Fixture::new();
    fixture.publish(INSTALLED);
    let typed = format!("{INSTALLED}+typo");

    let refused = fixture
        .update_of(&Attempt::default(), &asking(&typed))
        .expect_err("no such release");

    assert_eq!(refused.code, exit::NOT_FOUND, "{}", refused.why);
}

#[test]
fn a_release_of_the_installed_precedence_is_installed_without_consent() {
    let fixture = Fixture::new();
    let other = format!("{INSTALLED}+other");
    fixture.publish(&other);

    let said = fixture
        .update_of(&Attempt::default(), &asking(&other))
        .expect("updated");

    let updated = format!("from {INSTALLED} to {other}");
    assert!(said.contains(&updated), "{said}");
    assert_eq!(fixture.binary("keepster"), "new");
}

#[test]
fn a_named_older_release_without_consent_is_refused() {
    let fixture = Fixture::new();
    fixture.publish("0.0.1");
    let before = fixture.contents();

    let refused = fixture
        .update_of(&Attempt::default(), &asking("0.0.1"))
        .expect_err("no consent");

    assert_eq!(refused.code, exit::USAGE, "{}", refused.why);
    // What it says says so itself.
    assert!(!refused.say_unchanged, "{}", refused.why);
    assert!(
        refused.why.contains("0.0.1 is older than the installed")
            && refused.why.contains("nothing was changed")
            && refused.why.contains("--yes"),
        "{}",
        refused.why
    );
    assert_eq!(fixture.contents(), before);
}

#[test]
fn a_named_older_release_with_consent_is_installed() {
    let fixture = Fixture::new();
    fixture.publish("0.0.1");
    let consented = UpdateArgs {
        yes: true,
        ..asking("0.0.1")
    };

    let said = fixture
        .update_of(&Attempt::default(), &consented)
        .expect("updated");

    assert!(
        said.contains(&format!("from {INSTALLED} to 0.0.1")),
        "{said}"
    );
    for name in ["keepster", "keepster-tray"] {
        assert_eq!(fixture.binary(name), "new", "{name}");
    }
}

#[test]
fn a_leading_v_is_not_part_of_the_version() {
    let fixture = Fixture::new();
    fixture.publish("98.0.0");

    let said = fixture
        .update_of(&Attempt::default(), &asking("v98.0.0"))
        .expect("updated");

    assert!(said.contains("to 98.0.0"), "{said}");
}

#[test]
fn a_named_release_that_lists_another_versions_archive_is_refused() {
    // The second has the named version's precedence, and is another release all the same.
    for other in ["97.0.0", "98.0.0+b1"] {
        let fixture = Fixture::new();
        fixture.publish(other);
        let download = fixture.releases.path().join("download");
        std::fs::create_dir(download.join("v98.0.0")).expect("the release's folder");
        std::fs::copy(
            download.join(format!("v{other}/SHA256SUMS")),
            download.join("v98.0.0/SHA256SUMS"),
        )
        .expect("another release's checksums");
        let before = fixture.contents();

        let refused = fixture
            .update_of(&Attempt::default(), &asking("98.0.0"))
            .expect_err("another version");

        assert_eq!(refused.code, exit::OTHER, "{}", refused.why);
        assert!(refused.say_unchanged, "{}", refused.why);
        let said = format!("release 98.0.0 lists an archive of version {other}: ");
        assert!(refused.why.starts_with(&said), "{}", refused.why);
        assert_eq!(fixture.contents(), before);
    }
}

#[test]
fn a_named_release_with_no_build_for_the_platform_is_named_by_its_version() {
    let fixture = Fixture::new();
    fixture.publish("98.0.0");
    let sums = fixture.releases.path().join("download/v98.0.0/SHA256SUMS");
    std::fs::write(sums, "aaaa  keepster-98.0.0-some-other-target.tar.xz\n").expect("checksums");

    let refused = fixture
        .update_of(&Attempt::default(), &asking("98.0.0"))
        .expect_err("no build");

    let target = target::release_target(OS, ARCH).expect("a platform with releases");
    assert_eq!(
        refused.why,
        format!("release 98.0.0 has no build for {target}")
    );
}

#[test]
fn a_named_release_that_cannot_be_reached_is_not_said_to_be_missing() {
    let fixture = Fixture::new();
    // Nothing listens on the discard port, and there is no such folder.
    let absent = file_url(&fixture.releases.path().join("no-such-folder"));
    for root in ["https://127.0.0.1:9/r".to_owned(), absent] {
        let refused = run(
            &Attempt::default(),
            &fixture
                .installation
                .path()
                .join(format!("keepster{EXE_SUFFIX}")),
            Some(root.clone().into()),
            OS,
            ARCH,
            &asking("98.0.0"),
            Ok(unsupervised()),
        )
        .expect_err("unreachable");

        assert_eq!(refused.code, exit::OTHER, "{}", refused.why);
        assert!(refused.say_unchanged, "{}", refused.why);
        let fetched = format!("could not fetch {root}/download/v98.0.0/SHA256SUMS: ");
        assert!(refused.why.starts_with(&fetched), "{}", refused.why);
    }
}

#[test]
fn what_is_not_a_version_is_a_usage_error_before_anything_is_looked_at() {
    let fixture = Fixture::new();

    for typed in ["latest", "1.2", "vv98.0.0"] {
        // Neither the platform, the program's path nor the daemon would pass, had they been looked at
        // first.
        let refused = run(
            &Attempt::default(),
            Path::new("no-installation"),
            Some(file_url(fixture.releases.path()).into()),
            "freebsd",
            ARCH,
            &asking(typed),
            Err("no daemon to hear from".to_owned()),
        )
        .expect_err("not a version");

        assert_eq!(refused.code, exit::USAGE, "{}", refused.why);
        assert!(refused.say_unchanged, "{}", refused.why);
        assert!(
            refused
                .why
                .starts_with(&format!("{typed} is not a version: ")),
            "{}",
            refused.why
        );
    }
}
