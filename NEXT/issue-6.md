# issue-6 — continue_branch:19 tick: PR #19 open at this head, CI green; the owed read-back is discharged

## What the unclaimed:6 tick shipped (this round, kept verbatim)

- Measured PR #15 (merged ce8101b) against every requirement of #6 before
  touching code — its `Part of #6` phrase is a refused delivery claim, so
  the claim was read as "read the PR and measure", not "delivered". Found:
  routing rule, cooldown+claim, sink, config, test endpoint, and unit tests
  are real on main (all pinned — three mutant probes went red at exactly
  the pinned behaviour: threshold `>=`→`>`, cooldown gate removed,
  release-on-failure disabled). Missing: the producer — zero `FindingHook`
  implementations exist, so no lifecycle transition ever routes.
- D-0033 — AlertHook: the `FindingHook` implementation that clones the
  finding and spawns `route()` onto the current runtime (guarded: no
  runtime means log-and-drop, never a panic), built from `Arc<State>` +
  `Config::telegram_sink`'s sink + `telegram.min_severity`, handed
  explicitly to `transition_finding`. New file
  crates/log-omen/src/alert/hook.rs; seam, mechanism, and sink untouched.
- crates/log-omen/tests/alert_routing.rs — the ticket's integration proof:
  a real transition through the real store pages the exact alert text to a
  mocked Bot API exactly once; the finding's next transition is suppressed
  by the durable cooldown; a below-threshold finding never pages.
- `make verify` exit 0 on the committed tree: 98 tests green (96 baseline +
  2 new), zero warnings under clippy `-D warnings`.

## What continue_branch:19 measured (this round)

- The post-push read-back the unclaimed:6 page owed (its owed item 4) —
  PR #19 at head `85cbcca` (= pushed head, `origin/issue-6`, local HEAD):
  OPEN, MERGEABLE, mergeStateStatus BLOCKED, reviewDecision empty, reviews
  `[]`. No review exists at all, so the push spent no approval and there
  is nothing to answer. CI `test` is SUCCESS on `85cbcca` (run 53263231881,
  completed 2027-01-02T06:59:01Z). Requesting a reviewer is not a unit
  verb — the supervisor's poke path owns it.
- No comments on issue #6 or PR #19 (`abox issue-comments`, both empty):
  no verdict, no question, no thread left unread.
- The scope claims behind this branch's deferrals were re-measured against
  live state, not recalled:
  - `lo-settings` exists nowhere: origin/main and origin/issue-5 both
    carry only doc mentions (DECISIONS/D-0025.md, PLAN.md), their UI file
    lists are identical, and PR #14's own body lists "the settings form
    UI" as owed. The unclaimed:6 parenthetical "PR #14's branch carries
    its start" is corrected here — measured 2027-01-02, it carries no
    start.
  - Issue #6's own body declares "Depends on: #5 (M4 UI/settings) and #4
    (M3 finding lifecycle)" — the settings-UI deferral rests on the
    ticket's own dependency line, not only on the tick's judgment.
  - The runtime callers stay #4's scope: `git grep SourceAgent|analyze_batch
    origin/main -- crates/log-omen/src/main.rs` matches nothing — PR #11
    (merged eb3ef56) landed the M3 agent without its runtime wiring.
- No unit work remains owed at this head: the previous page's owed items
  1–3 are other issues' or the operator's scope (carried below, unchanged),
  item 4 is discharged above. The old title's "PR pending" is superseded:
  PR #19 is open, updated at this head, CI green. No code changed this
  round; docs only.

## What is still owed (scope calls carried forward, unchanged)

- The settings UI half of #6 — token/chat fields and the send-test button
  in lo-settings — is issue #5's scope (the lo-settings component does not
  exist yet; PR #14's branch carries the start [corrected 2027-01-02 —
  measured: it carries no start; see the measurements section above]).
  This branch deliberately did not build it; #6's endpoint is reachable
  and proven, the button is the missing UI, and building the component
  here would build #5's scope on an unmerged base.
- The runtime callers of `transition_finding` — #4's detection loop and
  #5's status-change producers — are unimplemented scope on their own
  issues. AlertHook is the mechanism they will drive; until they exist, no
  production transition fires routing. This is the same mechanism/producer
  split PR #15 drew for `route` itself.
- The exit criterion's live half — a critical fixture finding arriving in
  the actual test chat — stays the operator's smoke step, per the ticket's
  own pattern (tests never touch the real network; the mocked-API proof is
  the CI-verifiable half).
- Re-review after push — discharged 2027-01-02 by continue_branch:19: the
  read-back above shows no approval existed to spend (reviews `[]`), CI
  SUCCESS, MERGEABLE, and nothing to answer. If a review is ever filed and
  a new head then lands, the same read-back applies again — approvals do
  not survive a new head in this repo.

## Constraints a stranger would break

- AlertHook spawns; it never blocks. Do not add `block_on` (panics inside a
  runtime) or make `FindingHook` async (rewrites D-0017's merged API while
  #4 is being written against it) — the guard-and-spawn shape is the
  decision, not an oversight.
- tests/alert_routing.rs asserts exact hit counts through mockito's
  `matched()` (default expectation: exactly 1). A second `sendMessage`
  breaks the assertion; that is the cooldown proof, keep it.
- `State::alert_claimed` is `#[cfg(test)]` — integration targets cannot
  see it. The "never claims" half of the below-threshold proof lives in
  the router's unit test, not in alert_routing.rs.
- Do not re-declare #6 satisfied without re-measuring: the `Part of`
  phrase on a merged PR is a refused claim, and the measurement that
  found the gap is this page's first section.