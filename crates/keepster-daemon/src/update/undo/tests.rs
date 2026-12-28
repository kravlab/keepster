//! What a person is told of an Update that was undone, or could not be.

use super::*;

const TO: &str = "99.0.0";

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
