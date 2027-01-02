# issue-2 — M1 runtime orchestrator (unit `unclaimed:2`, branch `issue-2`, 2027-01-01)

Written by the tick dispatched on issue #2. The prior tick of this issue
committed seven commits and died before pushing (no PR existed; the branch was
local-only). This tick re-measured everything, conformed the decision-log
format, and delivered: `make verify` exit 0 (fmt-check, clippy `-D warnings`,
66 unit + 4 integration tests, 0 warnings), run twice in this tick.

## What this branch shipped

- `crates/log-omen/src/scheduler.rs` (new): `poll_once` — one poll cycle of
  one source, the seam the integration tests drive; `spawn_all` — one task per
  configured source on `[runtime] poll_interval_secs` (default 5);
  `spawn_shutdown_watch` — one SIGINT/SIGTERM path for the whole process;
  `Detector`/`StubDetector` — the M1 detection seam (plain trait, no
  `async-trait`), to be replaced by the M3 agents.
- Checkpoint ordering (D-0008): the write lands only AFTER the surviving batch
  has been handed to the detector — a crash replays a range, never skips one;
  idle polls skip the write. Checkpoints are keyed by the configured source
  name, not the file basename.
- Rotation at runtime (D-0008): rename+create drains the old inode's unread
  tail under logrotate's conventional `<path>.1`, inode-verified, before
  switching to the new file from 0; truncate-in-place restarts from 0 with a
  warn-level discontinuity trace; journald cursor-resumes from the persisted
  checkpoint via `--after-cursor`.
- Graceful shutdown: every source task runs one final flush poll on the
  broadcast before exit; `main.rs` joins all tasks after the web server
  drains. `web::serve` takes the shutdown receiver instead of registering its
  own signal handler.
- Exit criterion (D-0009): `crates/log-omen/tests/orchestrator.rs` +
  `tests/fixtures/syslog.sample`, one test per criterion behavior —
  incremental read, rotation (rename+create), truncate, resume-after-restart —
  all green under `make verify`.
- Decision log: seeded (D-0001..D-0006 from PLAN.md §5, committed by
  6c8e107) and extended with D-0007..D-0009, each filed under `DECISIONS/` in
  the same commit as its change, each checkpointed before the decision.
- Format conformance (this tick): the three entries' `Chose:` lines now quote
  the recorded option verbatim as the checker's prefix rule requires
  (`check-decisions.py:280` — `chose == o or chose.startswith(o + " ")`);
  substance, options and checkpoints unchanged.

## What it did NOT ship

- Detection is a stub by design — M3 owns the LLM agents; `StubDetector`
  records batches and nothing else.
- No journald integration test: the exit criterion is fixture-log (file)
  based, and journald cannot be driven in CI without a real journal; the
  cursor-resume path is covered by the M0 planner tests plus the `poll_once`
  wiring.
- Rotation drain covers logrotate's conventional `.1` name only; `.gz`,
  dateext and `.N` variants are out of M1 scope (D-0008 records the cost and
  the trigger to revisit: a real rotation config that needs them).
- The checkpoint has no discontinuity field (D-0008): truncation loss is
  traced at warn level, not recorded in state.

## Still owed / notes for the next wave

- PR #9 (`issue-3`) is stacked on this branch's head:
  `git merge-base --is-ancestor 61cee94 origin/issue-3` holds (measured in
  this worktree). Merge order matters: this PR before #9, or #9's diff carries
  all of M1.
- The harness checker `check-decisions.py` cannot pass cleanly on this repo:
  its repo root is hardcoded to its own tree — the delivery-factory checkout's
  `scripts/check-decisions.py:51` — `ROOT = os.path.dirname(os.path.dirname(
  os.path.abspath(__file__)))` — so its checkpoint rule validates a project's
  SHAs against the harness repo. Measured: D-0007's checkpoint
  `be95bb98f404b2a0abfe673a96de75da4e05c9ce` called "not a commit in this
  repository" while `git rev-parse be95bb98f404b2a0abfe673a96de75da4e05c9ce^{commit}`
  and `git cat-file -t` resolve it in this worktree. That is a harness-side
  gap (a `--repo`/root argument), not a defect in this log; shared infra is
  not patched from a unit, so it is reported here instead.
- `DECISIONS.md`'s seeded D-0001..D-0006 headings use an em dash and are
  provenance pointers to PLAN.md §5, not live entries; the checker's ENTRY
  parser (`## D-NNNN · title`) does not read them by design. Left as-is:
  converting the separator would make them parse and then refuse on missing
  Question/Options/Checkpoint fields that decisions predating the log cannot
  honestly carry.
- The verbatim-`Chose` conformance commit touches DECISIONS/D-0007..D-0009
  only; the substance of each decision is the prior tick's, committed and
  checkpointed before this round.

## Constraints a stranger would break

- `tests/fixtures/syslog.sample` is copied per test and never mutated in
  place; a test that edits the fixture contaminates the other three, which
  assert on its exact five lines.
- Checkpoints key on the CONFIGURED source name (`poll_once` rewrites
  `cp.source`); keying on the file basename would break two-sources-
  one-basename configs.
- `web::serve` takes the shutdown broadcast receiver; registering a second
  signal handler races the source tasks' final-flush poll against the server
  drain (D-0007).
- The checkpoint write must stay AFTER the detector hand-off (D-0008): the
  reverse order drops the batch on a crash between write and hand-off.