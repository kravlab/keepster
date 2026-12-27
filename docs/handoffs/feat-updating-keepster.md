# Handoff: `keepster update` installs the latest release (issue #50)

- **Branch**: `feat/updating-keepster`
- **Fixed point**: `a7f30996a049ee58dac1062792f5272bcee290ca`
- **Spec**: issue #48; decision: ADR 0015
- **Ticket**: issue #50. Not part of it: #51 (`--version`, going back with consent), #52 (restart,
  confirmation, rollback, clearing the copies moved aside), #53 (README and fuller help)

## Where things are

- `crates/keepster-daemon/src/update.rs` and `src/update/`: the whole command. `releases` opens files of
  the releases root, `sums` reads `SHA256SUMS`, `target` names this platform's archive, `download` fetches
  and checks it, `archive` unpacks it, `installation` finds what is beside the running program, `replace`
  swaps the binaries.
- `crates/keepster-cli/src/command.rs`: the `Update` subcommand. Its option types moved to
  `command/history.rs`, `command/supervised.rs` and `command/diagnose.rs`.
- `crates/keepster-daemon/tests/daemon/cli_update.rs` and `cli_update/fixture.rs`: the Sandbox tests.

## Problems found, and what was decided

- **`command.rs` was 834 lines, over the 750 no file may pass.** Adding a subcommand needed a split. The
  user approved each move. All are verbatim, and the public names are the same. The file is 483 lines now.
- **`rustls::crypto::ring::default_provider` is deprecated since rustls 0.23.48**, for lacking post-quantum
  key exchange, and `ureq` 3.6 needs at least that version. The user chose to keep ring, which keeps
  aws-lc's C library out of the static builds, and to mark the one call `#[expect(deprecated)]`.
- **`keepster update` fails where the user has no runtime directory** (on Linux, no `XDG_RUNTIME_DIR`):
  `main.rs` resolves the control path before it looks at the subcommand, though #50 does not use it.
  `--control-path` gets past it. The user left this for #52, which needs the control path to restart the
  daemon and changes this place anyway.

## Decisions beyond the ticket

Approved with the plan:

- A latest release older than the installed one changes nothing, says so, and exits 0.
- Replaced files stay beside the new ones as `<name>.old-<suffix>` until #52 clears them.
- A failure half-way puts back what was already replaced.
- A `keepster-tray` that is not there is not added.
- `http://` is refused; an empty `KEEPSTER_RELEASES_URL` means the default.
- 30 s to connect and to answer, 10 min for the archive. Every refusal exits 1.
- Dependencies: `ureq`, `rustls` with ring, `rustls-native-certs`, `semver`, `sha2`, `tempfile`, `tar`,
  `lzma-rust2`, and `zip` (on Windows, and in tests everywhere). `deny.toml` is unchanged.

Made on the way:

- Versions are compared by precedence, so build metadata makes no release newer.
- The running program is replaced under its own file name; on Unix its path is resolved through links first.
- `file://host/…` is a Windows share, and is refused elsewhere.
- `SHA256SUMS` is read up to 1 MiB; the archive has no size limit.
- `replace()` takes the rename function as a parameter, so that a test can fail it half-way.
- `lzma-rust2` has its `encoder` feature in tests only, to build the fake releases.

## Risks, and what to check

- A power loss or an interrupt between the renames can leave a binary moved aside and not replaced.
- Windows, macOS and musl builds were not built here. `ring` needs a C compiler: check the release workflow
  for every target.
- Some unit tests of the HTTPS client need the machine to have root certificates.
- The tests of an unwritable directory fail when run as root, which ignores permissions. They have no
  guard, because printed skips are not allowed (`printed_skips` in `keepster-testkit`).
- These tests passed at once, with no failing run of their own: checksum mismatch, unreachable root,
  unsupported platform, tray not added. Check that each would catch its defect.

## Checks

| Check | Changed input | Result |
|---|---|---|
| `cargo fmt --all -- --check` | Rust sources | clean |
| both `cargo clippy … -D warnings` of the merge gate | Rust sources, manifests | clean |
| tests of `keepster-cli` and `keepster-daemon`, all features | Rust sources, manifests | 550 passed, 4 failed as root |
| the `keepster` unit tests, and `cli_update` with the failing `snapshots` test, unprivileged | the same | 57 passed, 0 failed |
| `printed_skips` of `keepster-testkit` | test sources | 7 passed, before the command was wired |
| `cargo +1.87 check --workspace --all-features --locked` | Rust sources, manifests | passed |
| `cargo deny check licenses bans` | `Cargo.lock` | ok, with warnings of duplicate versions |
| the merge gate's `cargo tree` check of `keepster-cli` | manifests | passed |
| `keepster update` once, from a copy, against the real releases | the command | "already up to date (0.1.0)", exit 0 |

