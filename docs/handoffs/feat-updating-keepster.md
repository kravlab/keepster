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
