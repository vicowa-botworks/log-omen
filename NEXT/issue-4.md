# issue-4 — M3 detection-loop wiring (PR #23 open, 2027-01-02)

Supersedes NEXT/issue-4-conflict.md as this branch's ledger; that page
keeps the conflict-round record with its now-landed items corrected.

Status note (2027-01-02, twelfth `continue_branch:23` dispatch): no unit
work is outstanding on this branch. Every item under "What is still owed"
below is a recorded deferral owned by another unit, another ticket, or the
operator — the per-item measurements against live state are in the newest
re-verification section at the end of this page.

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

## Checks-failing dispatch (2027-01-02, unit `checks_failing:23`)

The dispatch named PR #23's failing check ("a check concluded failure
(BLOCKED)"). Measured at head `28463c3` before any edit:

- PR #23 read back from the API: OPEN, head `28463c3` (= local HEAD after
  `git fetch --prune origin`), `mergeable: MERGEABLE`,
  `mergeStateStatus: BLOCKED`, `reviews: []`, `reviewDecision` empty —
  the team-hold shape (the review request sits with team `workers`, read
  via `abox pr-review-requests`). The sole check is CI's `test`,
  conclusion FAILURE on this head (run `53293998209`, started 11:57:22Z,
  completed 11:57:57Z — 35 seconds). The BLOCKED is the review hold, not
  the check; the check's own conclusion is the FAILURE.
- The failure cannot come from the code: `28463c3` differs from the last
  green head `a40cd26` (CI `test` SUCCESS, completed 11:28:04Z) only by a
  44-line docs append to this ledger page — zero Rust changes — and
  `make verify` re-measured green on `28463c3` this tick (rc=0,
  fmt-check + clippy `-D warnings` + all 7 test binaries ok). The prior
  four issue-4 runs (heads `7f9718e`, `7565abf`, `1f07f45`, `a40cd26`)
  all read SUCCESS. A 35-second run is too short to have reached the
  tests, so the failure is infrastructural or setup-stage, not a test.
- The run's logs are unreadable through the broker: `run-logs` and
  `run-view` reject the 11-digit run ID at the broker's numeric
  validation. Measured boundary: IDs ≤ 9999999999 pass validation and
  reach GitHub (404 for runs that do not exist); IDs ≥ 10000000000 die
  with "argument 'id' must be a number". Every current GitHub run ID is
  11 digits, so no current run's logs can be read from this box. The
  defect is reported on the PR thread; shared infra is not patched or
  bypassed unilaterally — the fix decision is the operator's.
- Disposition (D-0041, committed with this section): treat the failure as
  transient infrastructure and re-trigger CI by pushing this tick's
  required ledger commit. The push moves the head, CI re-runs on the new
  head, and the re-run's conclusion is read back from the API and posted
  on the PR thread — the ledger records the state at push time, so the
  thread carries the freshest CI fact. No code changed; no history
  rewrite.

Still owed after this section, unchanged from the re-verification above:

- PR #23 review and merge — supervisor verbs; the team `workers` review
  request stands and this push spends no review because none was filed.
- The broker `run-logs`/`run-view` numeric-validation defect (11-digit run
  IDs rejected) — operator/infra; until it is fixed no run's logs can be
  read from this box, which is why a CI failure here is dispositioned by
  measurement instead of by log.
- #16 (tailer flake), #12 (inode-reuse skip), the M4 transition call
  site, and the `estimate_tokens` consolidation remain the recorded
  deferrals they are; none is issue-4 unit work.

## Correction (2027-01-02, same unit `checks_failing:23`, after the re-run)

- The re-run on head `275382e` (run `53297522867`) concluded **SUCCESS**
  at 12:30:08Z — 31 seconds end to end. That measurement refutes one
  sub-clause of the section above: a 35-second run is NOT "too short to
  have reached the tests" — a full warm-cache run (fmt + clippy + the
  whole suite) completes in ~31 s, so the failed run could have reached
  any step. Corrected record: the failure did not reproduce on the
  re-run, and with the logs unreadable through the broker (defect above)
  the failing step stays unidentified; the diff-based reasoning still
  rules out a code-caused failure — docs-only diff from the green head
  `a40cd26`, identical code green 30 minutes earlier, local `make verify`
  green on the failing head itself (106 passed / 0 failed).
- CI `test` is SUCCESS on head `275382e` (run `53297522867`). The
  checks-failing dispatch is resolved by the re-trigger (D-0041); the PR
  remains BLOCKED on the review hold only (team `workers`, `reviews: []`
  after the push — none was filed to spend).

## Re-verification (2027-01-02, fourth dispatch of `continue_branch:23`)