The four failures as root are the three tests of an unwritable directory and
`snapshots::a_snapshot_that_could_not_read_a_file_says_so`, which this work did not change.

The live run downloaded `SHA256SUMS` only: no release is newer than this build, so no archive was fetched
over HTTPS.

Left out: the tests of the other crates and the web UI's checks, whose sources did not change; the
Markdown has no check that reads it.

Known warning, older than this work: Cargo reports the workspace dependency `keepster-tray` in the root
`Cargo.toml` as unused (issue #54).

## Suggested skills

`code-review`, `rust-expert`, `code-quality`, `review-feedback`, `investigation`; before any fix also
`dev-workflow`, `git-workflow`, `tdd` and `debugging`.

## Review
- Branch: `feat/updating-keepster`
- Fixed point: `a7f30996a049ee58dac1062792f5272bcee290ca`
- Reviewed commit: `c362437e3d02c759cd554b29f60f76f1781745b9`
- Fix decision: all 13 confirmed findings fixed, none rejected
- Fix commits: `38be0fbcec725d8fbd91536841991913ff941784`

# Handoff: `keepster update --version` and going back (issue #51)

- **Branch**: `feat/updating-keepster`
- **Fixed point**: `037a1de22923c83ed4c05c5c2ffb11e99f55b56b`
- **Spec**: issue #48; decisions: ADR 0015 and ADR 0010
- **Ticket**: issue #51. Not part of it: #52 (restart, confirmation, rollback, clearing the copies moved
  aside), #53 (README and fuller help)

## Where things are

- `crates/keepster-daemon/src/update/named.rs`: what is particular to a named release: reading the version
  typed, the warning and the consent, the release's own `SHA256SUMS`.
- `crates/keepster-daemon/src/update/releases/find.rs`: opening a releases' file, telling one that is missing
  from one that could not be reached.
- `crates/keepster-daemon/src/update.rs`: `run` chooses the named release or the latest; the rest of the path
  is shared. `Failed` now carries the exit code.
- `crates/keepster-cli/src/command/supervised.rs`: `UpdateArgs`.
- Tests: `tests/daemon/cli_update/named.rs` with the real binary, `src/update/tests/named.rs` for every
  platform.

## Behaviour

| `--version` names | Result | Exit |
|---|---|---|
| a newer release | installed from `download/v<version>/` | 0 |
| a release that does not exist | "there is no release …", with the URL and the reason | 4 |
| any release, with the releases out of reach | "could not fetch …", not said to be missing | 1 |
| the installed version | "already installed", nothing fetched | 0 |
| an older release, no `--yes` | format warning and refusal | 2 |
| an older release, with `--yes` | format warning on standard error, then installed | 0 |
| something that is not a version | refused before anything is looked at | 2 |

## Decisions beyond the ticket

Approved with the plan:

- Exit 4 and 2 instead of the 1 every refusal of #50 has: they are the CLI's codes for "does not exist" and,
  as `keepster uninstall` has it, for a missing consent.
- Whether an older release exists is found out before consent is asked for.
- One leading `v` is accepted.
- A release whose `SHA256SUMS` lists another version's archive is refused.
- `--yes` where none is needed does nothing, and there is no interactive question. A plain
  `keepster update` never goes back, with or without `--yes`.

Made on the way:

- `keepster-cli` has no `semver`, so `--version` is a string there and is parsed in `keepster-daemon`.
- `Failed::unchanged` now means "end by saying that nothing was changed". It is false for a missing consent,
  whose shared text (`consent::refusal`) says so itself.
- The `cli_update` tests no longer compare files with `assert_eq!`: a failure printed every byte of two debug
  binaries and stalled the run. `assert_same_files` and `assert_holds` name the files that differ instead.

## Risks, and what to check

- The versions are compared by precedence, so a release `1.2.3` listing `keepster-1.2.3+build-…` is not
  refused as another version, and its archive is then looked for under `download/v1.2.3+build/`.
- The answer 404 over HTTPS has no automated test. It was seen once against the real releases (below).
- The warning is printed inside `named::wanted`, so the unit tests do not see it; the Sandbox tests do.
- A named release's archive was not fetched over HTTPS.

