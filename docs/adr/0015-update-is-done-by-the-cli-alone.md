# An Update is done by the CLI alone

`keepster update` downloads a release, checks it, puts its binaries in place of the running `keepster` and
`keepster-tray`, and restarts the daemon and the tray, all in the CLI process and as the person who ran it. The
daemon never fetches a release and offers no endpoint that starts an Update, so neither the tray nor the web UI can
start one. A reader who finds no "Update" in the tray menu will reasonably ask why.

## Considered Options

- **The daemon runs the Update as a Job, on request from any client.** Rejected: the daemon would gain outbound
  network access it has never needed, and any client of the Loopback Listener would be able to make the daemon
  replace its own binaries. Both widen what a compromised browser session or local client can reach, against the
  Loopback Listener's role as the daemon's one, inbound, network surface. A daemon replacing the file it runs from
  is also the hardest variant to get right on Windows.
- **The tray offers an item that runs `keepster update`.** Rejected for now: the tray would have to survive being
  replaced by the process it started. Whether the tray advertises a newer release belongs to checking for updates
  (kravlab/keepster#38), which is separate from installing one.
- **`keepster update` downloads and runs the install script.** Rejected: the CLI would execute downloaded code, and
  the replacement logic would live in two shell dialects instead of one binary.

## Consequences

- **The download is checked against the release's `SHA256SUMS`, exactly as the install scripts do.** This guards
  against a damaged download, not against a substituted release; signing would have to come to both paths at once,
  so that an Update is never weaker or stronger than a first install.
- **The binaries replaced are those beside the running `keepster`**, whatever directory that is.
- **The set of running parts is kept.** The daemon is restarted if its autostart is installed; the tray only if its
  autostart entry exists or it is running now. Configuration is not touched.
- **Another installation's daemon and tray are left alone.** An autostart that can be seen to run another `keepster`
  than the one updated is neither started nor restarted, and the Update says so and stands. The program is read from
  the unit, the agent or the task; where it cannot be told for sure, the daemon is taken for this installation's.
  systemd drop-ins are not read. The tray's autostart is read the same way, from the XDG entry, the LaunchAgent or the
  `Run` value: where it can be seen to run another tray than the one beside the `keepster` updated, no tray is ended
  or started, and the Update says so and stands. Where that program cannot be told for sure, or there is no entry, the
  tray is taken for this installation's.
- **The running tray is ended through its lock file.** The CLI reads the pid from `tray.pid`, ends that process,
  waits for the lock to be released and starts the new tray. `keepster install` does the same, so re-running the
  install script, or installing by hand, also leaves the new tray running. Without a graphical session neither ends or
  starts a tray: one already running goes on as the previous release until it is quit, and both say so.
- **Files are replaced before anything restarts**, with the old ones kept aside, on every platform, so the capture
  gap is the restart alone. On Windows an old file is moved aside; elsewhere it is hard-linked or copied aside and
  the new one renamed over it, so `keepster` is never missing. The files kept aside are the rollback: if the
  daemon does not answer `/v1/version` with the new release in time, they are put back and the old daemon
  restarted. The tray is replaced only once the daemon is confirmed, so an Update that is undone never touched
  it.
- **An Update that is broken off is finished or undone by the next one.** From before the first file is touched until
  the Update stands or is put back whole, a marker beside the binaries, `.keepster-update.json`, names both versions
  and the files kept aside, and says whether the Update is being undone. The run holds a lock on it, so a second
  Update is refused meanwhile, and a run that was killed leaves it unlocked. The next `keepster update` goes by it. If
  every file was replaced, it restarts and confirms the daemon, or undoes the Update; if the Update was being undone,
  it finishes that, with exit 1. Either way it then stops. If only some files were replaced, it puts them back and
  goes on with the Update asked for: no daemon had come up on the new release.
- **The files kept aside are removed only under that lock, with no unfinished Update recorded**, as they are the only
  way back. `keepster install` removes them only once its daemon answers.
- **A rollback can leave Roots Unavailable.** If the new daemon started far enough to rewrite Registry records to a
  newer container version (ADR 0010), the old daemon finds them too new (`store_too_new`) until a later Update
  succeeds.
- **Going back to an older release is an Update made only on the person's explicit word**, with a warning that a
  newer store or Segment format stays unreadable to it (ADR 0010).
- **Installs made by a package manager are not handled here.** How an Update recognises one and refuses, naming the
  manager's own command, belongs to the packages' own work (kravlab/keepster#22).
