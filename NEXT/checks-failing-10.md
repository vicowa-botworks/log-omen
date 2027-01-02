# checks_failing:10 — the PR #10 CI-fix round on issue-2 (2027-01-02)

Written by the tick dispatched on "PR #10 has failing checks (BLOCKED)".
The prior wave's page is `NEXT/issue-2.md`; its still-true notes are carried
below where they matter to this round. This round fixed the red CI check on
PR #10's head and nothing else: `make verify` exit 0 (fmt-check, clippy
`-D warnings`, 66 unit + 4 integration tests), run against the pre-push tree.

## What this round shipped

- The fix (D-0019, commit 744b7d0):
  `source::file::tests::rotation_without_a_readable_old_file_switches_cleanly`
  now holds an open descriptor on the old file across its unlink, pinning the
  inode, and asserts the fresh read's inode differs. Root cause, measured:
  CI's ext4 runners recycle the freed inode on delete+recreate, so the fresh
  file landed on the checkpoint's inode and `tail::plan` correctly chose
  `Continue@4` — byte 4 of `new1\nnew2\n` is where `new2` starts, exactly
  CI's `left ["new2"]`. Reproduced on this box with a scratch probe feeding
  the real `read_delta` a forged recycled-inode checkpoint. This box's tmpfs
  never recycles (0/200 delete+recreate cycles) and the test reran 0/40
  failures here — the flake was filesystem-dependent, not product logic.
- The decision entry `DECISIONS/D-0019.md`, filed in the same commit as the
  fix, checkpointed first (e0f440e). D-0018 was NOT taken: the allocator
  STEPPED-OVER it (journalled 03:13:22Z by the stopped `unclaimed:4` unit on
  `issue-4`, whose entry file never landed — the D-0014 pattern, #3383).

## What it did NOT ship

- The production hardening for the recycled-inode case (detect a replaced
  file via birth time / statx or a content fingerprint). It needs a new
  dependency and a checkpoint-schema change — escalation-only territory, and
  out of M1 scope. Until it lands, a delete+recreate that recycles the old
  inode silently skips the fresh file's first `offset` bytes: a known limit
  of `(inode, offset)` checkpoints, recorded in D-0019.
- The review's three secondary observations (shutdown-broadcast capacity,
  journald `last_ts` comment, drained-lines-lost edge): non-blocking per the
  reviewer, deliberately left for the re-review round to keep this diff at
  the blocker.
- The merge — supervisor's, denied to this unit.

## Still owed / notes for the next wave

- STATE CHANGE since the prior wave: PR #9 (`issue-3`) MERGED into main at
  1241e84. issue-3 was stacked on this branch, so main now carries all of M1
  — including the flaky test — and PR #10's diff against main is now just the
  two doc commits (308a7af, 71bfd19) plus this round's fix. The prior wave's
  merge-order note ("this PR before #9") resolved the wrong way round; the
  consequence is PR #10 is nearly empty but still the carrier of the test
  fix until it lands.
- TRUNK EXPOSURE — SUPERSEDED same tick, see the corrections section below:
  main does NOT carry the unfixed test; issue-3's 7b40427 (D-0015) fixed it
  and merged through PR #9 before this round's fix was committed.
- The harness checker gap is still true and was re-measured this round:
  `check-decisions.py --log DECISIONS/D-0019.md` refuses the checkpoint
  ("not a commit in this repository") and the anchored citation ("not in the
  tree being gated") because ROOT is hardcoded to the harness tree
  (#3379). Both were verified directly instead: `git rev-parse` resolves
  e0f440e here, and `tail.rs:46` carries the quoted text. Shared infra is
  not patched from a unit; reported here.
- D-0018 remains a journalled-claim gap on `issue-4` (stepped-over by the
  allocator, entry never committed). A resumed issue-4 tick takes the next
  id above the ceiling — D-0020 once this branch's D-0019 is on a ref.
- Carried from `NEXT/issue-2.md`: the fixture is copied per test and never
  mutated in place; checkpoints key on the configured source name; the
  checkpoint write stays after the detector hand-off (D-0008).

## Constraints a stranger would break

- Do not "simplify" the pin in
  `rotation_without_a_readable_old_file_switches_cleanly` away: the open
  descriptor across the unlink is what makes the fresh inode's uniqueness
  structural. Removing it returns the test to filesystem-dependent luck
  (the `assert_ne!` on the inodes will fire loudly if it ever happens).
- Do not reuse D-0018 (journalled claim, see above), and do not renumber any
  existing entry to close a gap.

## Corrections (same tick, after the D-0020 merge — supersedes above where they differ)

After `4b98bb6` was pushed, the mandatory read-after-push showed
`mergeable: CONFLICTING`: PR #9 merged issue-3's round while this round was
working, and issue-3 independently fixed the same flaky test — `7b40427`
(D-0015): create the replacement under a staging name while the old inode is
still linked, then rename into place, asserting the inode premise before the
read. Both fixes address the same root cause this round measured (recycled
inode → `Continue` at the old offset → `["new2"]`); issue-3 measured 0/2000
unlink+create inode reuse on tmpfs, this round 0/200 with a scratch probe
reproducing CI's exact output through the real `read_delta`.

The merge (`a004484`, decision D-0020, checkpoint 386e8c4) resolves the
single-file conflict to **main's blob**: the merged tree keeps issue-3's
D-0015 test. In place of the sections above:

- "What this round shipped" — the product-code fix described there (the D-0019
  pin, `744b7d0`) is superseded on the tree; it remains in history and in the
  D-0019 record. What PR #10 actually carries against main after the merge:
  the D-0007..D-0009 format-conformance fix (`308a7af`), the D-0019/D-0020
  decision records, and the hand-off pages — no product-code delta, because
  the test fix already landed via PR #9.
- "Constraints a stranger would break" — the pin constraint applies to the
  superseded variant only. The invariant that survives: the rotation test's
  fresh-inode premise must stay structural (two live files or a pinned inode)
  and asserted with `assert_ne!` before the read; do not replace it with
  unlink+create and hope.
- D-0020 is taken on this branch (merge commit); the note above about a
  resumed issue-4 tick is corrected: the ceiling is now D-0020, so a resumed
  issue-4 tick gets D-0021.
- Gate on the merged tree: rc=0 — 67 unit + 2 noise-benchmark + 4
  integration tests, 0 failed (counts grew from main's side: issue-3's
  noise-corpus benchmark).
- The production gap both fixes leave open is unchanged: a delete+recreate
  that recycles the inode skips the fresh file's first offset bytes silently.
  Follow-up stands as described above (birth time or content fingerprint;
  new dependency, escalation-only).
- The next push carries the merge and is the head CI must judge; the
  `4b98bb6` run never reported a rollup and is void.