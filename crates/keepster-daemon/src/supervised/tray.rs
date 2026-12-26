//! What a person is told of the tray: by `keepster install`, and by `keepster update`.

use keepster_service::autostart::{ServiceError, tray};

/// What a step of `keepster install`, or of `keepster update`, tells a person, and whether it did what
/// was asked: what was not done goes to standard error, and makes the command's exit code say so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Said {
    /// Done as asked, or as far as the machine allows now — the rest at the next login.
    Done(String),
    /// Not done as asked.
    NotDone(String),
}

/// What installing the tray's autostart did, said honestly of a machine with no graphical session now,
/// and of a tray running from before that could not be ended: then the tray asked for is not the one
/// running, which the install reports as not done.
pub(super) fn tray_installed(installed: &tray::TrayInstalled) -> Said {
    match installed.start {
        tray::TrayStart::Started => Said::Done(format!(
            "installed {}; the tray is running, and starts again at every graphical login",
            installed.entry
        )),
        tray::TrayStart::NextLogin => Said::Done(format!(
            "installed {}; there is no graphical session now, so the tray starts at the next \
             graphical login",
            installed.entry
        )),
        tray::TrayStart::NotReplaced(tray::TrayNotEnded { pid: Some(pid) }) => {
            Said::NotDone(format!(
                "installed {}, but the tray already running (pid {pid}) could not be ended within \
                 {}s, so it was not replaced; quit it, then run `keepster install` again",
                installed.entry,
                tray::END_PATIENCE.as_secs()
            ))
        }
        // Nothing was asked to end: no pid was there to ask by.
        tray::TrayStart::NotReplaced(tray::TrayNotEnded { pid: None }) => Said::NotDone(format!(
            "installed {}, but a tray already running holds its lock but named no pid within {}s, \
             so it was not ended or replaced; quit it, then run `keepster install` again",
            installed.entry,
            tray::END_PATIENCE.as_secs()
        )),
    }
}

/// What an Update did with the tray, from what [`tray::restart`] returned: said so that it holds for a
/// tray started by hand as for one with an autostart entry, since an Update never writes one.
pub(crate) fn tray_updated(restarted: &Result<Option<tray::TrayStart>, ServiceError>) -> Said {
    let not_ended = match restarted {
        Ok(None) => {
            return Said::Done(
                "no tray is running or starts at login, so none was started".to_owned(),
            );
        }
        Ok(Some(tray::TrayStart::Started)) => {
            return Said::Done("the new tray was started".to_owned());
        }
        Ok(Some(tray::TrayStart::NextLogin)) => {
            return Said::Done(
                "there is no graphical session now, so no tray was started; one already running was \
                 left alone, and goes on as the previous release until it is quit"
                    .to_owned(),
            );
        }
        Ok(Some(tray::TrayStart::NotReplaced(not_ended))) => not_ended,
        Err(error) => return Said::NotDone(format!("the tray was not restarted: {error}")),
    };
    let patience = tray::END_PATIENCE.as_secs();
    let why = match not_ended.pid {
        Some(pid) => {
            format!("the tray running now (pid {pid}) could not be ended within {patience}s")
        }
        // Nothing was asked to end: no pid was there to ask by.
        None => format!(
            "the tray running now holds its lock but named no pid within {patience}s, so it was not \
             ended"
        ),
    };

    Said::NotDone(format!(
        "{why}, and goes on as the previous release; quit it, then start `{}` again",
        tray::BINARY
    ))
}

#[cfg(test)]
mod tests {
    use keepster_service::Pid;
    use keepster_service::autostart::tray::{TrayInstalled, TrayNotEnded, TrayStart};

    use super::{Said, ServiceError, tray_installed, tray_updated};

