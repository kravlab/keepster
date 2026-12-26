use super::*;

const TO: &str = "99.0.0";

#[test]
fn a_supervised_daemon_that_could_not_be_heard_from_is_refused_naming_the_option() {
    let refused = Daemon::of(Autostart::Installed, None).expect_err("nowhere to ask");

    assert!(refused.contains("--control-path"), "{refused}");
}

#[test]
fn only_a_daemon_whose_autostart_is_installed_is_restarted() {
    let path = Some(PathBuf::from("daemon.sock"));

    assert_eq!(
        Daemon::of(Autostart::Installed, path.clone()),
        Ok(Daemon::Supervised(PathBuf::from("daemon.sock")))
    );
    for (autostart, said) in [
        (Autostart::NotInstalled, "is not installed"),
        (Autostart::Disabled, "is disabled"),
        (
            Autostart::Unknown("no home".to_owned()),
            "unknown (no home)",
        ),
    ] {
        // With no control path it is all the same, as nothing is waited for.
        for path in [path.clone(), None] {
            let daemon = Daemon::of(autostart.clone(), path.clone()).expect("nothing to refuse");
            let Daemon::Unsupervised { why, control_path } = daemon else {
                panic!("{autostart:?} was to be restarted");
            };
            assert!(why.contains(said), "{why}");
            assert_eq!(control_path, path);
        }
    }
}

#[test]
fn a_daemon_left_alone_is_said_to_go_on_as_the_previous_release_only_when_there_is_one() {
    let running = left_alone("its autostart is not installed", true);
    let none = left_alone("its autostart is not installed", false);

    assert!(
        running.contains("goes on as the previous release"),
        "{running}"
    );
    assert_eq!(
        none,
        "its autostart is not installed, so no daemon was started"
    );
}

#[test]
fn an_update_undone_says_why_and_that_the_previous_daemon_is_running() {
    let told = undone(TO, "it is so", &Ok(()), &Ok("0.1.0".to_owned()), false);

    assert_eq!(
        told,
        "the update to 99.0.0 was undone: it is so; the previous binaries are back in place, and the \
         previous daemon is running"
    );
}

#[test]
fn an_update_undone_without_its_previous_daemon_says_why_that_is_not_running() {
    let told = undone(
        TO,
        "it is so",
        &Ok(()),
        &Err("it is gone".to_owned()),
        false,
    );

    assert_eq!(
        told,
        "the update to 99.0.0 was undone: it is so; the previous binaries are back in place, but the \
         previous daemon is not running: it is gone"
    );
}

#[test]
fn a_reason_that_kept_both_daemons_from_running_is_told_once() {
    let why = "the service manager refused";
    let kept = Err("the previous a is at b".to_owned());
    for (put_back, said) in [
        (
            Ok(()),
            "the previous daemon is not running, for the same reason",
        ),
        (kept, "no daemon is running, for the same reason"),
    ] {
        let told = undone(TO, why, &put_back, &Err(why.to_owned()), false);

        assert_eq!(told.matches(why).count(), 1, "{told}");
        assert!(told.ends_with(said), "{told}");
    }
}

#[test]
fn an_update_whose_files_could_not_be_put_back_is_never_said_to_be_undone() {
    let kept = Err("the previous a is at b, and could not be put back: refused".to_owned());
    for (daemon, said) in [
        (Ok("0.1.0".to_owned()), "the daemon running now is 0.1.0"),
        (Err("gone".to_owned()), "no daemon is running: gone"),
    ] {
        let told = undone(TO, "it is so", &kept, &daemon, false);

        assert!(!told.contains("was undone"), "{told}");
        assert!(told.contains("the previous a is at b"), "{told}");
        assert!(told.contains(said), "{told}");
    }
}

#[test]
fn roots_are_said_to_be_at_risk_only_when_a_newer_daemon_may_have_rewritten_them() {
    for rewritten in [true, false] {
        let told = undone(TO, "why", &Ok(()), &Ok("0.1.0".to_owned()), rewritten);

        assert_eq!(told.contains("store_too_new"), rewritten, "{told}");
    }
}

/// Waiting for a version on a real control channel, a Unix socket.
#[cfg(unix)]
mod answering {
    use axum::Router;
    use axum::routing::get;
    use tokio::net::UnixListener;

    use super::*;

    /// Room for a loaded machine, in the tests that end as soon as the answer comes.
    const LONG: Duration = Duration::from_secs(30);

    /// Enough to ask several times, in the tests that wait it out.
    const SHORT: Duration = Duration::from_millis(600);

    /// A directory with a place for a control path in it.
    fn control_path() -> (tempfile::TempDir, PathBuf) {
        let directory = tempfile::tempdir().expect("a directory");
        let path = directory.path().join("daemon.sock");

        (directory, path)
    }

    /// Answer on `path` as a daemon of `version`, until the test's runtime ends.
    fn serve(path: &Path, version: &str) {
        let info = VersionInfo {
            build_version: version.to_owned(),
            build_hash: "unknown".to_owned(),
            api_version: "v1".to_owned(),
            store_format: None,
        };
        let router = Router::new().route(
            "/v1/version",
            get(move || std::future::ready(axum::Json(info.clone()))),
        );
        let listener = UnixListener::bind(path).expect("the control path");
        tokio::spawn(async move { axum::serve(listener, router).await });
    }

    #[tokio::test]
    async fn a_daemon_of_the_version_is_confirmed_at_once() {
        let (_directory, path) = control_path();
        serve(&path, TO);

        let answered = answering(&path, |version| version == TO, LONG).await;

        assert_eq!(answered, Ok(TO.to_owned()));
    }

    #[tokio::test]
    async fn a_daemon_that_comes_up_later_is_waited_for() {
        let (_directory, path) = control_path();
        let later = path.clone();
        tokio::spawn(async move {
            tokio::time::sleep(POLL * 3).await;
            serve(&later, TO);
        });

        let answered = answering(&path, |version| version == TO, LONG).await;

        assert_eq!(answered, Ok(TO.to_owned()));
    }

    #[tokio::test]
    async fn a_daemon_that_stays_another_version_is_named() {
        let (_directory, path) = control_path();
        serve(&path, "0.1.0");

        let answered = answering(&path, |version| version == TO, SHORT).await;

        assert_eq!(
            answered,
            Err("the daemon answering after 600ms was still 0.1.0".to_owned())
        );
    }

    #[tokio::test]
    async fn nobody_answering_is_said_with_how_long_it_was_waited_for() {
        let (_directory, path) = control_path();

        let answered = answering(&path, |version| version == TO, SHORT).await;

        assert_eq!(answered, Err("no daemon answered within 600ms".to_owned()));
    }

    #[tokio::test]
    async fn one_that_accepts_and_never_answers_does_not_outlast_the_patience() {
        let (_directory, path) = control_path();
        // Never accepted from, which is enough for a connection to be made.
        let _listener = UnixListener::bind(&path).expect("the control path");

        let answered = tokio::time::timeout(LONG, answering(&path, |_| true, SHORT)).await;

        assert_eq!(
            answered,
            Ok(Err("no daemon answered within 600ms".to_owned()))
        );
    }
}
