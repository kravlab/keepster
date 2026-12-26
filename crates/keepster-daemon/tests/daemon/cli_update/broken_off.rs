//! What an Update that was killed leaves in the installation directory (ADR 0015), written by hand: the
//! binary under test has one version only, so no real run of it can have been the one an Update came from
//! or went to.

use std::path::Path;

use super::INSTALLED;

/// The marker's name in the installation directory.
pub(crate) const MARKER: &str = ".keepster-update.json";

/// What the names of the files kept aside end with.
const SUFFIX: &str = "0123456789abcdef";

/// The version on the other side of an Update from or to [`INSTALLED`].
pub(crate) const OTHER: &str = "0.0.9";

/// Leave in `directory` the marker of an Update `from` a version `to` another that was broken off at
/// `phase`.
pub(crate) fn leave_marker(directory: &Path, from: &str, to: &str, phase: &str) {
    let marker = serde_json::json!({
        "from": from,
        "to": to,
        "newer": to == INSTALLED,
        "suffix": SUFFIX,
        "phase": phase,
    });
    std::fs::write(directory.join(MARKER), format!("\n{marker}\n")).expect("the marker");
}

/// Leave beside the installed `name` of `directory` the previous one, which holds `content`.
pub(crate) fn leave_aside(directory: &Path, name: &str, content: &str) {
    crate::jobs::install_script(&directory.join(format!("{name}.old-{SUFFIX}")), content);
}