    #[test]
    fn a_tray_started_now_is_said_to_be_running() {
        let said = tray_installed(&TrayInstalled {
            entry: "/home/u/.config/autostart/keepster-tray.desktop".to_owned(),
            start: TrayStart::Started,
        });

        assert_eq!(
            said,
            Said::Done(
                "installed /home/u/.config/autostart/keepster-tray.desktop; the tray is running, and \
                 starts again at every graphical login"
                    .to_owned()
            )
        );
    }

    #[test]
    fn without_a_graphical_session_the_install_says_when_the_tray_will_start() {
        let Said::Done(said) = tray_installed(&TrayInstalled {
            entry: "/home/u/.config/autostart/keepster-tray.desktop".to_owned(),
            start: TrayStart::NextLogin,
        }) else {
            panic!("nothing was left undone");
        };

        assert!(said.contains("no graphical session now"), "{said}");
        assert!(said.contains("next graphical login"), "{said}");
    }

    #[test]
    fn a_running_tray_that_was_not_ended_is_named_and_never_said_to_be_replaced() {
        let Said::NotDone(said) = tray_installed(&TrayInstalled {
            entry: "/home/u/.config/autostart/keepster-tray.desktop".to_owned(),
            start: TrayStart::NotReplaced(TrayNotEnded {
                pid: Pid::new(4242),
            }),
        }) else {
            panic!("the tray asked for is not the one running");
        };

        assert!(said.contains("(pid 4242)"), "{said}");
        assert!(said.contains("could not be ended within 5s"), "{said}");
        assert!(said.contains("`keepster install` again"), "{said}");
        assert!(!said.contains("the tray is running"), "{said}");
    }

    #[test]
    fn a_running_tray_that_named_no_pid_is_not_said_to_have_resisted_ending() {
        let Said::NotDone(said) = tray_installed(&TrayInstalled {
            entry: "/home/u/.config/autostart/keepster-tray.desktop".to_owned(),
            start: TrayStart::NotReplaced(TrayNotEnded { pid: None }),
        }) else {
            panic!("the tray asked for is not the one running");
        };

        assert!(
            said.contains("holds its lock but named no pid within 5s"),
            "{said}"
        );
        assert!(said.contains("was not ended or replaced"), "{said}");
        assert!(!said.contains("could not be ended"), "{said}");
        assert!(said.contains("`keepster install` again"), "{said}");
        assert!(!said.contains("the tray is running"), "{said}");
    }

    #[test]
    fn an_update_that_left_no_tray_undone_claims_no_autostart_entry() {
        for (restarted, words) in [
            (None, "none was started"),
            (Some(TrayStart::Started), "the new tray was started"),
            (Some(TrayStart::NextLogin), "no graphical session now"),
        ] {
            let Said::Done(said) = tray_updated(&Ok(restarted)) else {
                panic!("nothing was left undone: {restarted:?}");
            };

            assert!(said.contains(words), "{said}");
            assert!(!said.contains("installed"), "{said}");
        }
    }

    #[test]
    fn a_tray_an_update_could_not_replace_is_said_to_go_on_as_the_previous_release() {
        for (pid, words) in [
            (Pid::new(4242), "(pid 4242) could not be ended within 5s"),
            (None, "named no pid within 5s, so it was not ended"),
        ] {
            let restarted = Ok(Some(TrayStart::NotReplaced(TrayNotEnded { pid })));

            let Said::NotDone(said) = tray_updated(&restarted) else {
                panic!("the new tray is not the one running");
            };

            assert!(said.contains(words), "{said}");
            assert!(said.contains("goes on as the previous release"), "{said}");
        }
    }

    #[test]
    fn a_tray_an_update_could_not_start_is_said_not_to_be_restarted_with_the_reason() {
        let restarted = Err(ServiceError {
            step: "find the tray".to_owned(),
            detail: "it does not exist".to_owned(),
        });

        assert_eq!(
            tray_updated(&restarted),
            Said::NotDone(
                "the tray was not restarted: find the tray: it does not exist".to_owned()
            )
        );
    }
}
