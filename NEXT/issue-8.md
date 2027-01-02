# issue-8

M7 hardening tick 1 (2027-01-02, unit `unclaimed:8`, branch `issue-8`).

## What this branch shipped

- D-0029 — the egress redaction boundary, issue #8 scope item 1. `redact_secrets`
  shipped in M0 and was wired to nothing; the boundary now lives inside
  `OpenAiClient::chat`, the one point every prompt passes through, so no caller
  can skip it. Policy: the `redact` knob absent means redact on every provider
  (a forgotten field is not a leak); `true` forces it; `false` is a loopback-only
  opt-out — refused at config load for a remote provider (`Config::validate` in
  `Config::load`), coerced to redact if one reaches the client anyway. An
  unparseable `base_url` locks to remote (redact).
- Wire proof `crates/log-omen/tests/redaction.rs`: mockito exact-body matching
  against a loopback provider — absent redacts even on loopback, `redact = false`
  keeps, refused config never reaches the wire. Unit matrix covers the remote
  half (CI cannot serve a non-loopback endpoint; the entry says so).

## What is still owed

- Issue #8 scope items 2–6, none started: limits (per-agent token budgets —
  `max_batch_tokens` is still an unenforced field on main; buffer+alert-once on
  provider outage; the journalctl array audit), the self-target rule, the systemd
  unit, the install script, the README front-door pass. The exit criterion (clean
  VM install) is far from met; this PR is `Refs #8`, partial.
- Collision with PR #11 (M3 slice, D-0013): that branch wires redaction
  agent-side with the same absent-means-redact policy, so after both land the
  agent-side pass is redundant rather than contradictory — D-0029's Collision
  note records it. Whoever merges second resolves a mechanical conflict in
  `agent.rs`/`config.rs`; if #11 merges first, its `build_user_prompt` redaction
  can stay (harmless double pass) or be dropped in favour of the client boundary.
- Scope item 2's outage buffer has no home on main: the runtime path still runs
  `StubDetector` — no provider call exists to buffer around. It belongs to the
  detection loop (M3 slice). Do not build an unused buffer component on main;
  that is the exact failure D-0029 just cleaned up.

## Constraints a stranger would break

- Do not move the redaction pass back to callers or to `agent.rs` only: the
  boundary is inside `chat()` precisely because caller-side discipline failed
  silently for a whole milestone (D-0029's Why). Any future egress path (new
  sink, new client) must pass through a boundary, not remember the rule.
- `redact = false` on a remote provider must stay a load-time refusal. Silently
  honouring it, or silently upgrading it, both make the product disagree with
  the operator's config about what leaves the box.
- The wire tests match the exact request body. Do not relax them to substring
  or regex matchers that would let a surviving secret pass — exactness is what
  makes absence structural.