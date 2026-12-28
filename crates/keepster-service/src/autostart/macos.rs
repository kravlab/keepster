//! Autostart on macOS: a LaunchAgent in the user's GUI domain.

use super::command::run_in_own_group;
use super::*;

/// Where the LaunchAgent is, or would be.
pub fn unit_location() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| {
        PathBuf::from(home)
            .join("Library/LaunchAgents")
            .join(format!("{LAUNCH_AGENT}.plist"))
    })
}

/// The user's GUI domain, which a LaunchAgent belongs to.
pub(crate) fn domain() -> String {
    format!("gui/{}", rustix::process::getuid().as_raw())
}

/// The daemon's agent in that domain.
fn service() -> String {
    format!("{}/{LAUNCH_AGENT}", domain())
}

/// Unload the agent `label`, ending its process. An agent that is not loaded has nothing to unload,
/// so a failure is not one: what an uninstall needs is that the file goes, and a reload loads anew.
///
/// In a process group of its own, as [`load_agent`] is: a Ctrl-C between the two, or during either,
/// would otherwise leave the agent unloaded. `launchctl` needs no terminal for it.
pub(crate) fn unload_agent(label: &str) {
    let _ = run_in_own_group(
        "unload the agent",
        "launchctl",
        &["bootout", &format!("{}/{label}", domain())],
    );
}

/// Load the agent `label` from `plist`, replacing whatever an earlier install loaded, so the agent
/// just written is the one running.
pub(crate) fn reload_agent(label: &str, plist: &str) -> Result<(), ServiceError> {
    unload_agent(label);
    load_agent(plist)
}

/// Load the agent in `plist` into the user's GUI domain, which starts it. Apart from
/// [`reload_agent`] so that a tray started outside launchd can be ended between the unload and the load
/// (issue 49).
///
/// launchd tears an agent down after `bootout` returns, and a `bootstrap` arriving meanwhile fails
/// with an I/O error: it is asked again, a moment later, a few times.
///
/// In a process group of its own, so that a Ctrl-C does not break off a load under way.
pub(crate) fn load_agent(plist: &str) -> Result<(), ServiceError> {
    let load = || {
        run_in_own_group(
            "load the agent",
            "launchctl",
            &["bootstrap", &domain(), plist],
        )
    };
    let mut loaded = load();
    for _ in 0..4 {
        if loaded.is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
        loaded = load();
    }

    loaded
}

/// The program the installed agent runs as the daemon, or `None` when there is no agent to read or
/// [`launch_agent_program`] cannot tell.
pub fn installed_program() -> Option<PathBuf> {
    launch_agent_program(&std::fs::read(unit_location()?).ok()?)
}

/// launchd loads every agent in the user's `LaunchAgents` at login, so the file is the fact.
pub fn autostart() -> Autostart {
    match unit_location() {
        Some(plist) if plist.exists() => Autostart::Installed,
        Some(_) => Autostart::NotInstalled,
        None => Autostart::Unknown("no home directory to look for the agent in".to_owned()),
    }
}

pub fn enable_linger() -> Result<(), LingerRefused> {
    Ok(())
}

pub fn install(exe: &Path) -> Result<Installed, ServiceError> {
    let plist = unit_location()
        .ok_or_else(|| ServiceError::new("write the agent", "no home directory to write it in"))?;
    write_file("write the agent", &plist, launch_agent(exe).as_bytes())?;
    let plist_text = plist.to_string_lossy().into_owned();

    if let Err(error) = reload_agent(LAUNCH_AGENT, &plist_text) {
        let _ = remove_file(&plist);
        return Err(error);
    }

    Ok(Installed { unit: plist_text })
}

pub fn start() -> Result<(), ServiceError> {
    run("start the agent", "launchctl", &["kickstart", &service()])
}

/// Stop the daemon. It exits cleanly on `SIGTERM`, which the agent's `KeepAlive` does not restart.
pub fn stop() -> Result<(), ServiceError> {
    run(
        "stop the agent",
        "launchctl",
        &["kill", "SIGTERM", &service()],
    )
}

/// Stop the daemon and start it again, or start it when it was not running.
///
/// In a process group of its own, so that a Ctrl-C does not break off a restart under way.
pub fn restart() -> Result<(), ServiceError> {
    run_in_own_group(
        "restart the agent",
        "launchctl",
        &["kickstart", "-k", &service()],
    )
}

pub fn uninstall() -> Result<Option<String>, ServiceError> {
    let Some(plist) = unit_location() else {
        return Err(ServiceError::new(
            "find the agent",
            "no home directory to look in",
        ));
    };
    if !plist.exists() {
        return Ok(None);
    }
    unload_agent(LAUNCH_AGENT);
    remove_file(&plist).map_err(|error| {
        ServiceError::new("remove the agent", format!("{}: {error}", plist.display()))
    })?;

    Ok(Some(plist.display().to_string()))
}

pub(crate) fn linger_state() -> Linger {
    Linger::LogoutGap
}