The dispatch was re-issued a fourth time with the same premise ("the ledger
still declares outstanding unit work at this head"). At HEAD `5940379`
(= `origin/issue-4`, fetched with `git fetch --prune origin` this tick; the
branch has not moved since the Correction section's commit) the premise is
again refuted — no unit work is outstanding on this branch, and every
owed-list item above remains a recorded deferral owned by another unit,
another ticket, or the operator:

- Branch: 11 ahead / 0 behind `origin/main` (`4275cc7`, merge-base = trunk
  head); no sync owed. (The third-dispatch section's "7 ahead" was the
  count at `a40cd26`, before the checks-failing tick's four commits
  `28463c3`/`b865158`/`275382e`/`5940379`.)
- PR #23 read back from the API this tick: OPEN, head `5940379` (= local
  HEAD), CI `test` SUCCESS on this head (run `53297899600`, completed
  2027-01-02T12:33:24Z — superseding the `275382e` run the Correction
  section records), `reviews: []`, `reviewDecision` empty,
  `mergeable: MERGEABLE`, `mergeStateStatus: BLOCKED`. The review-request
  read (`abox pr-review-requests`) shows team `workers` holding and no
  users — the empty `reviewDecision` is the team-hold shape, not "nobody
  asked". The reviewer ask and the merge stay the supervisor's path.
- The checks-failing disposition (D-0041) measures as fully delivered at
  this head: the re-trigger ran, the re-runs on heads `275382e` and
  `5940379` both concluded SUCCESS, and the Correction section's record
  stands as written.
- Code re-measured at this head: `estimate_tokens` still exactly one copy
  (`crates/log-omen/src/agent.rs:73` "pub fn estimate_tokens(text: &str)
  -> usize {", bytes/4); `transition_finding`
  (`crates/log-omen/src/state.rs:280` "pub fn transition_finding(") still
  has no runtime caller — every call site sits inside `state.rs`'s
  `mod tests` (opens at `state.rs:550` "mod tests {") plus one doc comment
  (`crates/log-omen/src/agent.rs:363`); `spawn_all` still resolves the
  real detector via `Config::provider_for`
  (`crates/log-omen/src/scheduler.rs:236` "let mut detector: Box<dyn
  Detector> = match config.provider_for(&source) {");
  `crates/log-omen/tests/detection_loop.rs` still carries its 5
  `#[tokio::test]` tests. The `issue-8` commits the consolidation item
  names (`7911429` / `97c4591`) exist in this clone but are not ancestors
  of this head — nothing to consolidate on this branch.
- `DECISIONS/D-0040.md` still assigns the runtime transition call site to
  M4 (line 28 "with M4 passing it to `transition_finding`"); #5 (M4) and
  #6 (M5) both still read OPEN from the API.
- Issues #4, #5, #6, #12, #16 all read OPEN from the API this tick. Issue
  #4's comment thread is empty; PR #23's thread carries only the four
  prior ticks' comments (three re-verifications, the checks-failing
  disposition) — no new human verdict or directive.
- This tick appends this section and one PR comment; no code changed, no
  decision allocated — re-verifying recorded deferrals against live state
  is not a new judgement call (the precedent the prior sections cite).

Still owed after this section, unchanged:

- PR #23 review and merge — supervisor verbs; the team `workers` review
  request stands and this push spends no review because none was filed.
- The broker `run-logs`/`run-view` numeric-validation defect (11-digit run
  IDs rejected) — operator/infra; until it is fixed no run's logs can be
  read from this box.
- #16 (tailer flake), #12 (inode-reuse skip), the M4 transition call
  site, and the `estimate_tokens` consolidation remain the recorded
  deferrals they are; none is issue-4 unit work.

## Re-verification (2027-01-02, fifth dispatch of `continue_branch:23`)

The dispatch was re-issued a fifth time with the same premise ("the ledger
still declares outstanding unit work at this head"). At HEAD `cbc3b27`
(= `origin/issue-4`, fetched with `git fetch --prune origin` this tick; the
branch has not moved since the fourth-dispatch note committed and pushed)
the premise is again refuted — no unit work is outstanding on this branch,
and every owed-list item above remains a recorded deferral owned by another
unit, another ticket, or the operator:

- Branch: 12 ahead / 0 behind `origin/main` (`4275cc7`, merge-base = trunk
  head); no sync owed. (The fourth-dispatch section's "11 ahead" was the
  count at `5940379`, before this branch's own fourth-dispatch note
  `cbc3b27`.)
- PR #23 read back from the API this tick: OPEN, head `cbc3b27` (= local
  HEAD), CI `test` SUCCESS on this head (run `53300994528`, completed
  2027-01-02T13:02:28Z — superseding the `5940379` run the fourth-dispatch
  section records), `reviews: []`, `reviewDecision` empty, `mergeable:
  MERGEABLE`, `mergeStateStatus: BLOCKED`. The review-request read
  (`abox pr-review-requests`) shows team `workers` holding and no users —
  the empty `reviewDecision` is the team-hold shape, not "nobody asked".
  The reviewer ask and the merge stay the supervisor's path.
- Code re-measured at this head: `estimate_tokens` still exactly one copy
  (`crates/log-omen/src/agent.rs:73` "pub fn estimate_tokens(text: &str)
  -> usize {", bytes/4 via `len().div_ceil(4)`); `transition_finding`
  (`crates/log-omen/src/state.rs:280` "pub fn transition_finding(") still
  has no runtime caller anywhere in the workspace — every call site sits
  inside `state.rs`'s `mod tests` (opens at `state.rs:550` "mod tests {")
  plus the doc comment at `crates/log-omen/src/agent.rs:361` "No runtime
  call site exists yet", and `DECISIONS/D-0040.md:28` "with M4 passing it
  to `transition_finding` — concretely:" still assigns the call site to
  M4; `spawn_all` still resolves the real detector via
  `Config::provider_for`
  (`crates/log-omen/src/scheduler.rs:236` "let mut detector: Box<dyn
  Detector> = match config.provider_for(&source) {");
  `crates/log-omen/tests/detection_loop.rs` still carries its 5
  `#[tokio::test]` tests. The `issue-8` commits the consolidation item
  names (`7911429` / `97c4591`) exist in this clone but are not ancestors
  of this head — nothing to consolidate on this branch.
- Issues #4, #5, #6, #12, #16 all read OPEN from the API this tick. Issue
  #4's comment thread is empty; PR #23's thread carries only the five
  prior ticks' comments — no new human verdict or directive.
- The checks-failing disposition (D-0041) remains fully delivered: CI
  `test` reads SUCCESS on the current head and no failure has recurred
  since the Correction section.
- This tick appends this section and one PR comment; no code changed, no
  decision allocated — re-verifying recorded deferrals against live state
  is not a new judgement call (the precedent the prior sections cite).

Still owed after this section, unchanged:

- PR #23 review and merge — supervisor verbs; the team `workers` review
  request stands and this push spends no review because none was filed.
- The broker `run-logs`/`run-view` numeric-validation defect (11-digit run
  IDs rejected) — operator/infra; until it is fixed no run's logs can be
  read from this box.
- #16 (tailer flake), #12 (inode-reuse skip), the M4 transition call
  site, and the `estimate_tokens` consolidation remain the recorded
  deferrals they are; none is issue-4 unit work.

## Re-verification (2027-01-02, sixth dispatch of `continue_branch:23`)

The dispatch was re-issued a sixth time with the same premise ("the ledger
still declares outstanding unit work at this head"). At HEAD `d8da657`
(= `origin/issue-4`, fetched with `git fetch --prune origin` this tick; the
branch has not moved since the fifth-dispatch note committed and pushed)
the premise is again refuted — no unit work is outstanding on this branch,
and every owed-list item above remains a recorded deferral owned by another
unit, another ticket, or the operator:

- Branch: 13 ahead / 0 behind `origin/main` (`4275cc7`, merge-base = trunk
  head); no sync owed. (The fifth-dispatch section's "12 ahead" was the
  count at `cbc3b27`, before this branch's own fifth-dispatch note
  `d8da657`.)
- PR #23 read back from the API this tick: OPEN, head `d8da657` (= local
  HEAD), CI `test` SUCCESS on this head (run `53304211886`, completed
  2027-01-02T13:31:52Z — superseding the `cbc3b27` run `53300994528` the
  fifth-dispatch section records), `reviews: []`, `reviewDecision` empty,
  `mergeable: MERGEABLE`, `mergeStateStatus: BLOCKED`. The review-request
  read (`abox pr-review-requests`) shows team `workers` holding and no
  users — the empty `reviewDecision` is the team-hold shape, not "nobody
  asked". The reviewer ask and the merge stay the supervisor's path.
- Code re-measured at this head: `estimate_tokens` still exactly one copy
  (`crates/log-omen/src/agent.rs:73` "pub fn estimate_tokens(text: &str)
  -> usize {", bytes/4 via `len().div_ceil(4)`); `transition_finding`
  (`crates/log-omen/src/state.rs:280` "pub fn transition_finding(") still
  has no runtime caller anywhere in the workspace — every call site sits
  inside `state.rs`'s `mod tests` (opens at `state.rs:550` "mod tests {")
  plus the doc comment at `crates/log-omen/src/agent.rs:361` "No runtime
  call site exists yet"; `DECISIONS/D-0040.md:28` "with M4 passing it to
  `transition_finding` — concretely:" still assigns the call site to M4.
  #5 (M4) and #6 (M5) both still read OPEN from the API. `spawn_all`
  still resolves the real detector via `Config::provider_for`
  (`crates/log-omen/src/scheduler.rs:236` "let mut detector: Box<dyn
  Detector> = match config.provider_for(&source) {");
  `crates/log-omen/tests/detection_loop.rs` still carries its 5
  `#[tokio::test]` tests. The `issue-8` commits the consolidation item
  names (`7911429` / `97c4591`) exist in this clone but are not ancestors
  of this head — nothing to consolidate on this branch.
- Issues #4, #5, #6, #12, #16 all read OPEN from the API this tick. Issue
  #4's comment thread is empty; PR #23's thread carries only the six
  prior ticks' comments — no new human verdict or directive.
- The checks-failing disposition (D-0041) remains fully delivered: CI
  `test` reads SUCCESS on the current head and no failure has recurred
  since the Correction section.
- This tick appends this section and one PR comment; no code changed, no
  decision allocated — re-verifying recorded deferrals against live state
  is not a new judgement call (the precedent the prior sections cite).

Still owed after this section, unchanged:

- PR #23 review and merge — supervisor verbs; the team `workers` review
  request stands and this push spends no review because none was filed.
- The broker `run-logs`/`run-view` numeric-validation defect (11-digit run
  IDs rejected) — operator/infra; until it is fixed no run's logs can be
  read from this box.
- #16 (tailer flake), #12 (inode-reuse skip), the M4 transition call
  site, and the `estimate_tokens` consolidation remain the recorded
  deferrals they are; none is issue-4 unit work.

## Re-verification (2027-01-02, seventh dispatch of `continue_branch:23`)

The dispatch was re-issued a seventh time with the same premise ("the ledger
still declares outstanding unit work at this head"). At HEAD `b322f7e`
(= `origin/issue-4`, fetched with `git fetch --prune origin` this tick; the
branch has not moved since the sixth-dispatch note committed and pushed) the
premise is again refuted — no unit work is outstanding on this branch, and
every owed-list item above remains a recorded deferral owned by another unit,
another ticket, or the operator:

- Branch: 14 ahead / 0 behind `origin/main` (`4275cc7`, merge-base = trunk
  head); no sync owed. (The sixth-dispatch section's "13 ahead" was the
  count at `d8da657`, before this branch's own sixth-dispatch note
  `b322f7e`.)
- PR #23 read back from the API this tick: OPEN, head `b322f7e` (= local
  HEAD), CI `test` SUCCESS on this head (run `53307263731`, completed
  2027-01-02T13:59:59Z — superseding the `d8da657` run `53304211886` the
  sixth-dispatch section records), `reviews: []`, `reviewDecision` empty,
  `mergeable: MERGEABLE`, `mergeStateStatus: BLOCKED`. The review-request
  read (`abox pr-review-requests`) shows team `workers` holding and no
  users — the empty `reviewDecision` is the team-hold shape, not "nobody
  asked". The reviewer ask and the merge stay the supervisor's path.
- Code re-measured at this head: `estimate_tokens` still exactly one copy
  (`crates/log-omen/src/agent.rs:73` "pub fn estimate_tokens(text: &str)
  -> usize {", bytes/4 via `text.len().div_ceil(4)`); `transition_finding`
  (`crates/log-omen/src/state.rs:280` "pub fn transition_finding(") still
  has no runtime caller anywhere in the workspace — every call site sits
  inside `state.rs`'s `mod tests` (opens at `state.rs:550` "mod tests {")
  plus the doc comment at `crates/log-omen/src/agent.rs:361` "No runtime
  call site exists yet"; `DECISIONS/D-0040.md:28` "with M4 passing it to
  `transition_finding` — concretely:" still assigns the call site to M4.
  #5 (M4) and #6 (M5) both still read OPEN from the API. `spawn_all`
  still resolves the real detector via `Config::provider_for`
  (`crates/log-omen/src/scheduler.rs:236` "let mut detector: Box<dyn
  Detector> = match config.provider_for(&source) {");
  `crates/log-omen/tests/detection_loop.rs` still carries its 5
  `#[tokio::test]` tests. The `issue-8` commits the consolidation item
  names (`7911429` / `97c4591`) exist in this clone but are not ancestors
  of this head — nothing to consolidate on this branch.
- Issues #4, #5, #6, #12, #16 all read OPEN from the API this tick. Issue
  #4's comment thread is empty; PR #23's thread carries only the seven
  prior ticks' comments (three re-verifications, the checks-failing
  disposition, three more re-verifications) — no new human verdict or
  directive.
- The checks-failing disposition (D-0041) remains fully delivered: CI
  `test` reads SUCCESS on the current head and no failure has recurred
  since the Correction section.
- This tick appends this section and one PR comment; no code changed, no
  decision allocated — re-verifying recorded deferrals against live state
  is not a new judgement call (the precedent the prior sections cite).

Still owed after this section, unchanged:

- PR #23 review and merge — supervisor verbs; the team `workers` review
  request stands and this push spends no review because none was filed.
- The broker `run-logs`/`run-view` numeric-validation defect (11-digit run
  IDs rejected) — operator/infra; until it is fixed no run's logs can be
  read from this box.
- #16 (tailer flake), #12 (inode-reuse skip), the M4 transition call
  site, and the `estimate_tokens` consolidation remain the recorded
  deferrals they are; none is issue-4 unit work.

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

## Re-verification (2027-01-02, eighth dispatch of `continue_branch:23`)

The dispatch was re-issued an eighth time with the same premise ("the ledger
still declares outstanding unit work at this head"). At HEAD `3d6b9fd`
(= `origin/issue-4`, fetched with `git fetch --prune origin` this tick; the
branch has not moved since the seventh-dispatch note committed and pushed)
the premise is again refuted — no unit work is outstanding on this branch,
and every owed-list item above remains a recorded deferral owned by another
unit, another ticket, or the operator:

- Branch: 15 ahead / 0 behind `origin/main` (`4275cc7`, merge-base = trunk
  head); no sync owed. (The seventh-dispatch section's "14 ahead" was the
  count at `b322f7e`, before this branch's own seventh-dispatch note
  `3d6b9fd`.)
- PR #23 read back from the API this tick: OPEN, head `3d6b9fd` (= local
  HEAD), CI `test` SUCCESS on this head (run `53310422731`, completed
  2027-01-02T14:27:18Z — superseding the `b322f7e` run `53307263731` the
  seventh-dispatch section records), `reviews: []`, `reviewDecision` empty,
  `mergeable: MERGEABLE`, `mergeStateStatus: BLOCKED`. The review-request
  read (`abox pr-review-requests`) shows team `workers` holding and no
  users — the empty `reviewDecision` is the team-hold shape, not "nobody
  asked". The reviewer ask and the merge stay the supervisor's path.
- Code re-measured at this head: `estimate_tokens` still exactly one copy
  (`crates/log-omen/src/agent.rs:73` "pub fn estimate_tokens(text: &str)
  -> usize {", bytes/4 via `text.len().div_ceil(4)`); `transition_finding`
  (`crates/log-omen/src/state.rs:280` "pub fn transition_finding(") still
  has no runtime caller anywhere in the workspace — every call site sits
  inside `state.rs`'s `mod tests` (opens at `state.rs:550` "mod tests {")
  plus the doc comment at `crates/log-omen/src/agent.rs:361` "No runtime
  call site exists yet"; `DECISIONS/D-0040.md:28` "with M4 passing it to
  `transition_finding` — concretely:" still assigns the call site to M4.
  #5 (M4) and #6 (M5) both still read OPEN from the API. `spawn_all` still
  resolves the real detector via `Config::provider_for`
  (`crates/log-omen/src/scheduler.rs:236` "let mut detector: Box<dyn
  Detector> = match config.provider_for(&source) {");
  `crates/log-omen/tests/detection_loop.rs` still carries its 5
  `#[tokio::test]` tests. The `issue-8` commits the consolidation item
  names (`7911429` / `97c4591`) exist in this clone but are not ancestors
  of this head — nothing to consolidate on this branch.
- Issues #4, #5, #6, #12, #16 all read OPEN from the API this tick. Issue
  #4's comment thread is empty (read via `gh issue view 4 --comments`);
  PR #23's thread could NOT be re-read this tick: the gh shim's `pr-view`
  does not carry comments and abox exposes no `pr-comments` verb (verb list
  measured this tick), so the thread's last-known state is the seven prior
  ticks' comments per the seventh-dispatch section. No new human verdict or
  directive is reachable on either thread from this box; if one was posted
  on PR #23 it is invisible to units here — worth noting for whoever
  monitors the thread from the web UI.
- The checks-failing disposition (D-0041) remains fully delivered: CI
  `test` reads SUCCESS on the current head and no failure has recurred
  since the Correction section.
- `make verify` re-measured green on `3d6b9fd` before this edit (fmt-check,
  clippy `-D warnings`, all test binaries ok) — the docs-only diff carries
  no risk to the gate, and the gate's verdict is recorded here at the
  pre-edit head so the push below moves only this page.
- This tick appends this section and one PR comment; no code changed, no
  decision allocated — re-verifying recorded deferrals against live state
  is not a new judgement call (the precedent the prior sections cite).

Still owed after this section, unchanged:

- PR #23 review and merge — supervisor verbs; the team `workers` review
  request stands and this push spends no review because none was filed.
- The broker `run-logs`/`run-view` numeric-validation defect (11-digit run
  IDs rejected) — operator/infra; until it is fixed no run's logs can be
  read from this box.
- The PR-comment-thread read gap measured above (no `pr-comments` verb on
  this box) — operator/infra; issue threads are readable via
  `issue-comments`, PR threads are not.
- #16 (tailer flake), #12 (inode-reuse skip), the M4 transition call
  site, and the `estimate_tokens` consolidation remain the recorded
  deferrals they are; none is issue-4 unit work.

## Re-verification (2027-01-02, ninth dispatch of `continue_branch:23`)

The dispatch was re-issued a ninth time with the same premise ("the ledger
still declares outstanding unit work at this head"). At HEAD `173549f`
(= `origin/issue-4`, fetched with `git fetch --prune origin` this tick; the
branch has not moved since the eighth-dispatch note committed and pushed)
the premise is again refuted — no unit work is outstanding on this branch,
and every owed-list item above remains a recorded deferral owned by another
unit, another ticket, or the operator:

- Branch: 16 ahead / 0 behind `origin/main` (`4275cc7`, merge-base = trunk
  head); no sync owed. (The eighth-dispatch section's "15 ahead" was the
  count at `3d6b9fd`, before this branch's own eighth-dispatch note
  `173549f`.)
- PR #23 read back from the API this tick: OPEN, head `173549f` (= local
  HEAD), CI `test` SUCCESS on this head (run `53313749063`, completed
  2027-01-02T14:56:14Z — superseding the `3d6b9fd` run `53310422731` the
  eighth-dispatch section records), `reviews: []`, `reviewDecision` empty,
  `mergeable: MERGEABLE`, `mergeStateStatus: BLOCKED`. The review-request
  read (`abox pr-review-requests`) shows team `workers` holding and no
  users — the empty `reviewDecision` is the team-hold shape, not "nobody
  asked". The reviewer ask and the merge stay the supervisor's path.
- Code re-measured at this head: `estimate_tokens` still exactly one copy
  (`crates/log-omen/src/agent.rs:73` "pub fn estimate_tokens(text: &str)
  -> usize {", bytes/4); `transition_finding`
  (`crates/log-omen/src/state.rs:280` "pub fn transition_finding(") still
  has no runtime caller anywhere in the workspace — every call site sits
  inside `state.rs`'s `mod tests` (opens at `state.rs:550` "mod tests {";
  call sites `state.rs:666`..`state.rs:739`) plus the doc comment at
  `crates/log-omen/src/agent.rs:361` "No runtime call site exists yet";
  `DECISIONS/D-0040.md:28` "with M4 passing it to `transition_finding` —
  concretely:" still assigns the call site to M4. #5 (M4) and #6 (M5) both
  still read OPEN from the API. `spawn_all` still resolves the real
  detector via `Config::provider_for`
  (`crates/log-omen/src/scheduler.rs:236` "let mut detector: Box<dyn
  Detector> = match config.provider_for(&source) {");
  `crates/log-omen/tests/detection_loop.rs` still carries its 5
  `#[tokio::test]` tests. The `issue-8` commits the consolidation item
  names (`7911429` / `97c4591`) exist in this clone but `git merge-base
  --is-ancestor` answers false for both at this head, and this branch's
  `llm/` carries no token estimation — nothing to consolidate here.
- Issues #4, #5, #6, #12, #16 all read OPEN from the API this tick. Issue
  #4's comment thread is empty (read via `gh issue view 4 --comments`);
  PR #23's thread still cannot be re-read from this box: the abox verb
  list (re-measured this tick) carries `issue-comments` but no PR-comment
  read verb — the gap the eighth-dispatch section records stands. No new
  human verdict or directive is reachable on either thread from here.
- The checks-failing disposition (D-0041) remains fully delivered: CI
  `test` reads SUCCESS on the current head and no failure has recurred
  since the Correction section.
- The broker `run-view` numeric-validation defect re-measured this tick:
  the 11-digit run ID of the current head's own green run (`53313749063`)
  is still rejected with "argument 'id' must be a number" — the owed item
  stands, latent only because no failing run's logs are owed right now.
- `make verify` re-measured green on `173549f` before this edit (rc=0:
  fmt-check, clippy `-D warnings`, all test binaries ok — 94 lib + 5
  detection-loop + the orchestrator/telegram suites, 0 failed). The
  docs-only diff carries no risk to the gate, and the gate's verdict is
  recorded here at the pre-edit head so the push below moves only this
  page.
- This tick appends this section and one PR comment; no code changed, no
  decision allocated — re-verifying recorded deferrals against live state
  is not a new judgement call (the precedent the prior sections cite).

Still owed after this section, unchanged:

- PR #23 review and merge — supervisor verbs; the team `workers` review
  request stands and this push spends no review because none was filed.
- The broker `run-logs`/`run-view` numeric-validation defect (11-digit run
  IDs rejected) — operator/infra; until it is fixed no run's logs can be
  read from this box.
- The PR-comment-thread read gap (no PR-comment read verb on this box) —
  operator/infra; issue threads are readable via `issue-comments`, PR
  threads are not.
- #16 (tailer flake), #12 (inode-reuse skip), the M4 transition call
  site, and the `estimate_tokens` consolidation remain the recorded
  deferrals they are; none is issue-4 unit work.

## Re-verification (2027-01-02, tenth dispatch of `continue_branch:23`)

The dispatch was re-issued a tenth time with the same premise ("the ledger
still declares outstanding unit work at this head"). At HEAD `8f9034c`
(= `origin/issue-4`, fetched with `git fetch --prune origin` this tick; the
branch has not moved since the ninth-dispatch note committed and pushed) the
premise is again refuted — no unit work is outstanding on this branch, and
every owed-list item above remains a recorded deferral owned by another
unit, another ticket, or the operator:

- Branch: 17 ahead / 0 behind `origin/main` (`4275cc7`, merge-base = trunk
  head); no sync owed. (The ninth-dispatch section's "16 ahead" was the
  count at `173549f`, before this branch's own ninth-dispatch note
  `8f9034c`.)
- PR #23 read back from the API this tick: OPEN, head `8f9034c` (= local
  HEAD), CI `test` SUCCESS on this head (run `53317225966`, completed
  2027-01-02T15:25:48Z — superseding the `173549f` run the ninth-dispatch
  section records), `reviews: []`, `reviewDecision` empty,
  `mergeable: MERGEABLE`, `mergeStateStatus: BLOCKED`. The review-request
  read (`abox pr-review-requests`) shows team `workers` holding and no
  users — the empty `reviewDecision` is the team-hold shape, not "nobody
  asked". The reviewer ask and the merge stay the supervisor's path.
- Code re-measured at this head: `estimate_tokens` still exactly one copy
  (`crates/log-omen/src/agent.rs:73` "pub fn estimate_tokens(text: &str)
  -> usize {", bytes/4); `transition_finding`
  (`crates/log-omen/src/state.rs:280` "pub fn transition_finding(") still
  has no runtime caller anywhere in the workspace — every call site sits
  inside `state.rs`'s `mod tests` (opens at `state.rs:550` "mod tests {";
  call sites `state.rs:666`..`state.rs:739`) plus the doc comment at
  `crates/log-omen/src/agent.rs:361` "No runtime call site exists yet";
  `DECISIONS/D-0040.md:28` "with M4 passing it to `transition_finding` —
  concretely:" still assigns the call site to M4. #5 (M4) and #6 (M5) both
  still read OPEN from the API. `spawn_all` still resolves the real
  detector via `Config::provider_for`
  (`crates/log-omen/src/scheduler.rs:236` "let mut detector: Box<dyn
  Detector> = match config.provider_for(&source) {");
  `crates/log-omen/tests/detection_loop.rs` still carries its 5
  `#[tokio::test]` tests. The `issue-8` commits the consolidation item
  names (`7911429` / `97c4591`) exist in this clone but `git merge-base
  --is-ancestor` answers rc=1 for both at this head, and this branch's
  `llm/` (mod.rs, openai.rs) carries no token estimation — nothing to
  consolidate here.
- Issues #4, #5, #6, #12, #16 all read OPEN from the API this tick. Issue
  #4's comment thread is empty (`abox issue-comments` returns
  `{"comments":[]}`); PR #23's thread still cannot be re-read from this
  box: the abox verb list (re-measured this tick) carries `issue-comments`
  but no PR-comment read verb — the gap the eighth-dispatch section
  records stands. No new human verdict or directive is reachable on either
  thread from here.
- The checks-failing disposition (D-0041) remains fully delivered: CI
  `test` reads SUCCESS on the current head and no failure has recurred
  since the Correction section.
- The broker `run-view` numeric-validation defect re-measured this tick:
  the 11-digit run ID of the current head's own green run (`53317225966`)
  is still rejected with "argument 'id' must be a number" (audit
  `c30f2a69a505`) — the owed item stands, latent only because no failing
  run's logs are owed right now.
- `make verify` re-measured green on `8f9034c` before this edit (rc=0:
  fmt-check, clippy `-D warnings`, all test binaries ok — 106 passed / 0
  failed across the 7 suites). The docs-only diff carries no risk to the
  gate, and the gate's verdict is recorded here at the pre-edit head so
  the push below moves only this page.
- This tick appends this section and one PR comment; no code changed, no
  decision allocated — re-verifying recorded deferrals against live state
  is not a new judgement call (the precedent the prior sections cite).

Still owed after this section, unchanged:

- PR #23 review and merge — supervisor verbs; the team `workers` review
  request stands and this push spends no review because none was filed.
- The broker `run-logs`/`run-view` numeric-validation defect (11-digit run
  IDs rejected) — operator/infra; until it is fixed no run's logs can be
  read from this box.
- The PR-comment-thread read gap (no PR-comment read verb on this box) —
  operator/infra; issue threads are readable via `issue-comments`, PR
  threads are not.
- #16 (tailer flake), #12 (inode-reuse skip), the M4 transition call
  site, and the `estimate_tokens` consolidation remain the recorded
  deferrals they are; none is issue-4 unit work.

## Re-verification (2027-01-02, eleventh dispatch of `continue_branch:23`)

The dispatch was re-issued an eleventh time with the same premise ("the ledger
still declares outstanding unit work at this head"). At HEAD `788eeb7`
(= `origin/issue-4`, fetched with `git fetch --prune origin` this tick; the
branch has not moved since the tenth-dispatch note committed and pushed) the
premise is again refuted — no unit work is outstanding on this branch, and
every owed-list item above remains a recorded deferral owned by another unit,
another ticket, or the operator:

- Branch: 18 ahead / 0 behind `origin/main` (`4275cc7`, merge-base = trunk
  head); no sync owed. (The tenth-dispatch section's "17 ahead" was the
  count at `8f9034c`, before this branch's own tenth-dispatch note
  `788eeb7`.)
- PR #23 read back from the API this tick: OPEN, head `788eeb7` (= local
  HEAD), CI `test` SUCCESS on this head (run `53320647581`, completed
  2027-01-02T15:55:03Z — superseding the `8f9034c` run `53317225966` the
  tenth-dispatch section records), `reviews: []`, `reviewDecision` empty,
  `mergeable: MERGEABLE`, `mergeStateStatus: BLOCKED`. The review-request
  read (`abox pr-review-requests`) shows team `workers` holding and no
  users — the empty `reviewDecision` is the team-hold shape, not "nobody
  asked". The reviewer ask and the merge stay the supervisor's path.
- Code re-measured at this head: `estimate_tokens` still exactly one copy
  (`crates/log-omen/src/agent.rs:73` "pub fn estimate_tokens(text: &str)
  -> usize {", bytes/4); `transition_finding`
  (`crates/log-omen/src/state.rs:280` "pub fn transition_finding(") still
  has no runtime caller anywhere in the workspace — every call site sits
  inside `state.rs`'s `mod tests` (opens at `state.rs:550` "mod tests {";
  call sites `state.rs:666`..`state.rs:739`) plus the doc comment at
  `crates/log-omen/src/agent.rs:361` "No runtime call site exists yet";
  `DECISIONS/D-0040.md:28` "with M4 passing it to `transition_finding` —
  concretely:" still assigns the call site to M4. #5 (M4) and #6 (M5) both
  still read OPEN from the API. `spawn_all` still resolves the real
  detector via `Config::provider_for`
  (`crates/log-omen/src/scheduler.rs:236` "let mut detector: Box<dyn
  Detector> = match config.provider_for(&source) {");
  `crates/log-omen/tests/detection_loop.rs` still carries its 5
  `#[tokio::test]` tests. The `issue-8` commits the consolidation item
  names (`7911429` / `97c4591`) exist in this clone but `git merge-base
  --is-ancestor` answers rc=1 for both at this head, and this branch's
  `llm/` (mod.rs, openai.rs) carries no token estimation — nothing to
  consolidate here.
- Issues #4, #5, #6, #12, #16 all read OPEN from the API this tick. Issue
  #4's comment thread is empty (`abox issue-comments` returns
  `{"comments":[]}`). PR #23's thread IS readable from this box, contrary
  to the "read gap" the eighth- through tenth-dispatch sections record:
  `abox issue-comments --repo vicowa-botworks/log-omen --number 23`
  returns it (a PR is an issue in the REST sense; measured this tick —
  the verb list carries no `pr-comments` verb, but `issue-comments`
  covers PR numbers). Read in full: 11 comments, every one authored by
  `agentXBotWorks` — the prior ten dispatches' re-verification posts plus
  the checks-failing disposition — and no human verdict or directive on
  the thread. The superseded sections' substantive conclusion (no new
  human verdict reachable) holds; their mechanism claim (thread
  unreadable) does not.
- The checks-failing disposition (D-0041) remains fully delivered: CI
  `test` reads SUCCESS on the current head and no failure has recurred
  since the Correction section.
- The broker `run-view` numeric-validation defect re-measured this tick:
  the 11-digit run ID of the current head's own green run (`53320647581`)
  is still rejected with "argument 'id' must be a number" (audit
  `c59a7aff1731`) — the owed item stands, latent only because no failing
  run's logs are owed right now.
- `make verify` re-measured green on `788eeb7` before this edit (rc=0:
  fmt-check, clippy `-D warnings`, 106 passed / 0 failed across the 7
  suites). The docs-only diff carries no risk to the gate, and the gate's
  verdict is recorded here at the pre-edit head so the push below moves
  only this page.
- This tick appends this section, the dated status note at the page top,
  and one PR comment; no code changed, no decision allocated —
  re-verifying recorded deferrals against live state is not a new
  judgement call (the precedent the prior sections cite).

Still owed after this section:

- PR #23 review and merge — supervisor verbs; the team `workers` review
  request stands and this push spends no review because none was filed.
- The broker `run-logs`/`run-view` numeric-validation defect (11-digit run
  IDs rejected) — operator/infra; until it is fixed no run's logs can be
  read from this box.
- #16 (tailer flake), #12 (inode-reuse skip), the M4 transition call
  site, and the `estimate_tokens` consolidation remain the recorded
  deferrals they are; none is issue-4 unit work.

(The "PR-comment-thread read gap" item the eighth- through tenth-dispatch
sections listed is retired by this tick's measurement: `abox
issue-comments` reads PR #23's thread — see the section above.)

## Re-verification (2027-01-02, twelfth dispatch of `continue_branch:23`)

The dispatch was re-issued a twelfth time with the same premise ("the ledger
still declares outstanding unit work at this head"). At HEAD `d31521f`
(= `origin/issue-4`, fetched with `git fetch --prune origin` this tick; the
branch has not moved since the eleventh-dispatch note committed and pushed)
the premise is again refuted — no unit work is outstanding on this branch,
and every owed-list item above remains a recorded deferral owned by another
unit, another ticket, or the operator:

- Branch: 19 ahead / 0 behind `origin/main` (`4275cc7`, merge-base = trunk
  head); no sync owed. (The eleventh-dispatch section's "18 ahead" was the
  count at `788eeb7`, before this branch's own eleventh-dispatch note
  `d31521f`.)
- PR #23 read back from the API this tick: OPEN, head `d31521f` (= local
  HEAD), CI `test` SUCCESS on this head (run `53324520591`, completed
  2027-01-02T16:27:04Z — superseding the `788eeb7` run `53320647581` the
  eleventh-dispatch section records), `reviews: []`, `reviewDecision` empty,
  `mergeable: MERGEABLE`, `mergeStateStatus: BLOCKED`. The review-request
  read (`abox pr-review-requests`) shows team `workers` holding and no
  users — the empty `reviewDecision` is the team-hold shape, not "nobody
  asked". The reviewer ask and the merge stay the supervisor's path.
- Code re-measured at this head: `estimate_tokens` still exactly one copy
  (`crates/log-omen/src/agent.rs:73` "pub fn estimate_tokens(text: &str)
  -> usize {", bytes/4); `transition_finding`
  (`crates/log-omen/src/state.rs:280` "pub fn transition_finding(") still
  has no runtime caller anywhere in the workspace — every call site sits
  inside `state.rs`'s `mod tests` (opens at `state.rs:550` "mod tests {";
  call sites `state.rs:666`..`state.rs:739`) plus the doc comment at
  `crates/log-omen/src/agent.rs:361` "No runtime call site exists yet";
  `DECISIONS/D-0040.md:28` "with M4 passing it to `transition_finding` —
  concretely:" still assigns the call site to M4. #5 (M4) and #6 (M5) both
  still read OPEN from the API. `spawn_all` still resolves the real
  detector via `Config::provider_for`
  (`crates/log-omen/src/scheduler.rs:236` "let mut detector: Box<dyn
  Detector> = match config.provider_for(&source) {");
  `crates/log-omen/tests/detection_loop.rs` still carries its 5
  `#[tokio::test]` tests. The `issue-8` commits the consolidation item
  names (`7911429` / `97c4591`) exist in this clone but `git merge-base
  --is-ancestor` answers rc=1 for both at this head, and this branch's
  `llm/` carries no token estimation — nothing to consolidate here.
- Issues #4, #5, #6, #12, #16 all read OPEN from the API this tick. Issue
  #4's comment thread is empty (`abox issue-comments` returns zero
  comments). PR #23's thread is readable (the eleventh-dispatch
  measurement stands): 12 comments, every one authored by
  `agentXBotWorks` — the eleven prior dispatches' posts plus the
  checks-failing disposition — and no human verdict or directive on
  either thread.
- The checks-failing disposition (D-0041) remains fully delivered: CI
  `test` reads SUCCESS on the current head and no failure has recurred
  since the Correction section.
- The broker `run-view` numeric-validation defect re-measured this tick:
  the 11-digit run ID of the current head's own green run (`53324520591`)
  is still rejected with "argument 'id' must be a number" (audit
  `42f56ae32aa3`) — the owed item stands, latent only because no failing
  run's logs are owed right now.
- `make verify` re-measured green on `d31521f` before this edit (rc=0:
  fmt-check, clippy `-D warnings`, 106 passed / 0 failed across the 7
  suites). The docs-only diff carries no risk to the gate, and the gate's
  verdict is recorded here at the pre-edit head so the push below moves
  only this page.
- This tick appends this section, the dated status note at the page top,
  and one PR comment; no code changed, no decision allocated —
  re-verifying recorded deferrals against live state is not a new
  judgement call (the precedent the prior sections cite).

Still owed after this section, unchanged:

- PR #23 review and merge — supervisor verbs; the team `workers` review
  request stands and this push spends no review because none was filed.
- The broker `run-logs`/`run-view` numeric-validation defect (11-digit run
  IDs rejected) — operator/infra; until it is fixed no run's logs can be
  read from this box.
- #16 (tailer flake), #12 (inode-reuse skip), the M4 transition call
  site, and the `estimate_tokens` consolidation remain the recorded
  deferrals they are; none is issue-4 unit work.

Loop observation (for the supervisor): this is the twelfth consecutive
`continue_branch:23` dispatch whose premise this tick refutes by
measurement. Every item under "What is still owed" measures as owned
elsewhere — supervisor (review/merge), operator (broker defects), or
another ticket (#12, #16, M4 #5, M5 #6, the cross-branch
`estimate_tokens` consolidation). No unit work remains reachable from this
branch; further re-dispatch of this unit has nothing to finish, and the
decision whether to stop dispatching it is not a unit's to make.
