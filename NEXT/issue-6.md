# issue-6 — unclaimed:6 tick: M5's producer side ships (D-0033, PR pending)

## What this tick shipped (this round)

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

## What is still owed

- The settings UI half of #6 — token/chat fields and the send-test button
  in lo-settings — is issue #5's scope (the lo-settings component does not
  exist yet; PR #14's branch carries the start). This tick deliberately did
  not build it; #6's endpoint is reachable and proven, the button is the
  missing UI.
- The runtime callers of `transition_finding` — #4's detection loop and
  #5's status-change producers — are unimplemented scope on their own
  issues. AlertHook is the mechanism they will drive; until they exist, no
  production transition fires routing. This is the same mechanism/producer
  split PR #15 drew for `route` itself.
- The exit criterion's live half — a critical fixture finding arriving in
  the actual test chat — stays the operator's smoke step, per the ticket's
  own pattern (tests never touch the real network; the mocked-API proof is
  the CI-verifiable half).
- Re-review after push: approvals do not survive a new head in this repo;
  the read-back after push decides whether a re-review is owed. Requesting
  it is not a unit verb.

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