//! `keepster install` over an installation an Update left copies in (ADR 0015), with the installation and
//! the stand-in service manager of [`tray_replacement`](super::tray_replacement).

use super::text;
use super::tray_replacement::{Installation, new_tray, tray_lock};
use crate::cli_lifecycle::Sandbox;

#[tokio::test]
async fn install_removes_the_copies_updates_kept_aside_and_nothing_else() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let bin = installation.keepster.parent().expect("its directory");
    for name in [
        "keepster.old-0123456789abcdef",
        "keepster-tray.old-0123456789abcdef",
        "keepster.old",
        "another.old-0123456789abcdef",
    ] {
        std::fs::write(bin.join(name), "left").expect("a file");
    }

    let run = installation
        .command(&sandbox, &["install"])
        .output()
        .await
        .expect("keepster install runs");

    let _tray = new_tray(&tray_lock(&sandbox), None).await;
    let mut names: Vec<String> = std::fs::read_dir(bin)
        .expect("the installation directory")
        .map(|entry| entry.expect("an entry").file_name())
        .map(|name| name.into_string().expect("UTF-8"))
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "another.old-0123456789abcdef",
            "keepster",
            "keepster-tray",
            "keepster.old"
        ],
        "{}",
        text(&run.stderr)
    );
}
