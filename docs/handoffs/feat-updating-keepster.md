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
