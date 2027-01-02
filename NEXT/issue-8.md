# issue-8

M7 hardening. Tick 1 (2027-01-02, unit `unclaimed:8`) shipped the egress
redaction boundary; tick 2 (2027-01-02, unit `continue_branch:18`) shipped
the token-budget enforcement. Both are on branch `issue-8`, PR #18.

## What this branch shipped

- D-0029 (tick 1) — the egress redaction boundary, issue #8 scope item 1.
  `redact_secrets` shipped in M0 and was wired to nothing; the boundary now
  lives inside `OpenAiClient::chat`, the one point every prompt passes
  through, so no caller can skip it. Policy: the `redact` knob absent means
  redact on every provider (a forgotten field is not a leak); `true` forces
  it; `false` is a loopback-only opt-out — refused at config load for a
  remote provider (`Config::validate` in `Config::load`), coerced to redact
  if one reaches the client anyway. An unparseable `base_url` locks to
  remote (redact).
- Wire proof `crates/log-omen/tests/redaction.rs`: mockito exact-body
  matching against a loopback provider — absent redacts even on loopback,
  `redact = false` keeps, refused config never reaches the wire. Unit matrix
  covers the remote half (CI cannot serve a non-loopback endpoint; the entry
  says so).
- D-0031 (tick 2) — the per-provider token budget, issue #8 scope item 2's
  first half. `max_batch_tokens` shipped in M0 wired to nothing; the
  boundary now bites in the same `OpenAiClient::chat`: the redacted batch is
  estimated (chars-over-four, no new dependency) and refused with an error
  before any HTTP when over the budget — never truncated, because dropping
  lines to fit is how a filter hides an incident (D-0006's lesson). An
  omitted budget decodes to `DEFAULT_MAX_BATCH_TOKENS` (4096), never to
  unlimited. The refusal counts tokens and never echoes batch content
  (D-0005). Tests: estimator, omitted-budget reaches the wire stage,
  over-budget refused without content, explicit budget admits what fits.
- Journalctl array audit (scope item 2's third half): clean. The tree's one
  process spawn (`source/journald.rs` `poll`) runs the fixed `journalctl`
  binary with argv built element-wise — config values pass as single argv
  elements, no shell string anywhere; `main.rs`'s `process::exit` is an exit
  code, not a spawn. The existing `argv_is_built_as_fixed_array` test pins
  it. Evidence lives in D-0031's Why and PR #18's tick-2 comment.

## What is still owed

- Issue #8 scope items 3–6, none started: the self-target rule (findings
  implicating log-omen's own files flagged, not auto-acted — needs a
  `Finding` marker through `into_finding`, the store schema and the web
  surface), the systemd SYSTEM unit (PLAN.md §6: dedicated user, groups
  `systemd-journal` + `adm`, empty `CapabilityBoundingSet`,
  `ProtectSystem=strict`, write only to `/var/lib/log-omen`), the install
  script (user, dirs, unit, firewall note for the web bind), the README
  front-door pass (install, first-run source discovery, UI tour, alert
  trust via test-send, dev mode). The exit criterion (clean VM install) is
  far from met; PR #18 is `Refs #8`, partial.
- Scope item 2's outage buffer has no home on main: the runtime path still
  runs `StubDetector` — no provider call exists to buffer around. It belongs
  to the detection loop (M3 slice). Do not build an unused buffer component
  on main; that is the exact failure D-0029 cleaned up.
- Collision with PR #11 (M3 slice, D-0013): that branch wires redaction
  agent-side with the same absent-means-redact policy, so after both land the
  agent-side pass is redundant rather than contradictory — D-0029's Collision
  note records it. Whoever merges second resolves a mechanical conflict in
  `agent.rs`/`config.rs`; if #11 merges first, its `build_user_prompt`
  redaction can stay (harmless double pass) or be dropped in favour of the
  client boundary.

## Constraints a stranger would break

- Do not move the redaction pass back to callers or to `agent.rs` only: the
  boundary is inside `chat()` precisely because caller-side discipline failed
  silently for a whole milestone (D-0029's Why). Any future egress path (new
  sink, new client) must pass through a boundary, not remember the rule.
- `redact = false` on a remote provider must stay a load-time refusal.
  Silently honouring it, or silently upgrading it, both make the product
  disagree with the operator's config about what leaves the box.
- The wire tests match the exact request body. Do not relax them to substring
  or regex matchers that would let a surviving secret pass — exactness is what
  makes absence structural.
- The token budget stays in `chat()` (D-0031): refused, not truncated, and
  an omitted budget decodes to the default — never to unlimited, never to
  caller-side discipline. A future batcher (M3) splits batches; it does not
  get to wave a refused one through.
- The journalctl spawn stays argv-array: a fixed binary, values as single
  elements, no shell string. If a future source shells out, it inherits the
  same rule (PLAN.md §3).