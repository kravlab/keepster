# Handoff: documenting how to update Keepster (issue #53)

- **Branch**: `feat/updating-keepster`
- **Fixed point**: `c90355e1c1b460c55de3a8fbcb286245df49c3f5`
- **Spec**: issue #48; decisions: ADR 0015 and ADR 0010
- **Ticket**: issue #53, the last of the spec. Not covered: package managers (#22), checking for updates (#38)

## Where things are

- `README.md`: the section "Updating", between "Install" and "Quick start", and a link to it from "Install".
- `crates/keepster-cli/src/command.rs`: the doc comment of `Update` is the text of `keepster update --help`.
  Its first paragraph alone is what `-h` and `keepster help` show.
- `crates/keepster-daemon/tests/daemon/cli_update/help.rs`, since the review:
  `the_help_explains_the_default_a_named_release_going_back_and_the_releases_url`.

## Decisions beyond the ticket

Approved with the plan:

- The README says that release 0.1.0 has no `keepster update` and is left by the script or by hand.
- It says that re-running the script without `--no-tray` installs the tray, and that on Windows the daemon and
  the tray are stopped before the files are replaced by hand.
- Its example of a named release is 0.1.0, the only release there is.
- The README does not mention `KEEPSTER_RELEASES_URL`; the help does.

## Risks, and what to check

- `keepster install` and `keepster service stop` were run, but there was no service manager to reach: both
  ended with exit 1 saying so. That they work as the section says rests on the code and the Sandbox tests.
- The Windows steps by hand were read from the code and `scripts/install.ps1`, and run nowhere.
- `keepster update --version 0.1.0 --yes` was run on a build that is 0.1.0 itself, so it went back to nothing.
  Going back is covered by the Sandbox tests, against releases faked in a folder.
- The install script was not run again: it did not change.

## Checks

| Check | Changed input | Result |
|---|---|---|
| `cargo fmt --all -- --check` | Rust sources | clean |
| both `cargo clippy … -D warnings` of the merge gate | Rust sources | clean |
| `cargo +1.87 check --workspace --all-features --locked` | Rust sources | passed |
| tests of `keepster-cli`, all features | `command.rs` | 51 passed |
| tests of `keepster-daemon`, all features, `--no-fail-fast` | `command.rs`, `cli_update.rs` | 613 passed, 4 failed as root |
| `printed_skips` of `keepster-testkit` | `cli_update.rs` | 7 passed |
| `keepster update` once, from a copy, against the real releases | the README's command | "already up to date (0.1.0)", exit 0 |
| `keepster update --version 0.1.0 --yes`, the same way | the README's command | "already installed", exit 0 |

The four failures as root are the ones named for #50 in `feat-updating-keepster.md`; they were not rerun
unprivileged. The new test was seen failing on the old help, and under a temporary mutation of the consent, of
`KEEPSTER_RELEASES_URL` and of `--version <VERSION>`; no mutation is left. Its phrase on `https://` and
`file://` had no failing run of its own.

Left out: `cargo deny` and the `cargo tree` check, as no manifest and no lock file changed; the other tests of
the other crates, the tests of the install scripts and the web UI's checks, whose sources did not change. No
check reads the Markdown.

Known warning, older than this work: the unused workspace dependency `keepster-tray` (issue #54).

## Suggested skills

The same as for #50, in `feat-updating-keepster.md`.

## Review
- Branch: `feat/updating-keepster`
- Fixed point: `c90355e1c1b460c55de3a8fbcb286245df49c3f5`
- Reviewed commit: `b4469860fe8624a25cbae840e265509f4b501757`
- Fix decision: all 8 confirmed findings fixed, none rejected
- Fix commits: `59b95fc0f524e92c490e206446d2c3695f0b8ae1`
