//! Undoing an Update whose daemon was not confirmed: the previous binaries put back, and the previous
//! daemon restarted from them.

use std::path::Path;
use std::time::Duration;

use keepster_cli::exit;

use super::replace::rename_file;
use super::restart::{Daemon, Silent, another_installations, answering, restarted};
use super::{Failed, Record, Swapped};

#[cfg(test)]
mod tests;

/// How long a daemon that nothing was able to restart has to say that it is still there.
const GLANCE: Duration = Duration::from_secs(1);

/// Put back what `swapped` replaced and restart the previous daemon, the new one not having been
/// confirmed on `control_path` because of `silent`.
pub(super) async fn undo(mut swapped: Swapped, control_path: &Path, silent: &Silent) -> Failed {
    let put_back = put_back(&mut swapped);
    let whole = put_back.is_ok();
    let Record {
        from, to, newer, ..
    } = &swapped.record;
    // As text, which is how a daemon names its version.
    let (from, to) = (from.to_string(), to.to_string());
    // With a file not put back, which release comes up is not known, and any is better than none.
    let daemon = match restarted(control_path, |version| !whole || version == from).await {
        // The one running before may never have been stopped.
        Err(silent) if !silent.started => {
            answering(control_path, |version| !whole || version != to, GLANCE)
                .await
                .map_err(|_| silent.why)
        }
        restarted => restarted.map_err(|silent| silent.why),
    };
    let why = undone(
        &to,
        &silent.why,
        &put_back,
        &daemon,
        silent.started && *newer,
    );

    ended(swapped, whole, why)
}

/// Finish undoing the Update `swapped`, which had been broken off half way: put back what is still kept
/// aside, and restart the daemon as [`undo`] does, unless it is one to leave alone by now.
pub(super) async fn resume(mut swapped: Swapped) -> Failed {
    let broken_off = "undoing it had been broken off";
    let left_alone = match &swapped.daemon {
        Daemon::Supervised(control_path) => {
            let control_path = control_path.clone();
            // Whether the new daemon had come up is not known any more, so it may have.
            let silent = Silent {
                why: broken_off.to_owned(),
                started: true,
            };
            return undo(swapped, &control_path, &silent).await;
        }
        Daemon::Another(program) => another_installations(program),
        Daemon::Unsupervised { why, .. } => why.clone(),
    };
    let put_back = put_back(&mut swapped);
    let to = &swapped.record.to;
    let files = match &put_back {
        Ok(()) => format!(
            "the update to {to} was undone: {broken_off}; the previous binaries are back in place"
        ),
        Err(kept) => {
            format!("the update to {to} failed and could not be undone: {broken_off}; {kept}")
        }
    };

    ended(
        swapped,
        put_back.is_ok(),
        format!("{files}; {left_alone}, so the daemon was left alone"),
    )
}

/// Say in the marker of `swapped` that it is being undone, and put its files back.
fn put_back(swapped: &mut Swapped) -> Result<(), String> {
    swapped.marker.undoing(&swapped.record);

    swapped.files.put_back(&mut rename_file)
}

/// End the undoing of `swapped`, with `why` for the person. The marker and the copies go only when every
/// file is back, `whole`: otherwise the next run needs them to put back the rest.
fn ended(swapped: Swapped, whole: bool, why: String) -> Failed {
    if whole {
        swapped.marker.end(&swapped.installation);
    }

    Failed::told_as_is(why, exit::OTHER)
}

/// What a person is told of the Update to `to` that was not confirmed because of `why`: whether the
/// previous binaries were `put_back`, and which release's `daemon` answers after that or why none does.
/// `rewritten` says that a newer daemon may have come up far enough to rewrite Registry records (ADR 0010).
fn undone(
    to: &str,
    why: &str,
    put_back: &Result<(), String>,
    daemon: &Result<String, String>,
    rewritten: bool,
) -> String {
    // Why no daemon answers, told once when it is what kept the new one from being confirmed too.
    let because = |silent: &str| {
        if silent == why {
            ", for the same reason".to_owned()
        } else {
            format!(": {silent}")
        }
    };
    let mut told = match (put_back, daemon) {
        (Ok(()), Ok(_)) => format!(
            "the update to {to} was undone: {why}; the previous binaries are back in place, and the \
             previous daemon is running"
        ),
        (Ok(()), Err(silent)) => format!(
            "the update to {to} was undone: {why}; the previous binaries are back in place, but the \
             previous daemon is not running{}",
            because(silent)
        ),
        (Err(kept), Ok(version)) => format!(
            "the update to {to} failed and could not be undone: {why}; {kept}; the daemon running now \
             is {version}"
        ),
        (Err(kept), Err(silent)) => format!(
            "the update to {to} failed and could not be undone: {why}; {kept}; no daemon is running{}",
            because(silent)
        ),
    };
    if rewritten {
        told.push_str(
            "; the new daemon may have started far enough that some Roots read as Unavailable \
             (`store_too_new`) until a later update succeeds",
        );
    }

    told
}