## Checks

| Check | Changed input | Result |
|---|---|---|
| `cargo fmt --all -- --check` | Rust sources | clean |
| both `cargo clippy … -D warnings` of the merge gate | Rust sources | clean |
| tests of `keepster-cli` and `keepster-daemon`, all features | Rust sources | 580 passed, 4 failed as root |
| the same 4 and all of `cli_update`, unprivileged | the same | passed |
| `printed_skips` of `keepster-testkit` | test sources | 7 passed |
| `cargo +1.87 check --workspace --all-features --locked` | Rust sources | passed |
| `keepster update --version 98.0.0` once, from a copy, against the real releases | the command | "there is no release 98.0.0 … http status: 404", exit 4, nothing changed |

The four failures as root are the ones named for #50 above. Each new test was seen failing first, or under a
temporary mutation where the behaviour was already there; no mutation is left.

Left out: `cargo deny` and the `cargo tree` check, as no manifest and no lock file changed; the other tests of
the other crates and the web UI's checks, whose sources did not change. Windows and macOS were not built here.

Known warning, older than this work: the unused workspace dependency `keepster-tray` (issue #54).

## Suggested skills

The same as for #50 above.

## Review
- Branch: `feat/updating-keepster`
- Fixed point: `037a1de22923c83ed4c05c5c2ffb11e99f55b56b`
- Reviewed commit: `c5f358d122bf67f61f6eca93f4be6dca6dfebe01`
- Fix decision: all 10 confirmed findings fixed, none rejected
- Fix commits: `b9d92a94cce728e16c5db9f1eaf8e4cf747405a2`

# Handoff: `keepster update` restarts, confirms and rolls back (issue #52)

- **Branch**: `feat/updating-keepster`
- **Fixed point**: `68572f481eb69e0964e873a71d0e6c86b92e113c`
- **Spec**: issue #48; decisions: ADR 0015 and ADR 0010
- **Ticket**: issue #52. Not part of it: #53 (README and fuller help)

## Where things are

- `crates/keepster-daemon/src/update/restart.rs`: what follows the replacing: restart, confirmation, rollback,
  then the tray, and what is said of each. `update.rs` hands it what was replaced.
- `src/update/undo.rs`: the rollback; `src/update/replace.rs`: putting files back. Since the review,
  `src/update/marker.rs` and `recovery.rs`: the marker of an Update, what the next run does about one that was
  broken off, and clearing the copies, which `keepster install` does too (`src/supervised.rs`).
- `crates/keepster-service/src/autostart/program.rs`, since the review: which program the autostart runs.
- `src/supervised/tray.rs`: what a person is told of the tray.
- `crates/keepster-service/src/autostart/tray/restart.rs`: which installation has a tray, and replacing it.
  `autostart/linux.rs`: `reset-failed` before `restart`.
- Tests: `tests/daemon/cli_update/restarting.rs` and `restarting/`, `tests/daemon/cli_service/moved_aside.rs`,
  `src/update/restart/tests.rs`, `src/update/replace/tests/put_back.rs`, and in the changed modules.
- Verbatim moves, as files over 500 lines may not grow (compare them as moves): Linux autostart to
  `autostart/linux.rs`, the `Run` key functions of `windows.rs` to `windows/run_key.rs` (`has_run_value` is
  new), and the tray messages of `supervised.rs` to `supervised/tray.rs` (`tray_updated` is new).

## Problems found, and what was decided

Decided by the user:

- The tray is replaced only after the daemon is confirmed, so an Update that is undone leaves it alone. The
  ticket's wording had daemon and tray both restarted. ADR 0015 is corrected to match.
- A tray that is not replaced leaves the Update standing, with exit 1.
- The help text of `Update` in `keepster-cli` was corrected, although that was outside the plan.
- The test `it_starts_neither_a_daemon_nor_a_tray_even_with_autostart_installed` contradicted this ticket. The
  new tests replace it.

Found on the way:

- The missing runtime directory left by #50: `update` now works without one where no daemon is to be
  restarted, and otherwise refuses before anything is fetched, naming `--control-path`.
- A new daemon that keeps failing can use up systemd's start limit, and the previous one would then be
  refused: `reset-failed` comes before `restart`.

## Decisions beyond the ticket

Approved with the plan:

- Without a graphical session a running tray is left alone, and that is said.
- With the daemon's autostart disabled, not installed or unknown, no daemon is started or restarted; one that
  answers is said to go on as the previous release. Exit 0.
- Once replacing has begun, an interrupt waits for the confirmation or the rollback.
- The copies are also cleared when Keepster is already up to date and by `keepster install`, once its daemon
  answers, but only beside a binary that is itself there and never while an Update runs or is unfinished.
- `store_too_new` is said only if the service manager accepted the start of the new daemon and the release is
  newer than the one it replaced.

## Risks, and what to check

Brought up to date by the fixes of the review:

- Where the program an autostart runs cannot be told for sure, the daemon is taken for this installation's.
- A file that can never be put back stops every `keepster update` with exit 1 until that is mended, or another
  version is installed by hand.
- On Windows, a run killed between its last two renames leaves no `keepster.exe` at its path: the copy kept
  aside has to be renamed back by hand.
- `keepster-service` was type-checked for macOS and linted for Windows; `keepster-daemon` was compiled for
  neither. Nothing was run on either.
- The order of `reset-failed` before `restart` is asserted, but was not shown failing by a mutation.
- The tests of an unwritable directory still fail as root, as named for #50.

## Checks

"Earlier" marks a result from earlier in the implementation, on the same code; the others were run on the
final code.

| Check | Changed input | Result |
|---|---|---|
| `cargo fmt --all -- --check` | Rust sources | clean |
| clippy, workspace, all targets and features, `-D warnings` (earlier) | Rust sources | clean |
| clippy, `keepster-daemon` without default features (earlier) | its sources | clean |
| clippy, `keepster-service` for `x86_64-pc-windows-gnu` (earlier) | its sources | clean |
| `cargo +1.87 check --workspace --all-features --locked` (earlier) | Rust sources | passed |
| `daemon` tests matching `restarting`, `moved_aside`, `tray_replacement`, 3 times | those tests | 18 of 18 each |
| `printed_skips` of `keepster-testkit` | test sources | 7 passed |
| tests of `keepster-cli` and `keepster-service`, all features | Rust sources | 113 passed |
| tests of `keepster-daemon`, all features, `--no-fail-fast` | Rust sources | 568 passed, 4 failed as root |

The four failures as root are the ones named for #50; they were not rerun unprivileged here. The filter
`restarting` also matches one test of `reading`. Each new test was seen failing first, or under a temporary
mutation.

Left out: `cargo deny` and the `cargo tree` check, as no manifest and no lock file changed; the tests of the
other crates and the web UI's checks, whose sources did not change; a run of `keepster update` against the real
releases or a real service manager. Nothing was built for macOS or run on Windows.

Known warning, older than this work: the unused workspace dependency `keepster-tray` (issue #54).

## Suggested skills

The same as for #50 above.

## Review
- Branch: `feat/updating-keepster`
- Fixed point: `68572f481eb69e0964e873a71d0e6c86b92e113c`
- Reviewed commit: `cd22126d775fe14456a19bf2708ac6400d7c547b`
- Fix decision: all 13 confirmed findings fixed, none rejected
- Fix commits: `6a06b913671d14f56deea950030f12319e46d3d6`

# Handoff: documenting how to update Keepster (issue #53)

- **Branch**: `feat/updating-keepster`
- **Fixed point**: `c90355e1c1b460c55de3a8fbcb286245df49c3f5`
- **Spec**: issue #48; decisions: ADR 0015 and ADR 0010
- **Ticket**: issue #53, the last of the spec. Not covered: package managers (#22), checking for updates (#38)

## Where things are

- `README.md`: the section "Updating", between "Install" and "Quick start", and a link to it from "Install".
- `crates/keepster-cli/src/command.rs`: the doc comment of `Update` is the text of `keepster update --help`.
  Its first paragraph alone is what `-h` and `keepster help` show.
- `crates/keepster-daemon/tests/daemon/cli_update.rs`:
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

The four failures as root are the ones named for #50; they were not rerun unprivileged. The new test was seen
failing on the old help, and under a temporary mutation of the consent, of `KEEPSTER_RELEASES_URL` and of
`--version <VERSION>`; no mutation is left. Its phrase on `https://` and `file://` had no failing run of its own.

Left out: `cargo deny` and the `cargo tree` check, as no manifest and no lock file changed; the other tests of
the other crates, the tests of the install scripts and the web UI's checks, whose sources did not change. No
check reads the Markdown.

Known warning, older than this work: the unused workspace dependency `keepster-tray` (issue #54).

## Suggested skills

The same as for #50 above.
