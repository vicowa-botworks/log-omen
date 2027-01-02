# issue-3 — M2: filter pipeline wiring + noise-corpus benchmark (unclaimed:3 tick, 2027-01-02)

## What this branch shipped

- The stack (D-0010): issue-3 merges the preserved M1 head (`issue-2` @
  61cee94 — seven commits the dead unclaimed:2 tick left unpushed; the
  supervisor's bundle at
  /home/aibot/prj/at-risk/branch-unclaimed:2-61cee94.bundle). Once this
  branch pushes, those commits have a second durable copy on origin.
- The M2 deliverable (D-0011): two builtin rule families (sshd preauth
  churn, pam session bookkeeping) in `filter::builtin_rules()`; the
  inherited systemd lifecycle rule un-anchored (its `^` suppressed no real
  timestamped unit noise — the corpus surfaced it);
  `tests/fixtures/noise-corpus.log` (63 lines: ssh reconnects, cron
  chatter, systemd unit noise, a dedup-only duplicate family, 10 signal
  lines at or above the noise floor); `tests/noise_benchmark.rs` asserting
  the exit criterion at two seams — per-line verdicts at the engine
  (measured 94.3% suppression, criterion >=90%) and `scheduler::poll_once`
  end to end (zero error-and-above lines lost, D-0006). The benchmark runs
  under `cargo test --workspace`, so CI runs it.
- Scope item 1 (wiring) is delivered by the stacked M1: `scheduler.rs`
  `poll_once` runs floor -> rules -> dedup -> detector -> checkpoint. No
  part of #3's scope is withheld by this branch.

## What is still owed

- Review of the stacked M1 diff. It rode here unreviewed — its own tick
  died mid-review-round — so reviewers read M1+M2 as one diff. The M1
  exit-criterion tests (tests/orchestrator.rs) were never run to green
  under a finished tick either; this branch's `make verify` is the first
  full run over them.
- Issue #2 stays open on purpose: its scope rides in this branch but its
  closure belongs to its own evidence path. If this PR merges, the next
  #2 tick should take the satisfied-by-main path (measure, comment,
  close), not re-derive.
- The reviewer ask: requesting reviews is denied to units (H-0010); the
  supervisor pokes any open PR with an empty reviewer list on its own
  schedule. Nothing is owed from this unit there.
- If `source::file::tests::appended_bytes_are_read_once` flakes again —
  observed twice under the first full-workspace build load, then 12+ clean
  runs since, including two full `make verify` passes — it wants its own
  issue. It is inherited M1 code, untouched by this diff, and not fixed
  here.

## Constraints a stranger would break

- The stack lives on `issue-3` only. Do not push `issue-2` or the
  at-risk bundle from this tree; the two branches carry the same commits.
- The sshd builtin rule is anchored to preauth connect/close churn
  deliberately. Widening it toward `Failed password`-shaped evidence would
  suppress intrusion signal (PLAN.md §1) — the corpus keeps such lines
  unmatched on purpose; keep the test red before widening a rule.
- Noise corpus ground truth is parsed severity: every signal line parses
  at or above `Severity::NOISE_FLOOR` via a `<N>` prefix or an embedded
  severity word. A new signal line without one silently becomes "noise"
  to the benchmark's arithmetic.