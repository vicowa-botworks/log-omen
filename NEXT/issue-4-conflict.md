# issue-4 — conflict:11 tick: PR #11 merged with origin/main (2027-01-02)

## What this branch shipped (this round)

- D-0026 — the PR #11 merge conflict is resolved. The single conflict was
  `parses_sample_and_defaults` in crates/log-omen/src/config.rs: issue-4
  appended the D-0005 redaction-default assertion, main appended the D-0008
  poll-interval-default assertion. Both are kept; everything else
  auto-merged (main's rotation drain D-0008, scheduler, M4/M5 web+alert
  code, issue-3's entries, noise-corpus benchmark). Merge commit 707c27a,
  checkpoint 6d74d79.
- `make verify` exit 0 on the merged tree: fmt-check, clippy -D warnings,
  89 workspace unit tests + 7 integration tests green in the gate run.
- Flaky-test issue filed: #16 (`appended_bytes_are_read_once`, 1/16 under
  full-suite load measured here, 0/30 alone; the issue-3 pages had recorded
  it twice before, "if it recurs, it wants its own issue" — it recurred).

## What is still owed

- The approval does not survive this push. hermesvicowa's APPROVED was
  filed at a087d93; this repo does not carry a stale approval across a new
  head (measured on #269 in the harness lineage), so the read-back after
  push decides whether a re-review is owed. Requesting it is not a unit
  verb; the supervisor pokes on its own schedule.
- CI must re-run green on 707c27a. The `test` check was red on a087d93 for
  the #16 flake; the merge does not change that test, so a red re-run is
  #16 recurring, not a regression from this merge. #16 is unfixed — the
  next tick that touches source/file.rs or the test harness should take it.
- The M3 detection-loop wiring that this page still listed as owed LANDED
  in PR #23 (2027-01-02): D-0018 (seam + `AgentDetector` + `spawn_all`
  wiring + the dedup rollback) and D-0040 (producer alert hook), with the
  end-to-end fixture tests in `tests/detection_loop.rs`. The old D-0018
  checkpoint 7fecdd6 was never used — the entry was written against
  38c69c1, this branch's pre-wiring head. See NEXT/issue-4.md for the
  current ledger.
- Issue #12 (tailer inode-reuse skip) remains open and adjacent to #16;
  whoever fixes #16 should read it first — same module, same inode-identity
  machinery.

## Constraints a stranger would break

- The config.rs test now pins BOTH defaults (redact None, poll 5). Dropping
  either assertion re-opens a silent regression path for D-0005 / D-0008.
- Do not "fix" #16 by deleting or loosening the assertion before the
  mechanism is measured: the failing shape (0 lines where 1 expected) is
  only producible by the `Idle` plan branch, and whether that is a test
  race or a product race decides where the fix lives.
- The D-0015 structural-rotation-test rule still stands (NEXT/issue-3-checks-failing.md):
  never unlink+create in a rotation test.