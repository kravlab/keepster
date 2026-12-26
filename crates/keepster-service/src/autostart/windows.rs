//! Autostart on Windows: a Scheduled Task registered at the user's logon.

use super::command::run_in_own_group;
use super::*;

/// How a command of Task Scheduler is run: [`run`] or [`run_in_own_group`].
type Runner = fn(&str, &str, &[&str]) -> Result<(), ServiceError>;

/// The Scheduled Task has no file of the user's: it is named, not located.
pub fn unit_location() -> Option<PathBuf> {
    Some(PathBuf::from(format!(r"Task Scheduler\{SCHEDULED_TASK}")))
}

/// `DOMAIN\name` of the invoking user, which the task runs as and starts at the logon of.
fn user() -> Option<String> {
    let name = std::env::var("USERNAME").ok()?;
    Some(match std::env::var("USERDOMAIN") {
        Ok(domain) => format!(r"{domain}\{name}"),
        Err(_) => name,
    })
}

/// The program the registered task runs as the daemon, or `None` when there is no task to query or
/// [`scheduled_task_program`] cannot tell.
pub fn installed_program() -> Option<PathBuf> {
    let query = std::process::Command::new("schtasks")
        .args(["/Query", "/TN", SCHEDULED_TASK, "/XML"])
        .stdin(std::process::Stdio::null())
        .output()
        .ok()?;

    query
        .status
        .success()
        .then(|| scheduled_task_program(&query.stdout))
        .flatten()
}

pub fn autostart() -> Autostart {
    match std::process::Command::new("schtasks")
        .args(["/Query", "/TN", SCHEDULED_TASK])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
    {
        Ok(status) if status.success() => Autostart::Installed,
        Ok(_) => Autostart::NotInstalled,
        Err(error) => Autostart::Unknown(format!("`schtasks` could not run: {error}")),
    }
}

pub fn enable_linger() -> Result<(), LingerRefused> {
    Ok(())
}

pub fn install(exe: &Path) -> Result<Installed, ServiceError> {
    let user = user().ok_or_else(|| {
        ServiceError::new(
            "name the user",
            "USERNAME is not set, so the logon to start at is unknown",
        )
    })?;
    // Task Scheduler reads its XML as UTF-16 with a byte order mark.
    let mut encoded = vec![0xFF, 0xFE];
    for unit in scheduled_task(exe, &user).encode_utf16() {
        encoded.extend_from_slice(&unit.to_le_bytes());
    }
    let definition = std::env::temp_dir().join(format!("keepster-task-{}.xml", std::process::id()));
    write_file("write the task", &definition, &encoded)?;
    let definition_text = definition.to_string_lossy().into_owned();

    let created = run(
        "register the task",
        "schtasks",
        &[
            "/Create",
            "/TN",
            SCHEDULED_TASK,
            "/XML",
            &definition_text,
            "/F",
        ],
    );
    let _ = remove_file(&definition);
    created?;
    if let Err(error) = run(
        "start the task",
        "schtasks",
        &["/Run", "/TN", SCHEDULED_TASK],
    ) {
        let _ = run(
            "remove the task",
            "schtasks",
            &["/Delete", "/TN", SCHEDULED_TASK, "/F"],
        );
        return Err(error);
    }

    Ok(Installed {
        unit: format!(r"Task Scheduler\{SCHEDULED_TASK}"),
    })
}

pub fn start() -> Result<(), ServiceError> {
    start_with(run)
}

/// Run the task, through `run`.
fn start_with(run: Runner) -> Result<(), ServiceError> {
    run(
        "start the task",
        "schtasks",
        &["/Run", "/TN", SCHEDULED_TASK],
    )
}

/// Stop the daemon. Ending a task ends its process outright, which the store survives as it
/// survives any kill.
pub fn stop() -> Result<(), ServiceError> {
    stop_with(run)
}

/// End the task, through `run`.
fn stop_with(run: Runner) -> Result<(), ServiceError> {
    run("end the task", "schtasks", &["/End", "/TN", SCHEDULED_TASK])
}

/// Stop the daemon and start it again. Ending a task that is not running fails, and is not a
/// reason to leave it stopped.
///
/// Both run in a process group of their own, so that a Ctrl-C does not break off a restart under way.
pub fn restart() -> Result<(), ServiceError> {
    let _ = stop_with(run_in_own_group);
    start_with(run_in_own_group)
}

pub fn uninstall() -> Result<Option<String>, ServiceError> {
    if autostart() == Autostart::NotInstalled {
        return Ok(None);
    }
    // Ending a task ends its process outright, which the store survives as it survives any kill.
    let _ = run("end the task", "schtasks", &["/End", "/TN", SCHEDULED_TASK]);
    run(
        "remove the task",
        "schtasks",
        &["/Delete", "/TN", SCHEDULED_TASK, "/F"],
    )?;

    Ok(Some(format!(r"Task Scheduler\{SCHEDULED_TASK}")))
}

pub(crate) fn linger_state() -> Linger {
    Linger::LogoutGap
}
