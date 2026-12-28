//! Consent to an operation that needs `--yes`, because it erases history or leaves it unreadable,
//! given apart from selecting it: one mistyped flag must not cost history (ticket 27).

/// The refusal such an operation meets without `--yes`. `what` says what it would have done to the
/// history; the rest reads the same for every command that needs consent (ticket 68), so a person meets
/// one way to give it.
pub fn refusal(what: &str) -> String {
    format!("{what}; nothing was changed. Pass --yes as well to confirm")
}

#[cfg(test)]
mod tests {
    use super::refusal;

    #[test]
    fn a_refusal_says_what_was_spared_and_how_to_consent() {
        assert_eq!(
            refusal("purge erases every captured version of every Root"),
            "purge erases every captured version of every Root; nothing was changed. Pass --yes \
             as well to confirm"
        );
    }
}
