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

/// What is said where there is no graphical session to start a tray in, `running` saying whether one is
/// running now: that one was left alone, and otherwise the tray starts at the next login.
fn without_session(running: bool) -> &'static str {
    if running {
        "there is no graphical session now, so no tray was started; one already running was left alone, \
         and goes on as the previous release until it is quit"
    } else {
        "there is no graphical session now, so the tray starts at the next graphical login"
    }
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
        tray::TrayStart::NextLogin { running } => Said::Done(format!(
            "installed {}; {}",
            installed.entry,
            without_session(running)
        )),
        tray::TrayStart::RunningUnknown => Said::Done(format!(
            "installed {}; whether a tray is running could not be told, for lack of a per-user \
             runtime directory, so none was ended or started, and the tray starts at the next \
             graphical login",
            installed.entry
        )),
        tray::TrayStart::NotReplaced(not_ended) => {
            let (which, left) = match not_ended.pid {
                Some(_) => ("the tray already running", "not replaced"),
                None => ("a tray already running", "not ended or replaced"),
            };
            Said::NotDone(format!(
                "installed {}, but {}, so it was {left}; quit it, then run `keepster install` again",
                installed.entry,
                why_not_ended(which, not_ended)
            ))
        }
    }
}

/// Why the tray holding its lock, named `which`, was not ended: the part `keepster install` and
/// `keepster update` say alike.
fn why_not_ended(which: &str, not_ended: tray::TrayNotEnded) -> String {
    let patience = tray::END_PATIENCE.as_secs();
    match not_ended.pid {
        Some(pid) => format!("{which} (pid {pid}) could not be ended within {patience}s"),
        // Nothing was asked to end: no pid was there to ask by.
        None => format!("{which} holds its lock but named no pid within {patience}s"),
    }
}

/// What an Update did with the tray, from what [`tray::restart`] returned: said so that it holds for a
/// tray started by hand as for one with an autostart entry, since an Update never writes one.
pub(crate) fn tray_updated(restarted: &Result<tray::TrayRestart, ServiceError>) -> Said {
    let not_ended = match restarted {
        Ok(tray::TrayRestart::NoTray) => {
            return Said::Done(
                "no tray is running or starts at login, so none was started".to_owned(),
            );
        }
        Ok(tray::TrayRestart::Start(tray::TrayStart::RunningUnknown)) => {
            return Said::Done(
                "whether a tray is running could not be told, for lack of a per-user runtime \
                 directory, so none was ended or started; one that is running goes on as the previous \
                 release until it is quit"
                    .to_owned(),
            );
        }
        Ok(tray::TrayRestart::Start(tray::TrayStart::Started)) => {
            return Said::Done("the new tray was started".to_owned());
        }
        Ok(tray::TrayRestart::Start(tray::TrayStart::NextLogin { running })) => {
            return Said::Done(without_session(*running).to_owned());
        }
        Ok(tray::TrayRestart::Start(tray::TrayStart::NotReplaced(not_ended))) => not_ended,
        Err(error) => return Said::NotDone(format!("the tray was not restarted: {error}")),
    };
    let unasked = match not_ended.pid {
        Some(_) => "",
        None => ", so it was not ended",
    };

    Said::NotDone(format!(
        "{}{unasked}, and goes on as the previous release; quit it, then start `{}` again",
        why_not_ended("the tray running now", *not_ended),
        tray::BINARY
    ))
}

#[cfg(test)]
mod tests {
    use keepster_service::Pid;
    use keepster_service::autostart::tray::{TrayInstalled, TrayNotEnded, TrayRestart, TrayStart};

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
            start: TrayStart::NextLogin { running: false },
        }) else {
            panic!("nothing was left undone");
        };

        assert!(said.contains("no graphical session now"), "{said}");
        assert!(said.contains("next graphical login"), "{said}");
    }

    #[test]
    fn without_a_graphical_session_the_install_says_a_running_tray_goes_on_until_it_is_quit() {
        let said = tray_installed(&TrayInstalled {
            entry: "/home/u/.config/autostart/keepster-tray.desktop".to_owned(),
            start: TrayStart::NextLogin { running: true },
        });

        assert_eq!(
            said,
            Said::Done(
                "installed /home/u/.config/autostart/keepster-tray.desktop; there is no graphical \
                 session now, so no tray was started; one already running was left alone, and goes on \
                 as the previous release until it is quit"
                    .to_owned()
            )
        );
    }

    #[test]
    fn an_install_that_cannot_tell_whether_a_tray_runs_says_so_and_counts_as_done() {
        let said = tray_installed(&TrayInstalled {
            entry: "/home/u/.config/autostart/keepster-tray.desktop".to_owned(),
            start: TrayStart::RunningUnknown,
        });

        assert_eq!(
            said,
            Said::Done(
                "installed /home/u/.config/autostart/keepster-tray.desktop; whether a tray is \
                 running could not be told, for lack of a per-user runtime directory, so none was \
                 ended or started, and the tray starts at the next graphical login"
                    .to_owned()
            )
        );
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
            (TrayRestart::NoTray, "none was started"),
            (
                TrayRestart::Start(TrayStart::RunningUnknown),
                "could not be told",
            ),
            (
                TrayRestart::Start(TrayStart::Started),
                "the new tray was started",
            ),
            (
                TrayRestart::Start(TrayStart::NextLogin { running: true }),
                "one already running was left alone",
            ),
            (
                TrayRestart::Start(TrayStart::NextLogin { running: false }),
                "so the tray starts at the next graphical login",
            ),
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
            let not_replaced = TrayStart::NotReplaced(TrayNotEnded { pid });
            let restarted = Ok(TrayRestart::Start(not_replaced));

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
