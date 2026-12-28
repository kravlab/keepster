//! What an installation's files are, which may be written, and what Updates left that is cleared.

use super::*;

/// A directory holding a stand-in for each of `names`, and its resolved path.
fn directory(names: &[&str]) -> (tempfile::TempDir, PathBuf) {
    let directory = tempfile::tempdir().expect("a directory");
    for name in names {
        std::fs::write(directory.path().join(name), name).expect("a binary");
    }
    // As the temporary directory itself may be reached through a link, as on macOS.
    let resolved = if cfg!(windows) {
        directory.path().to_path_buf()
    } else {
        directory.path().canonicalize().expect("it resolves")
    };

    (directory, resolved)
}

/// What `installation` would replace with the files of `from`, as installed paths.
fn replaced(installation: &Installation) -> Vec<PathBuf> {
    installation
        .replacements(Path::new("from"))
        .into_iter()
        .map(|replacement| replacement.installed)
        .collect()
}

/// Clear what Updates left in the installation of the program run as `exe`.
fn clear(exe: &Path) {
    Installation::of(exe).expect("an installation").clear();
}

/// The names of the files in `directory`, sorted.
fn names(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(directory)
        .expect("the directory")
        .map(|entry| entry.expect("an entry").file_name())
        .map(|name| name.into_string().expect("UTF-8"))
        .collect();
    names.sort();

    names
}

#[test]
fn what_updates_left_is_cleared_and_nothing_that_only_looks_like_it() {
    let tray = format!("keepster-tray{EXE_SUFFIX}");
    let mut kept = [
        "keepster",
        &tray,
        // No suffix of an Update's, and another binary's.
        "keepster.old-0123456789abcde",
        "keepster.old-0123456789abcdeg",
        "keepster.old",
        "another.old-0123456789abcdef",
    ];
    kept.sort_unstable();
    let (_directory, directory) = directory(&kept);
    for left in [
        "keepster.old-0123456789abcdef",
        "keepster.old-fedcba9876543210",
        ".keepster.new-0123456789abcdef",
        ".keepster.copy-0123456789abcdef",
        &format!("{tray}.old-0123456789abcdef"),
        &format!(".{tray}.new-0123456789abcdef"),
    ] {
        std::fs::write(directory.join(left), "left").expect("a file");
    }

    clear(&directory.join("keepster"));

    assert_eq!(names(&directory), kept);
}

#[test]
fn the_copy_of_a_binary_that_is_not_there_is_never_cleared() {
    let copy = format!("keepster-tray{EXE_SUFFIX}.old-0123456789abcdef");
    let (_directory, directory) = directory(&["keepster", &copy]);

    clear(&directory.join("keepster"));

    assert_eq!(names(&directory), ["keepster", &copy]);
}

#[cfg(unix)]
#[test]
fn what_was_kept_aside_is_cleared_where_the_link_to_keepster_leads() {
    let (_real, real) = directory(&["keepster", "keepster.old-0123456789abcdef"]);
    let (_links, links) = directory(&[]);
    let link = links.join("keepster");
    std::os::unix::fs::symlink(real.join("keepster"), &link).expect("a link");

    clear(&link);

    assert_eq!(names(&real), ["keepster"]);
}

#[test]
fn a_copy_that_will_not_go_is_left() {
    let (_directory, directory) = directory(&["keepster"]);
    // A folder, which removing a file never removes.
    let copy = directory.join("keepster.old-0123456789abcdef");
    std::fs::create_dir(&copy).expect("a folder");

    clear(&directory.join("keepster"));

    assert!(copy.is_dir());
}

#[cfg(unix)]
#[test]
fn the_installation_of_a_linked_keepster_is_where_the_link_leads() {
    let (_real, real) = directory(&["keepster", "keepster-tray"]);
    let (_links, links) = directory(&[]);
    let link = links.join("keepster");
    std::os::unix::fs::symlink(real.join("keepster"), &link).expect("a link");

    let installation = Installation::of(&link).expect("an installation");

    assert_eq!(installation.directory(), real);
    assert_eq!(
        replaced(&installation),
        [real.join("keepster-tray"), real.join("keepster")]
    );
}

#[test]
fn the_tray_is_replaced_before_keepster() {
    let tray = format!("keepster-tray{EXE_SUFFIX}");
    let (_directory, directory) = directory(&["keepster", &tray]);

    let installation = Installation::of(&directory.join("keepster")).expect("an installation");

    assert_eq!(
        replaced(&installation),
        [directory.join(tray), directory.join("keepster")]
    );
}

#[test]
fn each_binary_is_replaced_by_the_releases_one_whatever_name_keepster_has_here() {
    let tray = format!("keepster-tray{EXE_SUFFIX}");
    let (_directory, directory) = directory(&["renamed", &tray]);
    let installation = Installation::of(&directory.join("renamed")).expect("an installation");

    let pairs: Vec<(PathBuf, PathBuf)> = installation
        .replacements(Path::new("from"))
        .into_iter()
        .map(|replacement| (replacement.new, replacement.installed))
        .collect();

    let from = Path::new("from");
    assert_eq!(
        pairs,
        [
            (from.join(&tray), directory.join(&tray)),
            (
                from.join(format!("keepster{EXE_SUFFIX}")),
                directory.join("renamed")
            ),
        ]
    );
}

#[test]
fn a_tray_that_is_not_there_is_not_added() {
    let (_directory, directory) = directory(&["keepster"]);

    let installation = Installation::of(&directory.join("keepster")).expect("an installation");

    assert_eq!(replaced(&installation), [directory.join("keepster")]);
}

#[test]
fn a_writable_installation_directory_is_left_as_it_was() {
    let (_directory, directory) = directory(&["keepster"]);
    let installation = Installation::of(&directory.join("keepster")).expect("an installation");

    installation.check_writable().expect("writable");

    let left: Vec<_> = std::fs::read_dir(&directory)
        .expect("the directory")
        .map(|entry| entry.expect("an entry").file_name())
        .collect();
    assert_eq!(left, ["keepster"]);
}

#[cfg(unix)]
#[test]
fn an_installation_directory_that_is_not_writable_is_refused_saying_why() {
    use std::os::unix::fs::PermissionsExt;

    let (_directory, directory) = directory(&["keepster"]);
    let installation = Installation::of(&directory.join("keepster")).expect("an installation");
    std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o555)).expect("its mode");

    let refused = installation.check_writable();
    std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o755))
        .expect("restored, so the directory can be cleaned up");

    let refused = refused.expect_err("not writable");
    assert!(
        refused.contains(&directory.display().to_string()),
        "{refused}"
    );
    assert!(refused.contains("Permission denied"), "{refused}");
}
