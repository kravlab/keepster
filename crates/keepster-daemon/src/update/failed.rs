//! Why an Update stopped, and what a person is told of it.

use keepster_cli::exit;

use super::releases::Unfetched;

/// Why an Update stopped.
#[derive(Debug)]
pub(super) struct Failed {
    /// What went wrong.
    pub(super) why: String,
    /// Whether what a person is told is to end by saying that nothing was changed: not when the
    /// installation directory is no longer as it was, nor when `why` says so itself.
    pub(super) say_unchanged: bool,
    /// The exit code the command ends with.
    pub(super) code: u8,
}

impl Failed {
    /// A failure for the reason `why` that left the installation as it was, ending the command with
    /// `code`.
    pub(super) fn with_code(why: String, code: u8) -> Self {
        Self {
            why,
            say_unchanged: true,
            code,
        }
    }

    /// A failure of which a person is told `why` and no more, ending the command with `code`: the
    /// installation is not, or may not be, as it was, or `why` says itself that nothing was changed.
    pub(super) fn told_as_is(why: String, code: u8) -> Self {
        Self {
            why,
            say_unchanged: false,
            code,
        }
    }
}

/// What fails before the installation is touched leaves it as it was.
impl From<String> for Failed {
    fn from(why: String) -> Self {
        Self::with_code(why, exit::OTHER)
    }
}

/// A file that could not be fetched leaves the installation as it was, whether it is missing or not.
impl From<Unfetched> for Failed {
    fn from(unfetched: Unfetched) -> Self {
        Self::from(unfetched.why)
    }
}

/// What a person is told of an Update that stopped.
pub(super) fn complaint(failed: &Failed) -> String {
    let kept = if failed.say_unchanged {
        "; nothing was changed"
    } else {
        ""
    };

    format!("keepster: {}{kept}", failed.why)
}
