//! Autostart on Linux: a systemd user unit, driven through `systemctl --user`.

use super::command::run_in_own_group;
use super::*;

/// The user's configuration directory, where systemd's user units and the XDG autostart entries
/// are both read from.
pub(crate) fn config_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
}

/// The directory systemd reads a user's own units from.
fn unit_dir() -> Option<PathBuf> {
    config_dir().map(|config| config.join("systemd/user"))
}

/// Where the unit is, or would be.
pub fn unit_location() -> Option<PathBuf> {
    unit_dir().map(|directory| directory.join(SYSTEMD_UNIT))
}

/// The program the installed unit runs as the daemon, or `None` when there is no unit to read or
/// [`systemd_unit_program`] cannot tell. Drop-ins of the unit are not read.
pub fn installed_program() -> Option<PathBuf> {
    systemd_unit_program(&std::fs::read(unit_location()?).ok()?)
}

/// Read from the files systemd itself reads, so that `status` asks no process anything: the unit,
/// and the link enabling it under `default.target`.
pub fn autostart() -> Autostart {
    let Some(directory) = unit_dir() else {
        return Autostart::Unknown("no home directory to look for the unit in".to_owned());
    };
    if !directory.join(SYSTEMD_UNIT).exists() {
        return Autostart::NotInstalled;
    }
    let enabled = directory
        .join("default.target.wants")
        .join(SYSTEMD_UNIT)
        .symlink_metadata()
        .is_ok();

    if enabled {
        Autostart::Installed
    } else {
        Autostart::Disabled
    }
}

/// Whether linger is on for the invoking user, read from the file `logind` keeps for it.
pub(crate) fn linger_state() -> Linger {
    match std::env::var_os("USER") {
        Some(user) if Path::new("/var/lib/systemd/linger").join(&user).exists() => Linger::On,
        Some(_) => Linger::Off,
        None => Linger::Unknown,
    }
}

/// Switch linger on for the invoking user. polkit lets a user do this for themselves without a
/// prompt (`set-self-linger`); where a site's policy refuses, an administrator's command is the
/// way, and it is printed rather than run.
pub fn enable_linger() -> Result<(), LingerRefused> {
    run("enable linger", "loginctl", &["enable-linger"]).map_err(|error| {
        let user = std::env::var("USER").unwrap_or_else(|_| "$USER".to_owned());
        LingerRefused {
            command: format!("sudo loginctl enable-linger {user}"),
            detail: error.detail,
        }
    })
}

pub fn install(exe: &Path) -> Result<Installed, ServiceError> {
    let unit = unit_location()
        .ok_or_else(|| ServiceError::new("write the unit", "no home directory to write it in"))?;
    write_file("write the unit", &unit, systemd_unit(exe).as_bytes())?;

    // `restart` rather than `start`, so a reinstall after an upgrade runs the binary just written.
    let registered = run("reload systemd", "systemctl", &["--user", "daemon-reload"])
        .and_then(|()| {
            run(
                "enable the unit",
                "systemctl",
                &["--user", "enable", SYSTEMD_UNIT],
            )
        })
        .and_then(|()| {
            run(
                "start the unit",
                "systemctl",
                &["--user", "restart", SYSTEMD_UNIT],
            )
        });
    if let Err(error) = registered {
        // Never left half-installed: a unit on disk that systemd does not run would read as
        // installed.
        let _ = run(
            "disable the unit",
            "systemctl",
            &["--user", "disable", SYSTEMD_UNIT],
        );
        let _ = remove_file(&unit);
        let _ = run("reload systemd", "systemctl", &["--user", "daemon-reload"]);
        return Err(error);
    }

    Ok(Installed {
        unit: unit.display().to_string(),
    })
}

pub fn start() -> Result<(), ServiceError> {
    run(
        "start the unit",
        "systemctl",
        &["--user", "start", SYSTEMD_UNIT],
    )
}

/// Stop the daemon. systemd does not start a unit stopped this way again until asked.
pub fn stop() -> Result<(), ServiceError> {
    run(
        "stop the unit",
        "systemctl",
        &["--user", "stop", SYSTEMD_UNIT],
    )
}

/// Stop the daemon and start it again, or start it when it was not running.
///
/// A unit that kept failing may have used up systemd's start limit, and `restart` would then be
/// refused: `reset-failed` sets that counter back to zero first (systemctl(1)). It fails for a unit
/// that is not loaded, which is no reason not to restart.
///
/// Both run in a process group of their own, so that a Ctrl-C does not break off a restart under way.
pub fn restart() -> Result<(), ServiceError> {
    let _ = run_in_own_group(
        "clear the unit's failures",
        "systemctl",
        &["--user", "reset-failed", SYSTEMD_UNIT],
    );
    run_in_own_group(
        "restart the unit",
        "systemctl",
        &["--user", "restart", SYSTEMD_UNIT],
    )
}

/// Stop and disable the unit, then remove it. Linger is left as it is: other services of the user's
/// may rely on it.
pub fn uninstall() -> Result<Option<String>, ServiceError> {
    let Some(unit) = unit_location() else {
        return Err(ServiceError::new(
            "find the unit",
            "no home directory to look in",
        ));
    };
    if !unit.exists() {
        return Ok(None);
    }
    run(
        "stop the unit",
        "systemctl",
        &["--user", "disable", "--now", SYSTEMD_UNIT],
    )?;
    remove_file(&unit).map_err(|error| {
        ServiceError::new("remove the unit", format!("{}: {error}", unit.display()))
    })?;
    let _ = run("reload systemd", "systemctl", &["--user", "daemon-reload"]);

    Ok(Some(unit.display().to_string()))
}
