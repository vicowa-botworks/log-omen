# checks_failing:17 — the PR #17 CI-fix round on issue-7 (2027-01-02)

Written by the tick dispatched on "Pull request #17 has failing checks".
The prior wave's page on this branch is `NEXT/issue-7-conflict.md` (the
merge-resolution round); this round supersedes its #16 analysis with a
measured mechanism and carries its constraints forward below. This round
fixed the red CI check on PR #17's head and nothing else: `make verify`
green against the pre-push tree.

## What this round shipped

- The fix (D-0039, commit 07a185b): the two unsynchronized
  append-before-poll test writes — `appended_bytes_are_read_once` in
  `crates/log-omen/src/source/file.rs` and
  `poll_reads_appends_and_then_is_idle` in `crates/log-omen/src/scheduler.rs`
  — are now synchronous std::fs writes with an asserted size premise
  between the append and the second poll. Root cause, measured: tokio
  1.55.1's `File::poll_write` buffers the write and returns `Ready` before
  the write(2) runs (the pending task sits in `State::Busy` until the next
  poll or flush), so `write_all` resolved once the bytes were buffered, not
  once on disk — the tests' append blocks dropped the File with no flush,
  and the next poll's stat could legitimately see the old size. Instrumented
  capture: `Idle` arm on a successful stat, `stat_size=6` at the
  checkpoint's own inode, the same file at 13 bytes microseconds later,
  retry reads exactly the appended line. The tailer's planner and reader are
  unchanged; the planner was correct for the state it saw.
- The decision entry `DECISIONS/D-0039.md`, filed in the same commit as the
  fix, checkpointed first (de21f8f).
- CI-log access is broken box-side: `abox run-logs --repo vicowa-botworks/log-omen
  --id <run>` rejects every real run id with "argument 'id' must be a number"
  (audits 6b8c1c528e6f, 14fa6fd8c228, 0367fecf3dbb, e1b283d3a3b1). Diagnosis
  was by local reproduction instead: 1/24 uninstrumented at the recorded
  conditions, caught instrumented under doubled parallel load.

## What it did NOT ship

- The `stat_file` hardening. `stat_file` maps every non-file metadata error
  to "absent" (`None`), so a transient stat error silently masquerades as a
  missing source — contrary to `poll_once`'s documented contract ("Errors
  propagate; the caller retries on the next cadence tick with the checkpoint
  untouched"). It is NOT the measured flake mechanism (the capture shows a
  successful stat reporting the old size), so it stays out of this fix's
  scope; filed as issue #21 with the evidence, owed as its own change.
- Issue #16 is not closed by this round: it fixes the two test sites
  measured here. #16's wider question — any other unsynchronized write path,
  and the kernel-visibility framing it raises — is untouched. Whoever works
  #16 next should read this page first.

## Constraints a stranger would break

- Do NOT "simplify" the std::fs appends back to tokio writes without a
  flush: tokio 1.55's buffered `write_all` resolves before the data is on
  disk, and a following read can legitimately miss it. The size-premise
  assertions (`len(), 13` / `len(), 19`) are the tripwire — keep them.
- The `write_file` helpers (file.rs, scheduler.rs) use tokio `write_all` +
  `flush`; the flush drains the pending write task, so they are safe as they
  stand.
- `abox run-logs` is unusable on this box for real run ids (above); do not
  spend tick ceiling on it — reproduce locally.