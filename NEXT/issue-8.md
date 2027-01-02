# issue-8

M7 hardening. Tick 1 (2027-01-02, unit `unclaimed:8`) shipped the egress
redaction boundary; tick 2 (2027-01-02, unit `continue_branch:18`) shipped
the token-budget enforcement and the PR #11 collision resolution. All on
branch `issue-8`, PR #18.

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
- Scope item 2's outage buffer now has a concrete home but no call site:
  the M3 slice (PR #11, merged `eb3ef56`) landed `SourceAgent::analyze_batch`
  — the provider call the buffer was owed around — but `main.rs` does not
  wire the agent into the runtime loop yet. Buffer it when the runtime wires
  the agent; do not build it unused.
- Collision with PR #11 (M3 slice, D-0013) — RESOLVED by D-0032 (merge
  `62b6de3`). Both branches had independently added a `redact: Option<bool>`
  field to `ProviderConfig`; this branch was the second merger, so the
  resolution shipped here. Both redaction paths survive as two layers (the
  ledger's "harmless double pass" — `redact_secrets` is idempotent on its
  own output): their M3 `agent.rs` slice taken whole, this branch's D-0029
  field doc and D-0031 default constant win the `config.rs` hunks, their
  `redact == None` assertion merges in. The client boundary stays the
  authoritative last gate. D-0013's agent-side pass is now redundant with
  the boundary; removing it means editing issue-4's code and tests — leave
  to a dedicated unit, not required for any PR to land.
- Two `estimate_tokens` now exist: `llm::estimate_tokens` (D-0031,
  chars/4) and `agent::estimate_tokens` (M3 slice, bytes/4). Same idea,
  near-identical, both crude by design (D-0003 dependency discipline).
  Consolidate into one when the runtime wires the agent; do not let a third
  copy appear.
- The M3 batcher's single-line exception ("a surviving line is signal" —
  one line over budget forms its own batch) meets D-0031's boundary, which
  refuses any over-budget batch and never truncates. Post-merge, an
  oversized single line (≳16 KB raw) reaches `chat()` and the call is
  refused — the boundary wins as the last gate. That is a policy tension,
  not a bug in either side: the batcher preserves evidence, the boundary
  caps spend. Reconciling them (boundary admits single-line batches under a
  hard cap, or the batcher drops oversized lines with a finding) is a
  decision for the unit that wires the runtime; until then the boundary's
  refusal is the measured behaviour.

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