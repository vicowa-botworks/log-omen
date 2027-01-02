# issue-4 — M3 detection-loop wiring (PR #23 open, 2027-01-02)

Supersedes NEXT/issue-4-conflict.md as this branch's ledger; that page
keeps the conflict-round record with its now-landed items corrected.

## What this branch shipped (this round)

- D-0018 (commit f31e683) — the detection loop is wired end to end:
  `Detector::observe` returns a hand-boxed `Send` future (no
  `async-trait`, D-0007); `poll_once` awaits it before the checkpoint, so
  a range checkpoints only after durable handling (D-0008).
  `AgentDetector` batches within the provider's spend cap (`budget_for`,
  default 4096), analyzes under the D-0013 policy (one schema-restate
  retry, then quarantine with both raw replies), persists findings, and
  resolves `Ok` only when every batch is durably handled. `spawn_all`
  resolves the provider per source (`Config::provider_for`); a source
  without one keeps the M1 stub behind a loud warn. A provider outage
  propagates `Err` with the checkpoint untouched — the unread range is
  the buffer, one probe per cadence.
- The measured fix inside D-0018: without a dedup rollback, the re-read of
  a held range collapsed as "already seen" and the checkpoint advanced
  un-analyzed (poll came back `Ok` with the signal line deduped away —
  measured, not argued). `poll_once` now marks the pipeline's dedup state
  before the pipeline and rolls it back when `observe` fails
  (`filter.rs`: `DedupMark`, `mark_dedup`, `rollback_dedup`).
- D-0040 (commit 7f9718e) — the producer-side alert hook: `AlertProducer`
  drives `alert::route` at a finding's birth (awaited inline; delivery
  failure logged, never propagated — failing the poll would grow a
  duplicate finding per cycle) and implements `FindingHook` for lifecycle
  transitions. An outage episode's "buffer + alert once" (PLAN.md §2.5)
  is counted by delivery: a failed send stays pending for the next
  cycle's attempt; a delivered one is never re-sent for the same episode.
- Tests — `tests/detection_loop.rs` (5): the ticket's exit criterion end
  to end (fixture anomaly → expected finding with full evidence chain),
  malformed answer quarantined with both replies, outage buffers the range
  with one probe per cycle and recovers without a storm (exactly one
  episode alert across repeated failed polls), a crit finding's birth
  alert lands on the wire, a below-threshold finding never sends.
  Provider mocks only — never the network (D-0004). Gate: `make verify`
  green (94 lib tests + 5 detection-loop + the existing orchestrator,
  telegram, noise-benchmark suites).

## What is still owed

- PR #23 review and merge — supervisor verbs. Review request sits with
  team `workers` (no individual reviewer yet; `reviewDecision` empty is
  the team-hold shape, not "nobody asked"); CI `test` was IN_PROGRESS at
  head 7f9718e.
- #16 (tailer flake, `appended_bytes_are_read_once`) remains unfixed and
  #12 (inode-reuse skip) is adjacent — whoever takes #16 reads #12 first
  (same module, same inode-identity machinery; the conflict page's note
  stands).
