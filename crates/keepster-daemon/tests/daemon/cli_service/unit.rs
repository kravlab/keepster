//! The daemon's unit as `keepster install` leaves it on Linux, put into a sandbox as files.

use std::path::Path;

use crate::cli_lifecycle::Sandbox;

/// [`installed_unit_running`] of `/usr/bin/keepster`, for a test that no program of the unit matters to.
pub(crate) fn installed_unit(sandbox: &Sandbox) {
    installed_unit_running(sandbox, Path::new("/usr/bin/keepster"));
}

/// What a person would have after `keepster install` on Linux, as files: the unit, which runs `program`,
/// and the link enabling it.
pub(crate) fn installed_unit_running(sandbox: &Sandbox, program: &Path) {
    let units = sandbox.unit_dir();
    std::fs::create_dir_all(units.join("default.target.wants")).expect("the unit directories");
    let unit = units.join("keepster.service");
    std::fs::write(&unit, keepster_service::autostart::systemd_unit(program)).expect("the unit");
    std::os::unix::fs::symlink(&unit, units.join("default.target.wants/keepster.service"))
        .expect("enabled");
}
