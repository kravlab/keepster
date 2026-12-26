//! Who holds a pid file's lock (issue 49): what `keepster install` reads before it ends a running tray,
//! told from the lock itself rather than from what the file says.

use keepster_service::{
    Pid, PidLockError, PidLockHolder, lock_file, lock_pid_file, pid_lock_holder,
};

#[test]
fn a_pid_file_that_does_not_exist_is_free_and_is_not_created() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("tray.pid");

    assert_eq!(pid_lock_holder(&path), PidLockHolder::Free);
    assert!(!path.exists(), "looking must not leave a file behind");
}

#[test]
fn a_pid_file_nobody_locks_is_free_whatever_it_says() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("tray.pid");
    std::fs::write(&path, b"4242").expect("a leftover pid file");

    assert_eq!(pid_lock_holder(&path), PidLockHolder::Free);
}

#[test]
fn a_held_lock_names_the_pid_written_by_its_holder() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("tray.pid");
    let lock = lock_pid_file(&path).expect("the lock");

    assert_eq!(
        pid_lock_holder(&path),
        PidLockHolder::Held {
            pid: Pid::new(std::process::id())
        }
    );
    drop(lock);
    assert_eq!(
        pid_lock_holder(&path),
        PidLockHolder::Free,
        "released with its holder"
    );
}

#[test]
fn a_locked_file_is_refused_to_anyone_else_until_it_is_dropped() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("lock");
    let held = lock_file(&path).expect("the lock");

    assert!(matches!(
        lock_file(&path),
        Err(PidLockError::Held { pid: None })
    ));
    drop(held);
    assert!(lock_file(&path).is_ok(), "released with its holder");
}

/// Off Windows a file can be removed while it is locked, and whoever had opened it before would then
/// lock a file nobody else can find.
#[cfg(unix)]
#[test]
fn a_lock_whose_file_its_holders_remove_is_never_held_twice() {
    use std::sync::atomic::{AtomicBool, Ordering};

    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("lock");
    let held = AtomicBool::new(false);

    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                for _ in 0..5000 {
                    let Ok(file) = lock_file(&path) else {
                        continue;
                    };
                    assert!(!held.swap(true, Ordering::SeqCst), "held twice");
                    std::thread::yield_now();
                    held.store(false, Ordering::SeqCst);
                    std::fs::remove_file(&path).expect("the file locked");
                    drop(file);
                }
            });
        }
    });
}
