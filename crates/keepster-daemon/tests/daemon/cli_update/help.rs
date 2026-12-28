//! `keepster update --help`.

use crate::cli_lifecycle::Sandbox;
use crate::cli_service::text;

/// Without the README, the help is where a person learns what the command does by default and what
/// going back costs.
#[tokio::test]
async fn the_help_explains_the_default_a_named_release_going_back_and_the_releases_url() {
    let sandbox = Sandbox::new();

    let run = sandbox.run(&["update", "--help"]).await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    let help = text(&run.stdout);
    for phrase in [
        "latest release",
        "--version <VERSION>",
        "older release",
        "--yes",
        "unreadable",
        "KEEPSTER_RELEASES_URL",
        "https://",
        "file://",
    ] {
        assert!(help.contains(phrase), "{phrase}: {help}");
    }
}
