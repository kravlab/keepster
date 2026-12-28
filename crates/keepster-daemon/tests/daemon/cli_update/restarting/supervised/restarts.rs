//! What a test has the stand-in `systemctl` do with its `restart`s, by files the script looks for.

use super::*;

impl Systemctl {
    /// Have every `restart` from now on say that it has begun and then wait to be released.
    pub(super) fn hold_restarts(&self) {
        std::fs::write(self.records.join("hold"), "").expect("to hold restarts");
    }

    /// Wait until a held `restart` has begun.
    pub(super) async fn restart_begun(&self) {
        let begun = self.records.join("begun");
        eventually("the restart to begin", || async {
            begun.exists().then_some(())
        })
        .await;
    }

    /// Let held restarts go on.
    pub(super) fn release_restarts(&self) {
        std::fs::write(self.records.join("released"), "").expect("to release restarts");
    }

    /// Have the next `restart` be refused, and leave the daemon that is running alone.
    pub(super) fn refuse_next_restart(&self) {
        std::fs::write(self.records.join("refuse"), "").expect("to refuse a restart");
    }
}