- M4 (issues #5/#6 UI): the lifecycle's transition call sites must pass
  `AlertProducer` (as the `FindingHook`) to `transition_finding` — the
  mechanism exists, no runtime caller does yet.
- Consolidating the two `estimate_tokens` copies (`llm::` chars/4 vs
  `agent::` bytes/4) — noted at D-0032's reconciliation, not this tick's
  scope.

## Re-verification (2027-01-02, unit `continue_branch:23`)

This tick's dispatch premise — that this page still declares outstanding
unit work at the current head — did not survive measurement. Per the
standing rule neither the dispatch nor the page is authoritative, so every
carried claim was re-measured against live state before this edit. Verdict:
no unit work is outstanding on this branch; every owed-list item above is a
recorded deferral owned by another unit, another ticket, or the operator,
and each still measures as owed:

- Branch state: HEAD `7565abf` = `origin/issue-4` (fetched with
  `git fetch --prune origin` this tick); `origin/main` = `4275cc7`,
  merge-base `4275cc7`, 5 ahead / 0 behind — no sync commit is owed; merge
  order stays the supervisor's.
- Runtime wiring: the detection loop this ticket owns is wired on this
  branch — `spawn_all` resolves the real detector per source via
  `Config::provider_for` (`scheduler.rs:236` "let mut detector: Box<dyn
  Detector> = match config.provider_for(&source) {"), falling back to
  `StubDetector` behind a loud warn for a source without a provider. The
  exit criterion (fixture anomaly -> categorized Finding, full evidence
  chain) is covered by `tests/detection_loop.rs`, which the gate runs.
- `estimate_tokens` — the owed item's "two copies" premise does not hold at
  this head: this branch carries exactly ONE, `agent.rs:73` "pub fn
  estimate_tokens(text: &str) -> usize {" (bytes/4 via `len().div_ceil(4)`).
  The `llm::` chars/4 copy the item names lives only on branch `issue-8`
  (commits `7911429` / `97c4591`); `git merge-base --is-ancestor 7911429
  HEAD` is false here and this branch's `llm/` has no token estimation.
  There is nothing to consolidate on this branch; the reconciliation is a
  cross-branch concern for when both land on main, not issue-4 unit work.
- Lifecycle transitions: `transition_finding` (`state.rs:280` "pub fn
  transition_finding(") still has no runtime caller — only `state.rs` unit
  tests. The mechanism (`FindingHook` + `AlertProducer`, D-0040) is
  delivered, and D-0040 explicitly assigns the runtime call site to M4
  ("with M4 passing it to `transition_finding`"). #5 (M4) and #6 (M5) both
  still OPEN from the API. Not issue-4 work.
- #16 (tailer flake) and #12 (inode-reuse skip) both still OPEN from the
  API — separate tailer tickets, not the detection loop. The ledger's
  "whoever takes #16 reads #12 first" note stands.
- PR #23 read back from the API before this edit: OPEN, head `7565abf`, CI
  `test` SUCCESS on the head (completed 2027-01-02T10:02:30Z — superseding
  the "IN_PROGRESS at 7f9718e" note above), `reviews: []`, `reviewDecision`
  empty, `mergeStateStatus: BLOCKED`, `mergeable: MERGEABLE`. The
  review-request read shows team `workers` holding and no users — the empty
  `reviewDecision` is the team-hold shape, not "nobody asked". The reviewer
  ask and the merge stay the supervisor's path.
- Issue #4's comment thread and PR #23's comment thread are both empty
  (read this tick): no new human verdict or directive since the ledger.
- This tick adds this page section and one PR comment; no code changed, no
  decision allocated — re-verifying recorded deferrals against live state
  is not a new judgement call (issue-8 tick-4/5/6 set the precedent).

## Re-verification (2027-01-02, second dispatch of `continue_branch:23`)

The dispatch was re-issued with the same premise ("the ledger still declares
outstanding unit work at this head"). At HEAD `1f07f45` (= `origin/issue-4`,
fetched this tick; the branch has not moved since the prior section was
committed) the premise is again refuted — no unit work is outstanding on this
branch, and every owed-list item above remains a recorded deferral owned by
another unit, another ticket, or the operator:

- Branch: 6 ahead / 0 behind `origin/main` (`4275cc7`, merge-base = trunk
  head); no sync owed. (The prior section's "5 ahead" was the count at
  `7565abf`, before this branch's own ledger commit `1f07f45`.)
- PR #23 read back this tick: OPEN, head `1f07f45` (= local HEAD), CI `test`
  SUCCESS on this head, completed 2027-01-02T10:52:14Z (superseding the
  10:02:30Z run on `7565abf` recorded above), `reviews: []`, `reviewDecision`
  empty, `mergeable: MERGEABLE`, `mergeStateStatus: BLOCKED`. The review ask
  and the merge stay the supervisor's path.
- Code re-measured at this head: `estimate_tokens` still exactly one copy
  (`agent.rs:73` "pub fn estimate_tokens(text: &str) -> usize {", bytes/4);
  `transition_finding` (`state.rs:280` "pub fn transition_finding(") still
  has no runtime caller — only `state.rs` unit tests and an `agent.rs` doc
  comment; `spawn_all` still resolves the real detector via
  `Config::provider_for` (`scheduler.rs:236` "let mut detector: Box<dyn
  Detector> = match config.provider_for(&source) {");
  `tests/detection_loop.rs` still carries its 5 tests.
- Issues #4, #5, #6, #12, #16 all read OPEN from the API this tick. Issue #4's
  thread is empty; PR #23's thread carries only the prior tick's
  re-verification comment.
- This tick adds this section and one PR comment; no code changed, no
  decision allocated — re-verifying recorded deferrals against live state is
  not a new judgement call (the precedent the prior section cites).

## Re-verification (2027-01-02, third dispatch of `continue_branch:23`)

The dispatch was re-issued a third time with the same premise ("the ledger
still declares outstanding unit work at this head"). At HEAD `a40cd26`
(= `origin/issue-4`, fetched with `git fetch --prune origin` this tick; the
branch has not moved since the second-dispatch note committed) the premise
is again refuted — no unit work is outstanding on this branch, and every
owed-list item above remains a recorded deferral owned by another unit,
another ticket, or the operator:

- Branch: 7 ahead / 0 behind `origin/main` (`4275cc7`, merge-base = trunk
  head); no sync owed. (The second-dispatch section's "6 ahead" was the
  count at `1f07f45`, before this branch's own second-dispatch note
  `a40cd26`.)
- PR #23 read back from the API this tick: OPEN, head `a40cd26` (= local
  HEAD), CI `test` SUCCESS on this head (completed 2027-01-02T11:28:04Z —
  superseding the 10:52:14Z run on `1f07f45` recorded above), `reviews: []`,
  `reviewDecision` empty, `mergeable: MERGEABLE`, `mergeStateStatus:
  BLOCKED`. The review-request read (`abox pr-review-requests`) shows team
  `workers` holding and no users — the empty `reviewDecision` is the
  team-hold shape, not "nobody asked". The reviewer ask and the merge stay
  the supervisor's path.
- Code re-measured at this head: `estimate_tokens` still exactly one copy
  (`agent.rs:73` "pub fn estimate_tokens(text: &str) -> usize {", bytes/4);
  `transition_finding` (`state.rs:280` "pub fn transition_finding(") still
  has no runtime caller — every call site sits inside `state.rs`'s
  `mod tests` (opens at `state.rs:550`) plus one doc comment
  (`agent.rs:363`); `spawn_all` still resolves the real detector via
  `Config::provider_for` (`scheduler.rs:236` "let mut detector: Box<dyn
  Detector> = match config.provider_for(&source) {");
  `tests/detection_loop.rs` still carries its 5 `#[tokio::test]` tests.
  The `issue-8` commits the consolidation item names (`7911429` /
  `97c4591`) exist in this clone but `git merge-base --is-ancestor 7911429
  HEAD` is false — there is nothing to consolidate on this branch.
- `DECISIONS/D-0040.md` still assigns the runtime transition call site to
  M4 (line 28 "with M4 passing it to `transition_finding`"); #5 (M4) and
  #6 (M5) both still read OPEN from the API.
- Issues #4, #5, #6, #12, #16 all read OPEN from the API this tick. Issue
  #4's comment thread is empty; PR #23's thread carries only the two prior
  ticks' re-verification comments — no new human verdict or directive.
- This tick appends this section and one PR comment; no code changed, no
  decision allocated — re-verifying recorded deferrals against live state
  is not a new judgement call (the precedent the prior sections cite).

## Constraints a stranger would break

- The dedup-rollback invariant: any new failure path between the
  pipeline and the checkpoint must roll the `DedupMark` back — otherwise
  a held range checkpoints un-analyzed. This is measured loss, not a
  style preference.
- The episode-alert state (`in_outage` / `outage_alerted`) is
  per-detector; the reset on success is what makes "once per episode"
  true. A new `Err` path that should stay silent must not clear
  `outage_alerted` carelessly.
- `AgentDetector` takes its budget at construction (`budget_for` =
  provider `max_batch_tokens`, else `DEFAULT_MAX_BATCH_TOKENS` = 4096,
  the value config.rs documents). Changing the config default means
  changing both together.
- mockito dispatches in registration order and skips a mock at its
  expected hit count (#3445) — the telegram tests' "never sent" proof
  relies on a fallback mock that stays at zero hits.
- The D-0015 structural-rotation-test rule still stands
  (NEXT/issue-3-checks-failing.md): never unlink+create in a rotation
  test.