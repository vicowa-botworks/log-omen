# issue-8

M7 hardening. Tick 1 (2027-01-02, unit `unclaimed:8`) shipped the egress
redaction boundary; tick 2 (2027-01-02, unit `continue_branch:18`) shipped
the token-budget enforcement and the PR #11 collision resolution; tick 3
(2027-01-02, same unit continued) shipped scope items 3–6: the self-target
rule, the systemd unit, the install script, and the README pass. All on
branch `issue-8`, PR #18. **Issue #8 scope items 1–6 now all carry landed
code on this branch.**

Tick 4 (2027-01-02, unit `continue_branch:18`) was a verification round:
no code changed. The owed list below was re-verified item by item against
the live tree and the API, every deferral still holds, and the unit file
gained one offline measurement — see the tick-4 section.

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
- D-0035 (tick 3) — the self-target rule, scope item 3. A finding whose
  summary, recommended action or evidence references log-omen's own
  footprint (`SELF_FOOTPRINT` in `detect.rs`: state/config dirs, unit,
  binary, process tag) is flagged, never auto-acted. The marker rides the
  `Finding` row end to end: computed in `into_finding`, stored (schema
  column + migration, tested against a legacy database), surfaced by the
  alert router (marker line in the alert text) and the UI (badge on
  `lo-finding-card`). Matching is substring, case-sensitive — an honest
  limit recorded in D-0035: prose paraphrases match nothing, raw evidence
  lines carry the process tag or a footprint path and are caught.
- D-0036 (tick 3) — the systemd SYSTEM unit, scope item 4:
  `packaging/systemd/log-omen.service`. Dedicated `log-omen` user,
  `SupplementaryGroups=systemd-journal adm`, empty `CapabilityBoundingSet`,
  `ProtectSystem=strict` with `ReadWritePaths=/var/lib/log-omen` the one
  writable path, `StateDirectory`/`ConfigurationDirectory`,
  `Restart=on-failure`, `NoNewPrivileges`, `PrivateTmp`. The binary's
  default config path is the user's home, so `ExecStart` passes
  `--config /etc/log-omen/config.toml` explicitly. Hardening beyond the
  ticket is deliberately absent (D-0036's Why): this box cannot boot the
  unit, and an unverifiable directive that breaks egress or a legitimate
  file source is worse than none.
- D-0037 (tick 3) — the install script, scope item 5: `install.sh`.
  Verify-then-start contract: binary resolution (`--binary` hatch, else
  cargo release, else refusal — no downloads), user + group grants, state
  and config dirs, starter config 0600 only when none exists, binary +
  unit install, then `check-config` as the service user, enable, start,
  `is-active` confirmation. A failed start is a failed install (journal
  excerpt printed, exit nonzero). The firewall note prints at the end; no
  firewall rule is touched. Measured here: shellcheck clean; arg/root-guard
  paths exercised; the starter template passes the real `check-config`
  (loopback + journald + state path parse; 0600 warning-free).
- D-0038 (tick 3) — the README pass, scope item 6, written against
  measurement. Five false claims corrected: the test-send UI button (no UI
  caller of `/api/alerts/test` exists — endpoint documented, button filed
  as **issue #20**, the broker's `issue-create` verb's first unit-tick
  use), providers-in-the-web-UI (config-file-driven; PR #14 owes the
  round-trip), learned-rule promotion (no `learn.rs` in tree or on main —
  repositioned as the designed next step), write-only-key API (no provider
  API on this branch), "editable from the web UI" (no write surface at
  all). Stale "M0 — scaffold" status replaced with the PLAN.md §4 pointer.
  The five operator sections item 6 names are written: first-run source
  discovery, UI tour (status bar, heartbeat-refreshed findings, finding
  cards + self-target badge), alert trust via the test-send endpoint
  (200/503/502 contract), dev mode against `tests/fixtures/syslog.sample`,
  install. The tour states the measured runtime honestly: `StubDetector`
  receives the batches — no provider call, no findings at runtime until the
  wiring unit lands.

## What is still owed

Dated note (2027-01-02, tick-17, updated at tick-18): every item below
is a deliberate deferral owned elsewhere — the operator (clean-VM exit
criterion), issue #20 (separate UI ticket), or the runtime-wiring unit
(PR #23, still open). None is outstanding unit work on this branch;
ticks 4-17 each re-verified that against live state. A dispatch that
reads this heading as branch work is refuted by those verdicts — see
the tick-17 and tick-18 sections further down this page.

- **The exit criterion is an operator action, not a code action**: "install
  on a clean VM works from the script" needs a clean VM. This box cannot
  boot the unit (no root, no systemd session), so the unit and the script's
  systemd steps rest on their recorded limits; the script's own
  check-config step is the first measurement a clean box gets. Tick 4
  narrowed one limit: `systemd-analyze verify` passes the unit file offline
  (tick-4 section) — directive validity is measured; what the clean VM
  still owes is boot-time semantics. The week-long monitored run is the
  observation window after merge.
- Issue #20 — the UI test-send button (filed with evidence; UI-only work,
  the endpoint contract is fixed and wire-proven).
- Scope item 2's outage buffer now has a concrete home but no call site:
  the M3 slice (PR #11, merged `eb3ef56`) landed `SourceAgent::analyze_batch`
  — the provider call the buffer was owed around — but `main.rs` does not
  wire the agent into the runtime loop yet (the runtime still runs
  `StubDetector`). Buffer it when the runtime wires the agent; do not build
  it unused.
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

## Tick-4 verification (2027-01-02, unit `continue_branch:18`)

No unit work is outstanding at head `d53c24e`. This section records the
measurements that establish it, so a later dispatch does not re-derive
them — and does not mistake a deliberate deferral for dropped work.

- The runtime-wiring deferrals hold: `SourceAgent` and `analyze_batch`
  have zero references outside `agent.rs` — the runtime still runs
  `StubDetector` (`scheduler.rs`: trait at :53, stub at :60). The outage
  buffer, the `estimate_tokens` consolidation (both copies still present,
  measured: `agent.rs:65` bytes/4 and `llm/mod.rs:116` chars/4) and the
  batcher/boundary reconciliation (the single-line exception is still at
  `agent.rs:73`) all stay owed to the unit that wires the runtime; the
  ledger's "do not build unused" stands.
- D-0013's agent-side redaction pass is still at `agent.rs:147`
  (`if self.provider.redact.unwrap_or(true)`), still redundant with the
  client boundary, still left to a dedicated unit — not required for any
  PR to land.
- Issue #20 reads OPEN from the API (measured this tick); it is separate
  UI-only work with its own ticket.
- New measurement for D-0036: `systemd-analyze verify` exists on this box
  (systemd 259.9). Against `packaging/systemd/log-omen.service` the unit's
  only complaint is `Command /usr/local/bin/log-omen is not executable` —
  the binary this box has none of. A scratch fixture (in the tick's
  scratch dir, discarded) with `ExecStart` pointed at an existing
  executable verifies rc=0 with zero warnings on the unit: every directive
  parses and is valid under systemd 259. What stays unverifiable here is
  boot-time semantics only (strict-filesystem write behaviour, group
  membership, journal access) — an older systemd on another box could
  still reject a newer directive, so the clean-VM run remains the proof.
- Branch position: at verification time HEAD `d53c24e` = `origin/issue-8`;
  `origin/main` has since advanced 8 commits to `4275cc7` (merge-base of
  this branch and main is `eb3ef56`, the PR #11 merge tick 2 took in;
  `4275cc7` is PR #10 — issue-2's rotation-test fix, `source/`-only, no
  file overlap with this branch's files) and the API reports
  `mergeable=MERGEABLE`, so no sync commit is owed for this branch to
  land; merge order stays the supervisor's. This tick adds one docs
  commit — this page — and nothing else.
- The PR title and body still carry the tick-1 wording. Both edit routes
  are blocked by the broker shim, measured this tick: `gh issue edit 18
  --title ...` exits 2 ("the issue-edit verb adds one label"), and
  `--body-file` is refused the same way. The tick-3 and tick-4 PR comments
  are the live state record until a person can edit the PR.

## Tick-5 re-verification (2027-01-02, unit `continue_branch:18`)

This tick's dispatch premise — that this page still declares outstanding
unit work at the current head — contradicted the page's own tick-4 verdict
("No unit work is outstanding"). Per the standing rule neither side is
authoritative, so every carried claim was re-measured against live state
before this edit. Verdict: the tick-4 verdict holds, at the moved head.

- Head moved since the tick-4 verdict only by tick-4's own page commit:
  HEAD `b79fad8` = `origin/issue-8` (the tick-4 verdict was written at
  `d53c24e`; `b79fad8` is docs-only — this page).
- No unit work is outstanding at `b79fad8`. Every owed-list item remains a
  deliberate deferral owned elsewhere, and each still measures as owed:
  - Runtime wiring: `StubDetector` is still the runtime detector
    (`scheduler.rs:53` "pub trait Detector: Send {", `scheduler.rs:60`
    "pub struct StubDetector {", instantiated at :199), and `SourceAgent` /
    `analyze_batch` have zero references outside `agent.rs` (grep over
    `crates/`). The outage buffer, the `estimate_tokens` consolidation and
    the batcher/boundary reconciliation stay owed to the unit that wires
    the runtime — "do not build unused" stands.
  - Both `estimate_tokens` copies still present: `agent.rs:65`
    "pub fn estimate_tokens(text: &str) -> usize {" (div_ceil(4)) and
    `llm/mod.rs:116` "pub fn estimate_tokens(text: &str) -> u64 {".
  - The batcher single-line exception still at `agent.rs:73` "A single line
    over budget alone still forms its own batch"; D-0031's boundary is still
    the last gate, so the policy tension is recorded, not live.
  - D-0013's agent-side redaction pass still at `agent.rs:147`
    "if self.provider.redact.unwrap_or(true) {", still redundant with the
    client boundary, still left to a dedicated unit — not required for any
    PR to land.
  - Issue #20 still OPEN, read from the API this tick (`closedAt: null`);
    separate UI-only work with its own ticket.
  - The exit criterion (clean-VM install) remains an operator action; this
    box still cannot boot the unit, so nothing here narrows it further.
- Branch position: merge-base with origin/main still `eb3ef56`; origin/main
  has not advanced since tick-4's read — all nine commits in
  `eb3ef56..origin/main` (eight non-merge plus the merge `4275cc7`) carry
  committer dates at least 1h19m before `b79fad8`, and the API reports
  `mergeable=MERGEABLE`. Tick-4's "8 commits" and this tick's "nine" are
  the same set counted differently (merge commit in or out); no file
  overlap with this branch, so no sync commit is owed.
- PR #18 read back from the API this tick: OPEN, head `b79fad8`, CI `test`
  SUCCESS on the head (run 53272471504, completed 2027-01-02T08:30:43Z),
  `reviews: []`, `reviewDecision` empty, `mergeStateStatus: BLOCKED` —
  nobody has reviewed yet; the reviewer ask stays the supervisor's path.
  Title and body still carry the tick-1 wording; both edit routes remain
  blocked by the broker shim (tick-4's measurement stands), so the PR
  comments remain the live state record until a person can edit the PR.
- This tick adds this page section and one PR comment; no code changed and
  no decision was allocated — re-verifying recorded deferrals against live
  state is not a new judgement call (tick-4 set the same precedent).

## Tick-6 re-verification (2027-01-02, unit `continue_branch:18`)

This tick's dispatch premise — that this page still declares outstanding
unit work at the current head — contradicted the page's own tick-4 and
tick-5 verdicts. Per the standing rule neither side is authoritative, so
every carried claim was re-measured against live state before this edit.
Verdict: the tick-5 verdict holds at head `089aa7b` — no unit work is
outstanding on this branch, and every owed-list item above remains a
deliberate deferral owned by another unit or by the operator, each still
measuring as owed:

- Nothing moved since tick-5: HEAD `089aa7b` = `origin/issue-8` (fetched
  with `git fetch --prune origin` this tick); `origin/main` still
  `4275cc7`, merge-base still `eb3ef56`, and the API reports
  `mergeable=MERGEABLE` — no sync commit is owed; merge order stays the
  supervisor's.
- Runtime wiring: `StubDetector` is still the runtime detector
  (`scheduler.rs:53` "pub trait Detector: Send {", `scheduler.rs:60`
  "pub struct StubDetector {", instantiated at :199), and `SourceAgent` /
  `analyze_batch` have zero references outside `agent.rs` — measured on
  this branch AND on `origin/main` (`git grep` over the remote ref), so no
  landed unit has wired the runtime yet. The outage buffer, the
  `estimate_tokens` consolidation and the batcher/boundary reconciliation
  stay owed to the unit that wires the runtime; "do not build unused"
  stands.
- Both `estimate_tokens` copies still present: `agent.rs:65`
  "pub fn estimate_tokens(text: &str) -> usize {" and
  `llm/mod.rs:116` "pub fn estimate_tokens(text: &str) -> u64 {".
- The batcher single-line exception still at `agent.rs:73` "A single line
  over budget alone still forms its own batch"; D-0031's boundary is still
  the last gate, so the policy tension is recorded, not live.
- D-0013's agent-side redaction pass still at `agent.rs:147`
  "if self.provider.redact.unwrap_or(true) {" — still redundant with the
  client boundary, still left to a dedicated unit, not required for any PR
  to land.
- Issue #20 still OPEN from the API (`closedAt: null`) — separate UI-only
  work with its own ticket. Issue #8's comment thread is empty (read this
  tick): no new human verdict or directive since the tick-1 body.
- The exit criterion (clean-VM install) remains an operator action; this
  box cannot boot the unit (no root, no systemd session — the harness's own
  permission table refuses `systemctl` probes), so nothing here narrows the
  constraint further.
- PR #18 read back from the API before push: OPEN, head `089aa7b`, CI
  `test` SUCCESS on the head (run 53277524744, completed
  2027-01-02T09:19:51Z), `reviews: []`, `reviewDecision` empty,
  `mergeStateStatus: BLOCKED`. The review-request read shows the `workers`
  team holding the request and no users — an empty `reviewDecision` is not
  "nobody was ever asked"; the hold is real and recorded here so the next
  tick does not re-derive it. The reviewer ask stays the supervisor's path.
- This tick adds this page section and one PR comment; no code changed, no
  decision allocated — re-verifying recorded deferrals against live state
  is not a new judgement call (tick-4 set the precedent, tick-5 repeated
  it).

## Tick-7 re-verification (2027-01-02, unit `continue_branch:18`)

This tick's dispatch premise — that this page still declares outstanding
unit work at the current head — contradicted the page's own tick-4/5/6
verdicts. Per the standing rule neither side is authoritative, so every
carried claim was re-measured against live state before this edit. Verdict:
the tick-6 verdict holds at head `e4a2008` — no unit work is outstanding on
this branch, and every owed-list item above remains a deliberate deferral
owned by another unit or by the operator, each still measuring as owed:

- Nothing moved since tick-6: HEAD `e4a2008` = `origin/issue-8` (fetched
  with `git fetch --prune origin` this tick); `origin/main` still `4275cc7`,
  merge-base still `eb3ef56`, the nine commits between them unchanged, and
  the API reports `mergeable=MERGEABLE` — no sync commit is owed; merge
  order stays the supervisor's.
- File overlap re-measured from the trees this tick: `eb3ef56..origin/main`
  touches only `DECISIONS/` and `NEXT/` files, and this branch's changed set
  (README, the src modules, config, llm, detect, model, state, router, the
  redaction test, the finding-card UI, install.sh, the unit file, seven D-
  entries, this page) intersects it not at all. Tick-4's "source/-only"
  characterisation of the range described `744b7d0`'s commit content, not
  the net tree: that commit's `source/file.rs` edit is reachable from main
  but merge `a004484` resolved it against main's D-0015 fix, so the net
  `crates/` diff over the range is empty. The empty intersection is the
  measurement that matters for landing, and it holds either way.
- Runtime wiring: `StubDetector` is still the runtime detector
  (`scheduler.rs:53` "pub trait Detector: Send {", `scheduler.rs:60`
  "pub struct StubDetector {", instantiated at `scheduler.rs:199`
  "let mut detector = StubDetector::default();"), and `SourceAgent` /
  `analyze_batch` have zero references outside `agent.rs` — measured on this
  branch AND on `origin/main` (`git grep` over the remote ref). New this
  tick: the unit that owns these deferrals — issue #4's detection-loop
  wiring — carries an open PR: #23, head `1f07f45`, CI `test` SUCCESS (run
  53287105257), unmerged; `origin/main` carries none of it. The outage
  buffer, the `estimate_tokens` consolidation and the batcher/boundary
  reconciliation stay owed to that unit; "do not build unused" stands.
- Both `estimate_tokens` copies still present: `agent.rs:65`
  "pub fn estimate_tokens(text: &str) -> usize {" and `llm/mod.rs:116`
  "pub fn estimate_tokens(text: &str) -> u64 {".
- The batcher single-line exception still at `agent.rs:73` "A single line
  over budget alone still forms its own batch"; D-0031's boundary is still
  the last gate, so the policy tension is recorded, not live.
- D-0013's agent-side redaction pass still at `agent.rs:147`
  "if self.provider.redact.unwrap_or(true) {" — still redundant with the
  client boundary, still left to a dedicated unit, not required for any PR
  to land.
- Issue #20 still OPEN from the API (`closedAt: null`) — separate UI-only
  work with its own ticket. Issue #8 still OPEN (`closedAt: null`) and its
  comment thread is empty (read this tick): no new human verdict or
  directive since the tick-1 body.
- The exit criterion (clean-VM install) remains an operator action; this box
  runs as uid 1000 (measured this tick) — no root, no systemd session — so
  nothing here narrows the constraint further.
- PR #18 read back from the API before push: OPEN, head `e4a2008`, CI `test`
  SUCCESS on the head (run 53284055994, completed 2027-01-02T10:22:52Z),
  `reviews: []`, `reviewDecision` empty, `mergeStateStatus: BLOCKED`. The
  review-request read shows the `workers` team holding the request and no
  users — an empty `reviewDecision` is not "nobody was ever asked"; the hold
  is real and recorded here so the next tick does not re-derive it. The
  reviewer ask stays the supervisor's path.
- This tick adds this page section and one PR comment; no code changed, no
  decision allocated — re-verifying recorded deferrals against live state
  is not a new judgement call (tick-4 set the precedent, ticks 5 and 6
  repeated it).

## Tick-8 re-verification (2027-01-02, unit `continue_branch:18`)

This tick's dispatch premise — that this page still declares outstanding unit
work at the current head — contradicted the page's own tick-4/5/6/7 verdicts.
Per the standing rule neither side is authoritative, so every carried claim was
re-measured against live state before this edit. Verdict: the tick-7 verdict
holds at head `9582196` — no unit work is outstanding on this branch, and every
owed-list item above remains a deliberate deferral owned by another unit or by
the operator, each still measuring as owed:

- Nothing moved on this branch since tick-7: HEAD `9582196` = `origin/issue-8`
  (fetched with `git fetch --prune origin` this tick); `origin/main` still
  `4275cc7`, merge-base still `eb3ef56`, the API reports `mergeable=MERGEABLE`
  — no sync commit is owed; merge order stays the supervisor's. File overlap
  re-measured from the trees: `eb3ef56..origin/main` touches only `DECISIONS/`
  and `NEXT/` files, and its intersection with this branch's changed set is
  empty.
- Runtime wiring: `StubDetector` is still the runtime detector
  (`scheduler.rs:53` "pub trait Detector: Send {", `scheduler.rs:60` "pub
  struct StubDetector {", instantiated at `scheduler.rs:199` "let mut detector
  = StubDetector::default();"), and `SourceAgent` / `analyze_batch` have zero
  references outside `agent.rs` (grep over `crates/` this tick). The outage
  buffer, the `estimate_tokens` consolidation and the batcher/boundary
  reconciliation stay owed to the unit that wires the runtime; "do not build
  unused" stands.
- The deferrals' owner moved but has not landed: PR #23 (issue #4, the
  runtime-wiring unit) now reads head `a40cd26` (tick-7 read `1f07f45`), CI
  `test` SUCCESS on the head (run 53290841874, completed 2027-01-02T11:28:04Z),
  `state=OPEN`, `mergeStateStatus=BLOCKED`, `reviews: []` — unmerged, and
  `origin/main` carries none of it. The deferrals stay with that unit.
- Both `estimate_tokens` copies still present: `agent.rs:65` "pub fn
  estimate_tokens(text: &str) -> usize {" and `llm/mod.rs:116` "pub fn
  estimate_tokens(text: &str) -> u64 {".
- The batcher single-line exception still at `agent.rs:73` "A single line over
  budget alone still forms its own batch"; D-0031's boundary is still the last
  gate, so the policy tension is recorded, not live.
- D-0013's agent-side redaction pass still at `agent.rs:147` "if
  self.provider.redact.unwrap_or(true) {" — still redundant with the client
  boundary (which sits inside `OpenAiClient::chat`, `llm/openai.rs:45`, with
  the redaction pass applied at `llm/openai.rs:48` and `:49`), still left to a
  dedicated unit, not required for any PR to land.
- Issue #20 still OPEN from the API (`closedAt: null`) — separate UI-only work
  with its own ticket. Issue #8 still OPEN (`closedAt: null`) and its comment
  thread is empty (read this tick): no new human verdict or directive since the
  tick-1 body.
- The exit criterion (clean-VM install) remains an operator action; this box
  cannot boot the unit, so nothing here narrows the constraint further.
- PR #18 read back from the API before push: OPEN, head `9582196`, CI `test`
  SUCCESS on the head (run 53289463345, completed 2027-01-02T11:14:43Z),
  `reviews: []`, `reviewDecision` empty, `mergeStateStatus: BLOCKED`. The
  review-request read (`abox pr-review-requests`) shows the `workers` team
  holding the request and no users — an empty `reviewDecision` is not "nobody
  was ever asked"; the hold is real and recorded here so the next tick does not
  re-derive it. The reviewer ask stays the supervisor's path.
- This tick adds this page section and one PR comment; no code changed, no
  decision allocated — re-verifying recorded deferrals against live state is
  not a new judgement call (tick-4 set the precedent, ticks 5, 6 and 7
  repeated it).
- Finding for the supervisor, not a unit action: this is the fourth consecutive
  tick dispatched with a premise this page's own verdicts refute. The dispatch
  appears to read the "What is still owed" heading as outstanding unit work on
  this branch; those items are deliberate deferrals owned by the operator, by
  issue #20, or by the runtime-wiring unit (PR #23). The branch's code scope is
  complete and lands pending the supervisor's merge and the operator's
  clean-VM exit criterion; there is no further unit work here until then.

## Tick-9 re-verification (2027-01-02, unit `continue_branch:18`)

This tick's dispatch premise — that this page still declares outstanding unit
work at the current head — contradicted the page's own tick-4/5/6/7/8 verdicts.
Per the standing rule neither side is authoritative, so every carried claim was
re-measured against live state before this edit. Verdict: the tick-8 verdict
holds at head `f60917a` — no unit work is outstanding on this branch, and every
owed-list item above remains a deliberate deferral owned by another unit or by
the operator, each still measuring as owed:

- Nothing moved on this branch since tick-8: HEAD `f60917a` = `origin/issue-8`
  (fetched with `git fetch --prune origin` this tick); `origin/main` still
  `4275cc7`, merge-base still `eb3ef56`, the API reports `mergeable=MERGEABLE`
  — no sync commit is owed; merge order stays the supervisor's. File overlap
  re-measured from the trees this tick (`git diff --name-only` both sides,
  `comm`): `eb3ef56..origin/main` touches only `DECISIONS/` (D-0007, D-0008,
  D-0009, D-0019, D-0020) and `NEXT/` (checks-failing-10, issue-2) files, and
  its intersection with this branch's changed set is empty.
- Runtime wiring: `StubDetector` is still the runtime detector
  (`scheduler.rs:53` "pub trait Detector: Send {", `scheduler.rs:60` "pub
  struct StubDetector {", instantiated at `scheduler.rs:199` "let mut detector
  = StubDetector::default();"), and `SourceAgent` / `analyze_batch` have zero
  references outside `agent.rs` — measured on this branch AND on `origin/main`
  (`git grep` over the remote ref, rc=1 on both sides). The outage buffer, the
  `estimate_tokens` consolidation and the batcher/boundary reconciliation stay
  owed to the unit that wires the runtime; "do not build unused" stands.
- The deferrals' owner moved again but has not landed: PR #23 (issue #4) now
  reads head `28463c3` (tick-8 read `a40cd26`), `state=OPEN`,
  `mergeStateStatus=BLOCKED`, `reviews: []`, `reviewDecision` empty — and its
  CI `test` on the head is now FAILURE (run 53293998209, completed
  2027-01-02T11:57:57Z; tick-8 read SUCCESS at `a40cd26`). `origin/main`
  carries none of it. The deferrals stay with that unit; its red CI is that
  unit's own to fix — filed here as a finding for the supervisor, not as work
  on this branch.
- Both `estimate_tokens` copies still present: `agent.rs:65` "pub fn
  estimate_tokens(text: &str) -> usize {" and `llm/mod.rs:116` "pub fn
  estimate_tokens(text: &str) -> u64 {".
- The batcher single-line exception still at `agent.rs:73` "A single line over
  budget alone still forms its own batch"; D-0031's boundary is still the last
  gate, so the policy tension is recorded, not live.
- D-0013's agent-side redaction pass still at `agent.rs:147` "if
  self.provider.redact.unwrap_or(true) {" — still redundant with the client
  boundary, still left to a dedicated unit, not required for any PR to land.
- Issue #20 still OPEN from the API (`closedAt: null`) — separate UI-only work
  with its own ticket. Issue #8 still OPEN (`closedAt: null`) and its comment
  thread is empty (read this tick): no new human verdict or directive since the
  tick-1 body.
- The exit criterion (clean-VM install) remains an operator action; this box
  cannot boot the unit, so nothing here narrows the constraint further.
- PR #18 read back from the API before push: OPEN, head `f60917a`, CI `test`
  SUCCESS on the head (run 53292800624, completed 2027-01-02T11:46:15Z),
  `reviews: []`, `reviewDecision` empty, `mergeStateStatus: BLOCKED`. The
  review-request read (`abox pr-review-requests`) shows the `workers` team
  holding the request and no users — the same hold ticks 6-8 recorded; an empty
  `reviewDecision` is not "nobody was ever asked". The reviewer ask stays the
  supervisor's path.
- Gate: `make verify` green on this tick's tree (docs-only change) — rc=0
  across fmt-check, clippy `-D warnings` and the full workspace test suite;
  the last line of the run is the final test binary's `test result: ok`.
- This tick adds this page section and one PR comment; no code changed, no
  decision allocated — re-verifying recorded deferrals against live state is
  not a new judgement call (tick-4 set the precedent, ticks 5-8 repeated it).
- Finding for the supervisor, reinforced: this is the FIFTH consecutive tick
  dispatched with a premise this page's own verdicts refute. The dispatch
  appears to read the "What is still owed" heading as outstanding unit work on
  this branch; those items are deliberate deferrals owned by the operator, by
  issue #20, or by the runtime-wiring unit (PR #23). Separately, PR #23's CI
  is now red at its head — whichever queue owns that ticket needs a fix tick
  there before it can merge. The branch's code scope is complete and lands
  pending the supervisor's merge and the operator's clean-VM exit criterion;
  there is no further unit work here until then.

## Tick-10 re-verification (2027-01-02, unit `continue_branch:18`)

This tick's dispatch premise — that this page still declares outstanding unit
work at the current head — contradicted the page's own tick-4/5/6/7/8/9
verdicts. Per the standing rule neither side is authoritative, so every
carried claim was re-measured against live state before this edit. Verdict:
the tick-9 verdict holds at head `ae29ce7` — no unit work is outstanding on
this branch, and every owed-list item above remains a deliberate deferral
owned by another unit or by the operator, each still measuring as owed:

- Nothing moved on this branch since tick-9: HEAD `ae29ce7` = `origin/issue-8`
  (fetched with `git fetch --prune origin` this tick); `origin/main` still
  `4275cc7`, merge-base still `eb3ef56`, the API reports `mergeable=MERGEABLE`
  — no sync commit is owed; merge order stays the supervisor's. File overlap
  re-measured from the trees this tick (`git diff --name-only` both sides,
  `comm`): `eb3ef56..origin/main` touches only `DECISIONS/` and `NEXT/`
  files, and its intersection with this branch's changed set is empty.
- Runtime wiring: `StubDetector` is still the runtime detector
  (`scheduler.rs:53` "pub trait Detector: Send {", `scheduler.rs:60` "pub
  struct StubDetector {", instantiated at `scheduler.rs:199` "let mut detector
  = StubDetector::default();"), and `SourceAgent` / `analyze_batch` have zero
  references outside `agent.rs` — measured on this branch AND on `origin/main`
  (`git grep` over the remote ref, rc=1 on both sides). The outage buffer, the
  `estimate_tokens` consolidation and the batcher/boundary reconciliation stay
  owed to the unit that wires the runtime; "do not build unused" stands.
- The deferrals' owner is still in flight but has not landed: PR #23 (issue
  #4) now reads head `5940379` (tick-9 read `28463c3`), `state=OPEN`,
  `mergeStateStatus=BLOCKED`, `reviews: []`, `reviewDecision` empty — and its
  CI `test` on the head is SUCCESS again (run 53297899600, completed
  2027-01-02T12:33:24Z; tick-9 read FAILURE at `28463c3`), so the tick-9
  finding that that queue needed a fix tick is resolved by that unit itself.
  `origin/main` carries none of it; the deferrals stay with that unit.
- Both `estimate_tokens` copies still present: `agent.rs:65` "pub fn
  estimate_tokens(text: &str) -> usize {" and `llm/mod.rs:116` "pub fn
  estimate_tokens(text: &str) -> u64 {".
- The batcher single-line exception still at `agent.rs:73` "A single line over
  budget alone still forms its own batch"; D-0031's boundary is still the last
  gate — the redaction pass applies inside `OpenAiClient::chat` at
  `llm/openai.rs:46` "let (system, user) = if redaction_applies(&self.provider)
  {" — so the policy tension is recorded, not live.
- D-0013's agent-side redaction pass still at `agent.rs:147` "if
  self.provider.redact.unwrap_or(true) {" — still redundant with the client
  boundary, still left to a dedicated unit, not required for any PR to land.
- Issue #20 still OPEN from the API (`closedAt: null`) — separate UI-only work
  with its own ticket. Issue #8 still OPEN (`closedAt: null`) and its comment
  thread is empty (read this tick): no new human verdict or directive since
  the tick-1 body.
- The exit criterion (clean-VM install) remains an operator action; this box
  cannot boot the unit, so nothing here narrows the constraint further.
- PR #18 read back from the API before push: OPEN, head `ae29ce7`, CI `test`
  SUCCESS on the head (run 53295593432, completed 2027-01-02T12:12:38Z),
  `reviews: []`, `reviewDecision` empty, `mergeStateStatus: BLOCKED`. The
  review-request read (`abox pr-review-requests`) shows the `workers` team
  holding the request and no users — the same hold ticks 6-9 recorded; an
  empty `reviewDecision` is not "nobody was ever asked". The reviewer ask
  stays the supervisor's path. Title and body still carry the tick-1 wording;
  both edit routes remain blocked by the broker shim (tick-4's measurement
  stands, not re-probed because a probe that succeeded would edit state this
  unit may not), so the PR comments remain the live state record.
- Open-PR sweep this tick (`gh pr list --state open`): five open PRs (#14,
  #17, #18, #19, #23), every `reviewDecision` empty — none approved, none
  merged ahead of this branch.
- Gate: `make verify` green on this tick's tree (docs-only change) — rc=0
  across fmt-check, clippy `-D warnings` and the full workspace test suite.
- This tick adds this page section and one PR comment; no code changed, no
  decision allocated — re-verifying recorded deferrals against live state is
  not a new judgement call (tick-4 set the precedent, ticks 5-9 repeated it).
- Finding for the supervisor, reinforced: this is the SIXTH consecutive tick
  dispatched with a premise this page's own verdicts refute. The dispatch
  appears to read the "What is still owed" heading as outstanding unit work on
  this branch; those items are deliberate deferrals owned by the operator, by
  issue #20, or by the runtime-wiring unit (PR #23, still open, CI green at
  its head). The branch's code scope is complete and lands pending the
  supervisor's merge and the operator's clean-VM exit criterion; there is no
  further unit work here until then.

## Tick-11 re-verification (2027-01-02, unit `continue_branch:18`)

This tick's dispatch premise — that this page still declares outstanding
unit work at the current head — contradicted the page's own tick-4/5/6/7/8/9/10
verdicts. Per the standing rule neither side is authoritative, so every
carried claim was re-measured against live state before this edit. Verdict:
the tick-10 verdict holds at head `f8ff637` — no unit work is outstanding on
this branch, and every owed-list item above remains a deliberate deferral
owned by another unit or by the operator, each still measuring as owed:

- The head moved since tick-10's verification only by tick-10's own page
  commit: HEAD `f8ff637` = `origin/issue-8` (fetched with `git fetch --prune
  origin` this tick); tick-10 verified at `ae29ce7`, and `f8ff637` is the
  docs-only page commit that followed — the same pattern tick-5 recorded at
  `b79fad8`. `origin/main` still `4275cc7`, merge-base still `eb3ef56`, the
  nine commits between them unchanged, and the API reports
  `mergeable=MERGEABLE` — no sync commit is owed; merge order stays the
  supervisor's. File overlap re-measured from the trees this tick
  (`git diff --name-only` both sides, `comm`): `eb3ef56..origin/main` touches
  only `DECISIONS/` (D-0007, D-0008, D-0009, D-0019, D-0020) and `NEXT/`
  (checks-failing-10, issue-2) files, and its intersection with this
  branch's 20-file changed set is empty.
- Runtime wiring: `StubDetector` is still the runtime detector
  (`scheduler.rs:53` "pub trait Detector: Send {", `scheduler.rs:60` "pub
  struct StubDetector {", instantiated at `scheduler.rs:199` "let mut detector
  = StubDetector::default();"), and `SourceAgent` / `analyze_batch` have zero
  references outside `agent.rs` — measured on this branch AND on `origin/main`
  (`git grep` over the remote ref, rc=1 on both sides). The outage buffer, the
  `estimate_tokens` consolidation and the batcher/boundary reconciliation stay
  owed to the unit that wires the runtime; "do not build unused" stands.
- The deferrals' owner is still in flight but has not landed: PR #23 (issue
  #4) now reads head `cbc3b27` (tick-10 read `5940379`), `state=OPEN`,
  `mergeStateStatus=BLOCKED`, `reviews: []`, `reviewDecision` empty — and its
  CI `test` on the head is SUCCESS (run 53300994528, completed
  2027-01-02T13:02:28Z). `origin/main` carries none of it; the deferrals stay
  with that unit.
- Both `estimate_tokens` copies still present: `agent.rs:65` "pub fn
  estimate_tokens(text: &str) -> usize {" and `llm/mod.rs:116` "pub fn
  estimate_tokens(text: &str) -> u64 {".
- The batcher single-line exception still at `agent.rs:73` "A single line over
  budget alone still forms its own batch"; D-0031's boundary is still the last
  gate, so the policy tension is recorded, not live.
- D-0013's agent-side redaction pass still at `agent.rs:147` "if
  self.provider.redact.unwrap_or(true) {" — still redundant with the client
  boundary, still left to a dedicated unit, not required for any PR to land.
- Issue #20 still OPEN from the API (`closedAt: null`) — separate UI-only work
  with its own ticket. Issue #8 still OPEN (`closedAt: null`) and its comment
  thread is empty (read this tick): no new human verdict or directive since
  the tick-1 body.
- The exit criterion (clean-VM install) remains an operator action; this box
  runs as uid 1000 (measured this tick) — no root, no systemd session — so
  nothing here narrows the constraint further.
- PR #18 read back from the API before push: OPEN, head `f8ff637`, CI `test`
  SUCCESS on the head (run 53299900379, completed 2027-01-02T12:52:09Z),
  `reviews: []`, `reviewDecision` empty, `mergeStateStatus: BLOCKED`. The
  review-request read (`abox pr-review-requests`) shows the `workers` team
  holding the request and no users — the same hold ticks 6-10 recorded; an
  empty `reviewDecision` is not "nobody was ever asked". The reviewer ask
  stays the supervisor's path. Title and body still carry the tick-1 wording;
  both edit routes remain blocked by the broker shim (tick-4's measurement
  stands, not re-probed because a probe that succeeded would edit state this
  unit may not), so the PR comments remain the live state record.
- Open-PR sweep this tick (`gh pr list --state open`): five open PRs (#14,
  #17, #18, #19, #23), every `reviewDecision` empty — none approved, none
  merged ahead of this branch.
- Gate: `make verify` green on this tick's tree (docs-only change) — rc=0
  across fmt-check, clippy `-D warnings` and the full workspace test suite.
- This tick adds this page section and one PR comment; no code changed, no
  decision allocated — re-verifying recorded deferrals against live state is
  not a new judgement call (tick-4 set the precedent, ticks 5-10 repeated it).
- Finding for the supervisor, reinforced: this is the SEVENTH consecutive tick
  dispatched with a premise this page's own verdicts refute. The dispatch
  appears to read the "What is still owed" heading as outstanding unit work on
  this branch; those items are deliberate deferrals owned by the operator, by
  issue #20, or by the runtime-wiring unit (PR #23, still open, CI green at
  its head). The branch's code scope is complete and lands pending the
  supervisor's merge and the operator's clean-VM exit criterion; there is no
  further unit work here until then.

## Tick-12 re-verification (2027-01-02, unit `continue_branch:18`)

This tick's dispatch premise — that this page still declares outstanding
unit work at the current head — contradicted the page's own tick-4/5/6/7/8/9/10/11
verdicts. Per the standing rule neither side is authoritative, so every
carried claim was re-measured against live state before this edit. Verdict:
the tick-11 verdict holds at head `1051ddb` — no unit work is outstanding on
this branch, and every owed-list item above remains a deliberate deferral
owned by another unit or by the operator, each still measuring as owed:

- The head moved since tick-11's verification only by tick-11's own page
  commit: HEAD `1051ddb` = `origin/issue-8` (fetched with `git fetch --prune
  origin` this tick); tick-11 verified at `f8ff637`, and `1051ddb` is the
  docs-only page commit that followed — the same pattern tick-5 recorded at
  `b79fad8`. `origin/main` still `4275cc7`, merge-base still `eb3ef56`, the
  nine commits between them unchanged, and the API reports
  `mergeable=MERGEABLE` — no sync commit is owed; merge order stays the
  supervisor's. File overlap re-measured from the trees this tick
  (`git diff --name-only` both sides, `comm`): `eb3ef56..origin/main` touches
  only `DECISIONS/` (D-0007, D-0008, D-0009, D-0019, D-0020) and `NEXT/`
  (checks-failing-10, issue-2) files, and its intersection with this
  branch's 20-file changed set is empty.
- Runtime wiring: `StubDetector` is still the runtime detector
  (`scheduler.rs:53` "pub trait Detector: Send {", `scheduler.rs:60` "pub
  struct StubDetector {", instantiated at `scheduler.rs:199` "let mut detector
  = StubDetector::default();"), and `SourceAgent` / `analyze_batch` have zero
  references outside `agent.rs` — measured on this branch AND on `origin/main`
  (`git grep` over the remote ref, rc=1 on both sides). The outage buffer, the
  `estimate_tokens` consolidation and the batcher/boundary reconciliation stay
  owed to the unit that wires the runtime; "do not build unused" stands.
- The deferrals' owner is still in flight but has not landed: PR #23 (issue
  #4) now reads head `d8da657` (tick-11 read `cbc3b27`), `state=OPEN`,
  `mergeStateStatus=BLOCKED`, `reviews: []`, `reviewDecision` empty — and its
  CI `test` on the head is SUCCESS (run 53304211886, completed
  2027-01-02T13:31:52Z). `origin/main` carries none of it; the deferrals stay
  with that unit.
- Both `estimate_tokens` copies still present: `agent.rs:65` "pub fn
  estimate_tokens(text: &str) -> usize {" and `llm/mod.rs:116` "pub fn
  estimate_tokens(text: &str) -> u64 {".
- The batcher single-line exception still at `agent.rs:73` "A single line over
  budget alone still forms its own batch"; D-0031's boundary is still the last
  gate (the redaction pass applies inside `OpenAiClient::chat` at
  `llm/openai.rs:46` "let (system, user) = if redaction_applies(&self.provider)
  {"), so the policy tension is recorded, not live.
- D-0013's agent-side redaction pass still at `agent.rs:147` "if
  self.provider.redact.unwrap_or(true) {" — still redundant with the client
  boundary, still left to a dedicated unit, not required for any PR to land.
- Issue #20 still OPEN from the API (`closedAt: null`) — separate UI-only work
  with its own ticket. Issue #8 still OPEN (`closedAt: null`) and its comment
  thread is still empty (read this tick, `comments` length 0): no new human
  verdict or directive since the tick-1 body.
- The exit criterion (clean-VM install) remains an operator action; this box
  runs as uid 1000 (measured this tick) — no root, no systemd session — so
  nothing here narrows the constraint further.
- PR #18 read back from the API before push: OPEN, head `1051ddb`, CI `test`
  SUCCESS on the head (run 53302811073, completed 2027-01-02T13:18:57Z),
  `reviews: []`, `reviewDecision` empty, `mergeStateStatus: BLOCKED`. The
  review-request read (`abox pr-review-requests`) shows the `workers` team
  holding the request and no users — the same hold ticks 6-11 recorded; an
  empty `reviewDecision` is not "nobody was ever asked". New measurement this
  tick: the gh shim's `pr-view` carries no `reviewRequests` field at all
  (asked for it, refused with the field list), which is why this read lives on
  the abox verb. The reviewer ask stays the supervisor's path. Title and body
  still carry the tick-1 wording; both edit routes remain blocked by the broker
  shim (tick-4's measurement stands, not re-probed because a probe that
  succeeded would edit state this unit may not), so the PR comments remain the
  live state record.
- Open-PR sweep this tick (`gh pr list --state open`): five open PRs (#14,
  #17, #18, #19, #23), every `reviewDecision` empty — none approved, none
  merged ahead of this branch.
- Gate: `make verify` green on this tick's tree (docs-only change) — rc=0
  across fmt-check, clippy `-D warnings` and the full workspace test suite.
- This tick adds this page section and one PR comment; no code changed, no
  decision allocated — re-verifying recorded deferrals against live state is
  not a new judgement call (tick-4 set the precedent, ticks 5-11 repeated it).
- Finding for the supervisor, reinforced: this is the EIGHTH consecutive tick
  dispatched with a premise this page's own verdicts refute. The dispatch
  appears to read the "What is still owed" heading as outstanding unit work on
  this branch; those items are deliberate deferrals owned by the operator, by
  issue #20, or by the runtime-wiring unit (PR #23, still open, CI green at
  its head `d8da657`). The branch's code scope is complete and lands pending
  the supervisor's merge and the operator's clean-VM exit criterion; there is
  no further unit work here until then.

## Tick-13 re-verification (2027-01-02, unit `continue_branch:18`)

This tick's dispatch premise — that this page still declares outstanding unit
work at the current head — contradicted the page's own tick-4/5/6/7/8/9/10/11/12
verdicts. Per the standing rule neither side is authoritative, so every
carried claim was re-measured against live state before this edit. Verdict:
the tick-12 verdict holds at head `4f4d879` — no unit work is outstanding on
this branch, and every owed-list item above remains a deliberate deferral
owned by another unit or by the operator, each still measuring as owed:

- The head moved since tick-12's verification only by tick-12's own page
  commit: HEAD `4f4d879` = `origin/issue-8` (fetched with `git fetch --prune
  origin` this tick); tick-12 verified at `1051ddb`, and `4f4d879` is the
  docs-only page commit that followed — the same pattern tick-5 recorded at
  `b79fad8`. `origin/main` still `4275cc7`, merge-base still `eb3ef56`, the
  nine commits between them unchanged, and the API reports
  `mergeable=MERGEABLE` — no sync commit is owed; merge order stays the
  supervisor's. File overlap re-measured from the trees this tick
  (`git diff --name-only` both sides, `comm`): `eb3ef56..origin/main` touches
  only `DECISIONS/` (D-0007, D-0008, D-0009, D-0019, D-0020) and `NEXT/`
  (checks-failing-10, issue-2) files, and its intersection with this
  branch's 20-file changed set is empty.
- Runtime wiring: `StubDetector` is still the runtime detector
  (`scheduler.rs:53` "pub trait Detector: Send {", `scheduler.rs:60` "pub
  struct StubDetector {", instantiated at `scheduler.rs:199` "let mut detector
  = StubDetector::default();"), and `SourceAgent` / `analyze_batch` have zero
  references outside `agent.rs` — measured on this branch AND on `origin/main`
  (`git grep` over the remote ref, rc=1 on both sides). New this tick:
  `AgentDetector` — PR #23's seam — has zero hits on `origin/main` either
  (rc=1), re-confirming the deferrals' owner has not landed. The outage
  buffer, the `estimate_tokens` consolidation and the batcher/boundary
  reconciliation stay owed to the unit that wires the runtime; "do not build
  unused" stands.
- The deferrals' owner is still in flight but has not landed: PR #23 (issue
  #4) now reads head `b322f7e` (tick-12 read `d8da657`), `state=OPEN`,
  `mergeStateStatus=BLOCKED`, `reviews: []`, `reviewDecision` empty — and its
  CI `test` on the head is SUCCESS (run 53307263731, completed
  2027-01-02T13:59:59Z). `origin/main` carries none of it; the deferrals stay
  with that unit.
- Both `estimate_tokens` copies still present: `agent.rs:65` "pub fn
  estimate_tokens(text: &str) -> usize {" and `llm/mod.rs:116` "pub fn
  estimate_tokens(text: &str) -> u64 {".
- The batcher single-line exception still at `agent.rs:73` "A single line over
  budget alone still forms its own batch"; D-0031's boundary is still the last
  gate, so the policy tension is recorded, not live.
- D-0013's agent-side redaction pass still at `agent.rs:147` "if
  self.provider.redact.unwrap_or(true) {" — still redundant with the client
  boundary, still left to a dedicated unit, not required for any PR to land.
- Issue #20 still OPEN from the API (`closedAt: null`) — separate UI-only work
  with its own ticket. Issue #8 still OPEN (`closedAt: null`) and its comment
  thread is still empty (read this tick via `abox issue-comments`:
  `{"comments":[]}`): no new human verdict or directive since the tick-1 body.
- The exit criterion (clean-VM install) remains an operator action; this box
  runs as uid 1000 (measured this tick) — no root, no systemd session — so
  nothing here narrows the constraint further.
- PR #18 read back from the API before push: OPEN, head `4f4d879`, CI `test`
  SUCCESS on the head (run 53305877556, completed 2027-01-02T13:47:27Z),
  `reviews: []`, `reviewDecision` empty, `mergeStateStatus: BLOCKED`. The
  review-request read (`abox pr-review-requests`) shows the `workers` team
  holding the request and no users — the same hold ticks 6-12 recorded; an
  empty `reviewDecision` is not "nobody was ever asked". The reviewer ask
  stays the supervisor's path. Title and body still carry the tick-1 wording;
  both edit routes remain blocked by the broker shim (tick-4's measurement
  stands, not re-probed because a probe that succeeded would edit state this
  unit may not), so the PR comments remain the live state record.
- New shim measurement this tick: the gh shim's `pr-view` carries no
  `comments` field either (asked for it, refused with the field list — after
  tick-12's `reviewRequests` gap), and abox exposes no `pr-comments` read
  verb, so a unit cannot read back the PR comment thread it posts to. The
  issue thread is readable (`abox issue-comments`); the PR thread is
  write-only from here.
- Open-PR sweep this tick (`gh pr list --state open`): five open PRs (#14,
  #17, #18, #19, #23), every `reviewDecision` empty — none approved, none
  merged ahead of this branch.
- Gate: `make verify` green on this tick's tree (docs-only change) — rc=0
  across fmt-check, clippy `-D warnings` and the full workspace test suite.
- This tick adds this page section and one PR comment; no code changed, no
  decision allocated — re-verifying recorded deferrals against live state is
  not a new judgement call (tick-4 set the precedent, ticks 5-12 repeated it).
- Finding for the supervisor, reinforced: this is the NINTH consecutive tick
  dispatched with a premise this page's own verdicts refute. The dispatch
  appears to read the "What is still owed" heading as outstanding unit work on
  this branch; those items are deliberate deferrals owned by the operator, by
  issue #20, or by the runtime-wiring unit (PR #23, still open, CI green at
  its head `b322f7e`). The branch's code scope is complete and lands pending
  the supervisor's merge and the operator's clean-VM exit criterion; there is
  no further unit work here until then.

## Tick-14 re-verification (2027-01-02, unit `continue_branch:18`)

This tick's dispatch premise — that this page still declares outstanding unit
work at the current head — contradicted the page's own tick-4/5/6/7/8/9/10/11/12/13
verdicts. Per the standing rule neither side is authoritative, so every
carried claim was re-measured against live state before this edit. Verdict:
the tick-13 verdict holds at head `6fb56d8` — no unit work is outstanding on
this branch, and every owed-list item above remains a deliberate deferral
owned by another unit or by the operator, each still measuring as owed:

- The head moved since tick-13's verification only by tick-13's own page
  commit: HEAD `6fb56d8` = `origin/issue-8` (fetched with `git fetch --prune
  origin` this tick); tick-13 verified at `4f4d879`, and `6fb56d8` is the
  docs-only page commit that followed — the same pattern tick-5 recorded at
  `b79fad8`. `origin/main` still `4275cc7`, merge-base still `eb3ef56`, the
  nine commits between them unchanged, and the API reports
  `mergeable=MERGEABLE` — no sync commit is owed; merge order stays the
  supervisor's. File overlap re-measured from the trees this tick
  (`git diff --name-only` both sides, `comm`): `eb3ef56..origin/main` touches
  only `DECISIONS/` (D-0007, D-0008, D-0009, D-0019, D-0020) and `NEXT/`
  (checks-failing-10, issue-2) — seven files — and its intersection with
  this branch's 20-file changed set is empty.
- Runtime wiring: `StubDetector` is still the runtime detector
  (`scheduler.rs:53` "pub trait Detector: Send {", `scheduler.rs:60` "pub
  struct StubDetector {", instantiated at `scheduler.rs:199` "let mut detector
  = StubDetector::default();" — all three coordinates re-read with `sed` this
  tick), and `SourceAgent` / `analyze_batch` have zero references outside
  `agent.rs` — measured on this branch AND on `origin/main` (`git grep` over
  the remote ref, rc=1 on both sides). `AgentDetector` — PR #23's seam —
  still has zero hits on `origin/main` (rc=1), re-confirming the deferrals'
  owner has not landed. The outage buffer, the `estimate_tokens`
  consolidation and the batcher/boundary reconciliation stay owed to the unit
  that wires the runtime; "do not build unused" stands.
- The deferrals' owner is still in flight but has not landed: PR #23 (issue
  #4) now reads head `3d6b9fa` (tick-13 read `b322f7e`), `state=OPEN`,
  `mergeStateStatus=BLOCKED`, `reviews: []`, `reviewDecision` empty — and its
  CI `test` on the head is SUCCESS (run 53310422731, completed
  2027-01-02T14:27:18Z). `origin/main` carries none of it; the deferrals stay
  with that unit. Note for whoever reads this next: PR #23's body has been
  rewritten since tick-13 — it now leads with `Closes #4` and describes
  D-0018 (detection-loop wiring incl. the dedup rollback), D-0040 (producer
  alert hook), the `AgentDetector` seam and `tests/detection_loop.rs`. That
  is a delivery claim in a body, not landed state: until the PR merges, none
  of it is on `origin/main` and none of these deferrals is this branch's to
  pick up.
- Both `estimate_tokens` copies still present: `agent.rs:65` "pub fn
  estimate_tokens(text: &str) -> usize {" and `llm/mod.rs:116` "pub fn
  estimate_tokens(text: &str) -> u64 {" — re-read this tick.
- The batcher single-line exception still at `agent.rs:73` "A single line over
  budget alone still forms its own batch"; D-0031's boundary is still the last
  gate (the redaction pass applies inside `OpenAiClient::chat` at
  `llm/openai.rs:46` "let (system, user) = if redaction_applies(&self.provider)
  {"), so the policy tension is recorded, not live.
- D-0013's agent-side redaction pass still at `agent.rs:147` "if
  self.provider.redact.unwrap_or(true) {" — still redundant with the client
  boundary, still left to a dedicated unit, not required for any PR to land.
- Issue #20 still OPEN from the API (`closedAt: null`) — separate UI-only work
  with its own ticket. Issue #8 still OPEN (`closedAt: null`) and its comment
  thread is still empty (read this tick via `abox issue-comments`:
  `{"comments":[]}`): no new human verdict or directive since the tick-1 body.
- The exit criterion (clean-VM install) remains an operator action; this box
  runs as uid 1000 (measured this tick) — no root, no systemd session — so
  nothing here narrows the constraint further.
- PR #18 read back from the API before push: OPEN, head `6fb56d8`, CI `test`
  SUCCESS on the head (run 53309167583, completed 2027-01-02T14:16:41Z),
  `reviews: []`, `reviewDecision` empty, `mergeStateStatus: BLOCKED`,
  `mergeable=MERGEABLE`. The review-request read (`abox pr-review-requests`)
  shows `users: []` and the `workers` team holding the request — the same
  hold ticks 6-13 recorded; an empty `reviewDecision` is not "nobody was ever
  asked". The reviewer ask stays the supervisor's path. Title and body still
  carry the tick-1 wording; both edit routes remain blocked by the broker shim
  (tick-4's measurement stands, not re-probed because a probe that succeeded
  would edit state this unit may not), so the PR comments remain the live
  state record.
- Open-PR sweep this tick (`gh pr list --state open`): five open PRs (#14,
  #17, #18, #19, #23), every `reviewDecision` empty — none approved, none
  merged ahead of this branch.
- Gate: `make verify` green on this tick's tree (docs-only change) — rc=0
  across fmt-check, clippy `-D warnings` and the full workspace test suite.
- This tick adds this page section and one PR comment; no code changed, no
  decision allocated — re-verifying recorded deferrals against live state is
  not a new judgement call (tick-4 set the precedent, ticks 5-13 repeated it).
- Finding for the supervisor, reinforced: this is the TENTH consecutive tick
  dispatched with a premise this page's own verdicts refute. The dispatch
  appears to read the "What is still owed" heading as outstanding unit work on
  this branch; those items are deliberate deferrals owned by the operator, by
  issue #20, or by the runtime-wiring unit (PR #23, still open, CI green at
  its head `3d6b9fa`). The branch's code scope is complete and lands pending
  the supervisor's merge and the operator's clean-VM exit criterion; there is
  no further unit work here until then.

## Tick-15 re-verification (2027-01-02, unit `continue_branch:18`)

This tick's dispatch premise — that this page still declares outstanding
unit work at the current head — contradicted the page's own tick-4/5/6/7/8/9/10/11/12/13/14
verdicts. Per the standing rule neither side is authoritative, so every
carried claim was re-measured against live state before this edit. Verdict:
the tick-14 verdict holds at head `83da17e` — no unit work is outstanding on
this branch, and every owed-list item above remains a deliberate deferral
owned by another unit or by the operator, each still measuring as owed:

- The head moved since tick-14's verification only by tick-14's own page
  commit: HEAD `83da17e` = `origin/issue-8` (fetched with `git fetch --prune
  origin` this tick); tick-14 verified at `6fb56d8`, and `83da17e` is the
  docs-only page commit that followed (`git log --oneline 6fb56d8..83da17e`
  is that one commit, touching only `NEXT/issue-8.md`) — the same pattern
  tick-5 recorded at `b79fad8`. `origin/main` still `4275cc7`, merge-base
  still `eb3ef56`, the nine commits between them unchanged (`git rev-list
  --count` re-measured this tick), and the API reports `mergeable=MERGEABLE`
  — no sync commit is owed; merge order stays the supervisor's. File overlap
  re-measured from the trees this tick (`git diff --name-only` both sides,
  `comm`): `eb3ef56..origin/main` touches only `DECISIONS/` and `NEXT/`
  files (seven) — and its intersection with this branch's 20-file changed set
  is empty.
- Runtime wiring: `StubDetector` is still the runtime detector
  (`scheduler.rs:53` "pub trait Detector: Send {", `scheduler.rs:60` "pub
  struct StubDetector {", instantiated at `scheduler.rs:199` "let mut detector
  = StubDetector::default();" — all three coordinates re-read with `sed` this
  tick), and `SourceAgent` / `analyze_batch` have zero references outside
  `agent.rs` — measured on this branch AND on `origin/main` (`git grep` over
  the remote ref, rc=1 on both sides). `AgentDetector` — PR #23's seam —
  still has zero hits on `origin/main` (rc=1), re-confirming the deferrals'
  owner has not landed. The outage buffer, the `estimate_tokens`
  consolidation and the batcher/boundary reconciliation stay owed to the unit
  that wires the runtime; "do not build unused" stands.
- The deferrals' owner is still in flight but has not landed: PR #23 (issue
  #4) now reads head `173549f` (tick-14 read `3d6b9fa`), `state=OPEN`,
  `mergeStateStatus=BLOCKED`, `reviews: []`, `reviewDecision` empty — and its
  CI `test` on the head is SUCCESS (run 53313749063, completed
  2027-01-02T14:56:14Z). `origin/main` carries none of it; the deferrals stay
  with that unit.
- Both `estimate_tokens` copies still present: `agent.rs:65` "pub fn
  estimate_tokens(text: &str) -> usize {" and `llm/mod.rs:116` "pub fn
  estimate_tokens(text: &str) -> u64 {".
- The batcher single-line exception still at `agent.rs:73` "A single line over
  budget alone still forms its own batch"; D-0031's boundary is still the last
  gate (the redaction pass applies inside `OpenAiClient::chat` at
  `llm/openai.rs:46` "let (system, user) = if redaction_applies(&self.provider)
  {"), so the policy tension is recorded, not live.
- D-0013's agent-side redaction pass still at `agent.rs:147` "if
  self.provider.redact.unwrap_or(true) {" — still redundant with the client
  boundary, still left to a dedicated unit, not required for any PR to land.
- Issue #20 still OPEN from the API (`closedAt: null`) — separate UI-only work
  with its own ticket. Issue #8 still OPEN (`closedAt: null`) and its comment
  thread is still empty (read this tick via `abox issue-comments`:
  `{"comments":[]}`): no new human verdict or directive since the tick-1 body.
- The exit criterion (clean-VM install) remains an operator action; this box
  runs as uid 1000 (measured this tick) — no root, no systemd session — so
  nothing here narrows the constraint further.
- PR #18 read back from the API before push: OPEN, head `83da17e`, CI `test`
  SUCCESS on the head (run 53312175595, completed 2027-01-02T14:42:27Z),
  `reviews: []`, `reviewDecision` empty, `mergeStateStatus: BLOCKED`,
  `mergeable=MERGEABLE`. The review-request read (`abox pr-review-requests`)
  shows `users: []` and the `workers` team holding the request — the same hold
  ticks 6-14 recorded; an empty `reviewDecision` is not "nobody was ever
  asked". The reviewer ask stays the supervisor's path. Title and body still
  carry the tick-1 wording; both edit routes remain blocked by the broker shim
  (tick-4's measurement stands, not re-probed because a probe that succeeded
  would edit state this unit may not), so the PR comments remain the live
  state record.
- Open-PR sweep this tick (`gh pr list --state open`): five open PRs (#14,
  #17, #18, #19, #23), every `reviewDecision` empty — none approved, none
  merged ahead of this branch.
- Gate: `make verify` green on this tick's tree (docs-only change) — rc=0
  across fmt-check, clippy `-D warnings` and the full workspace test suite.
- This tick adds this page section and one PR comment; no code changed, no
  decision allocated — re-verifying recorded deferrals against live state is
  not a new judgement call (tick-4 set the precedent, ticks 5-14 repeated it).
- Finding for the supervisor, reinforced: this is the FIFTEENTH consecutive
  tick dispatched with a premise this page's own verdicts refute. The dispatch
  appears to read the "What is still owed" heading as outstanding unit work on
  this branch; those items are deliberate deferrals owned by the operator, by
  issue #20, or by the runtime-wiring unit (PR #23, still open, CI green at
  its head `173549f`). The branch's code scope is complete and lands pending
  the supervisor's merge and the operator's clean-VM exit criterion; there is
  no further unit work here until then.

## Tick-16 re-verification (2027-01-02, unit `continue_branch:18`)

This tick's dispatch premise — that this page still declares outstanding unit
work at the current head — contradicted the page's own tick-4/5/6/7/8/9/10/11/12/13/14/15
verdicts. Per the standing rule neither side is authoritative, so every
carried claim was re-measured against live state before this edit. Verdict:
the tick-15 verdict holds at head `e1b556a` — no unit work is outstanding on
this branch, and every owed-list item above remains a deliberate deferral
owned by another unit or by the operator, each still measuring as owed:

- The head moved since tick-15's verification only by tick-15's own page
  commit: HEAD `e1b556a` = `origin/issue-8` (fetched with `git fetch --prune
  origin` this tick); tick-15 verified at `83da17e`, and `e1b556a` is the
  docs-only page commit that followed (`git log --oneline 83da17e..HEAD` is
  that one commit, touching only `NEXT/issue-8.md`) — the same pattern tick-5
  recorded at `b79fad8`. `origin/main` still `4275cc7`, merge-base still
  `eb3ef56`, `git rev-list --count eb3ef56..origin/main` re-measured this
  tick at nine — unchanged — and the API reports `mergeable=MERGEABLE`; no
  sync commit is owed, merge order stays the supervisor's. File overlap
  re-measured from the trees this tick (`git diff --name-only` both sides,
  `comm -12`): `eb3ef56..origin/main` touches only `DECISIONS/` (D-0007,
  D-0008, D-0009, D-0019, D-0020) and `NEXT/` (checks-failing-10, issue-2)
  — seven files — and its intersection with this branch's 20-file changed set
  is empty.
- Runtime wiring: `StubDetector` is still the runtime detector
  (`scheduler.rs:53` "pub trait Detector: Send {", `scheduler.rs:60` "pub
  struct StubDetector {", instantiated at `scheduler.rs:199` "let mut detector
  = StubDetector::default();" — all three coordinates re-read with `sed` this
  tick), and `SourceAgent` / `analyze_batch` have zero references outside
  `agent.rs` — measured on this branch AND on `origin/main` (`git grep` over
  the remote ref, rc=1 on both sides). `AgentDetector` — PR #23's seam —
  still has zero hits on `origin/main` (rc=1), re-confirming the deferrals'
  owner has not landed. The outage buffer, the `estimate_tokens`
  consolidation and the batcher/boundary reconciliation stay owed to the unit
  that wires the runtime; "do not build unused" stands.
- The deferrals' owner is still in flight but has not landed: PR #23 (issue
  #4) now reads head `8f9034c` (tick-15 read `173549f`), `state=OPEN`,
  `mergeStateStatus=BLOCKED`, `reviews: []`, `reviewDecision` empty — and its
  CI `test` on the head is SUCCESS (run 53317225966, completed
  2027-01-02T15:25:48Z). `origin/main` carries none of it; the deferrals stay
  with that unit.
- Both `estimate_tokens` copies still present: `agent.rs:65` "pub fn
  estimate_tokens(text: &str) -> usize {" and `llm/mod.rs:116` "pub fn
  estimate_tokens(text: &str) -> u64 {".
- The batcher single-line exception still at `agent.rs:73` "A single line over
  budget alone still forms its own batch"; D-0031's boundary is still the last
  gate (the redaction pass applies inside `OpenAiClient::chat` at
  `llm/openai.rs:46` "let (system, user) = if redaction_applies(&self.provider)
  {"), so the policy tension is recorded, not live.
- D-0013's agent-side redaction pass still at `agent.rs:147` "if
  self.provider.redact.unwrap_or(true) {" — still redundant with the client
  boundary, still left to a dedicated unit, not required for any PR to land.
- Issue #20 still OPEN from the API (`closedAt: null`) — separate UI-only work
  with its own ticket. Issue #8 still OPEN (`closedAt: null`) and its comment
  thread is still empty (read this tick via `abox issue-comments`:
  `{"comments":[],"number":8}`): no new human verdict or directive since the
  tick-1 body.
- The exit criterion (clean-VM install) remains an operator action; this box
  runs as uid 1000 (`id -u` this tick) — no root, no systemd session — so
  nothing here narrows the constraint further.
- PR #18 read back from the API before push: OPEN, head `e1b556a`, CI `test`
  SUCCESS on the head (run 53315538257, completed 2027-01-02T15:11:37Z),
  `reviews: []`, `reviewDecision` empty, `mergeStateStatus: BLOCKED`,
  `mergeable=MERGEABLE`. The review-request read (`abox pr-review-requests`)
  shows `users: []` and the `workers` team holding the request — the same hold
  ticks 6-15 recorded; an empty `reviewDecision` is not "nobody was ever
  asked". The reviewer ask stays the supervisor's path. Title and body still
  carry the tick-1 wording; both edit routes remain blocked by the broker shim
  (tick-4's measurement stands, not re-probed because a probe that succeeded
  would edit state this unit may not), so the PR comments remain the live
  state record.
- Open-PR sweep this tick (`gh pr list --state open`): five open PRs (#14,
  #17, #18, #19, #23), every `reviewDecision` empty — none approved, none
  merged ahead of this branch.
- Gate: `make verify` green on this tick's tree (docs-only change) — rc=0
  across fmt-check, clippy `-D warnings` and the full workspace test suite.
- This tick adds this page section and one PR comment; no code changed, no
  decision allocated — re-verifying recorded deferrals against live state is
  not a new judgement call (tick-4 set the precedent, ticks 5-15 repeated it).
- Finding for the supervisor, reinforced: this is the SIXTEENTH consecutive
  tick dispatched with a premise this page's own verdicts refute. The dispatch
  appears to read the "What is still owed" heading as outstanding unit work on
  this branch; those items are deliberate deferrals owned by the operator, by
  issue #20, or by the runtime-wiring unit (PR #23, still open, CI green at
  its head `8f9034c`). The branch's code scope is complete and lands pending
  the supervisor's merge and the operator's clean-VM exit criterion; there is
  no further unit work here until then.

## Tick-17 re-verification (2027-01-02, unit `continue_branch:18`)

This tick's dispatch premise — that this page still declares outstanding
unit work at the current head — contradicted the page's own
tick-4/5/6/7/8/9/10/11/12/13/14/15/16 verdicts. Per the standing rule
neither side is authoritative, so every carried claim was re-measured
against live state before this edit. Verdict: the tick-16 verdict holds
at head `6d91e1d` — no unit work is outstanding on this branch, and
every owed-list item above remains a deliberate deferral owned by
another unit or by the operator, each still measuring as owed:

- The head moved since tick-16's verification only by tick-16's own
  page commit: HEAD `6d91e1d` = `origin/issue-8` (fetched with `git
  fetch --prune origin` this tick); tick-16 verified at `e1b556a`, and
  `6d91e1d` is the docs-only page commit that followed (`git log
  --oneline e1b556a..HEAD` is that one commit, touching only
  `NEXT/issue-8.md`) — the same pattern tick-5 recorded at `b79fad8`.
  `origin/main` still `4275cc7`, merge-base still `eb3ef56`, `git
  rev-list --count eb3ef56..origin/main` re-measured this tick at nine —
  unchanged — and the API reports `mergeable=MERGEABLE`; no sync commit
  is owed, merge order stays the supervisor's. File overlap re-measured
  from the trees this tick (`git diff --name-only` both sides, `comm
  -12`): `eb3ef56..origin/main` touches only `DECISIONS/` (D-0007,
  D-0008, D-0009, D-0019, D-0020) and `NEXT/` (checks-failing-10,
  issue-2) — seven files — and its intersection with this branch's
  20-file changed set is empty.
- Runtime wiring: `StubDetector` is still the runtime detector
  (`scheduler.rs:53` "pub trait Detector: Send {", `scheduler.rs:60`
  "pub struct StubDetector {", instantiated at `scheduler.rs:199`
  "let mut detector = StubDetector::default();" — all three coordinates
  re-read with `git grep` this tick), and `SourceAgent` /
  `analyze_batch` have zero references outside `agent.rs` — measured on
  this branch AND on `origin/main` (`git grep` over the remote ref this
  tick: every hit on either side is inside `agent.rs`). `AgentDetector`
  — PR #23's seam — still has zero hits on `origin/main` (rc=1),
  re-confirming the deferrals' owner has not landed. The outage buffer,
  the `estimate_tokens` consolidation and the batcher/boundary
  reconciliation stay owed to the unit that wires the runtime; "do not
  build unused" stands.
- The deferrals' owner is still in flight but has not landed: PR #23
  (issue #4) now reads head `788eeb7` (tick-16 read `8f9034c`),
  `state=OPEN`, `mergeStateStatus=BLOCKED`, `mergeable=MERGEABLE`,
  `reviews: []`, `reviewDecision` empty — and its CI `test` on the head
  is SUCCESS (run 53320647581, completed 2027-01-02T15:55:03Z).
  `origin/main` carries none of it; the deferrals stay with that unit.
- Both `estimate_tokens` copies still present: `agent.rs:65` "pub fn
  estimate_tokens(text: &str) -> usize {" and `llm/mod.rs:116` "pub fn
  estimate_tokens(text: &str) -> u64 {" — re-read this tick.
- The batcher single-line exception still at `agent.rs:73` "A single
  line over budget alone still forms its own batch"; D-0031's boundary
  is still the last gate (the redaction pass applies inside
  `OpenAiClient::chat` at `llm/openai.rs:46` "let (system, user) = if
  redaction_applies(&self.provider) {" — re-read this tick), so the
  policy tension is recorded, not live.
- D-0013's agent-side redaction pass still at `agent.rs:147` "if
  self.provider.redact.unwrap_or(true) {" — still redundant with the
  client boundary, still left to a dedicated unit, not required for any
  PR to land.
- Issue #20 still OPEN from the API (`closedAt: null`) — separate
  UI-only work with its own ticket. Issue #8 still OPEN (`closedAt:
  null`) and its comment thread is still empty (read this tick via
  `abox issue-comments`: `{"comments":[],"number":8}`): no new human
  verdict or directive since the tick-1 body.
- The exit criterion (clean-VM install) remains an operator action;
  this box runs as uid 1000 (`id -u` this tick) — no root, no systemd
  session — so nothing here narrows the constraint further.
- PR #18 read back from the API before push: OPEN, head `6d91e1d`, CI
  `test` SUCCESS on the head (run 53319227890, completed
  2027-01-02T15:43:01Z), `reviews: []`, `reviewDecision` empty,
  `mergeStateStatus: BLOCKED`, `mergeable=MERGEABLE`. The
  review-request read (`abox pr-review-requests`) shows `users: []`
  and the `workers` team holding the request — the same hold ticks
  6-16 recorded; an empty `reviewDecision` is not "nobody was ever
  asked". The reviewer ask stays the supervisor's path. Title and body
  still carry the tick-1 wording; both edit routes remain blocked by
  the broker shim (tick-4's measurement stands, not re-probed because
  a probe that succeeded would edit state this unit may not), so the
  PR comments remain the live state record.
- Open-PR sweep this tick (`gh pr list --state open`): five open PRs
  (#14, #17, #18, #19, #23), every `reviewDecision` empty — none
  approved, none merged ahead of this branch.
- Gate: `make verify` green on this tick's tree (docs-only change) —
  rc=0 across fmt-check, clippy `-D warnings` and the full workspace
  test suite.
- This tick adds this page section, the dated note under "What is
  still owed", and one PR comment; no code changed, no decision
  allocated — re-verifying recorded deferrals against live state is not
  a new judgement call (tick-4 set the precedent, ticks 5-16 repeated
  it).
- Finding for the supervisor, reinforced: this is the SEVENTEENTH
  consecutive tick dispatched with a premise this page's own verdicts
  refute. The dispatch reads the "What is still owed" heading as
  outstanding unit work on this branch; those items are deliberate
  deferrals owned by the operator, by issue #20, or by the
  runtime-wiring unit (PR #23, still open, CI green at its head
  `788eeb7`). This tick's only in-page change is the dated note under
  that heading, placed where the misreading happens. The branch's code
  scope is complete and lands pending the supervisor's merge and the
  operator's clean-VM exit criterion; there is no further unit work
  here until then.

## Tick-18 re-verification (2027-01-02, unit `continue_branch:18`)

This tick's dispatch premise — that this page still declares outstanding
unit work at the current head — contradicted the page's own
tick-4/5/6/7/8/9/10/11/12/13/14/15/16/17 verdicts. Per the standing rule
neither side is authoritative, so every carried claim was re-measured
against live state before this edit. Verdict: the tick-17 verdict holds
at head `a0de822` — no unit work is outstanding on this branch, and
every owed-list item above remains a deliberate deferral owned by
another unit or by the operator, each still measuring as owed:

- The head moved since tick-17's verification only by tick-17's own
  page commit: HEAD `a0de822` = `origin/issue-8` (fetched with `git
  fetch --prune origin` this tick); tick-17 verified at `6d91e1d`, and
  `a0de822` is the docs-only page commit that followed (`git log
  --oneline 6d91e1d..HEAD` is that one commit, touching only
  `NEXT/issue-8.md`) — the same pattern tick-5 recorded at `b79fad8`.
  `origin/main` still `4275cc7`, merge-base still `eb3ef56`, `git
  rev-list --count eb3ef56..origin/main` re-measured this tick at nine —
  unchanged — and the API reports `mergeable=MERGEABLE`; no sync commit
  is owed, merge order stays the supervisor's. File overlap re-measured
  from the trees this tick (`git diff --name-only` both sides, `comm
  -12`): `eb3ef56..origin/main` touches only `DECISIONS/` (D-0007,
  D-0008, D-0009, D-0019, D-0020) and `NEXT/` (checks-failing-10,
  issue-2) — seven files — and its intersection with this branch's
  20-file changed set is empty.
- Runtime wiring: `StubDetector` is still the runtime detector
  (`scheduler.rs:53` "pub trait Detector: Send {", `scheduler.rs:60`
  "pub struct StubDetector {", instantiated at `scheduler.rs:199`
  "let mut detector = StubDetector::default();" — all three coordinates
  re-read with `sed` this tick), and `SourceAgent` / `analyze_batch`
  have zero references outside `agent.rs` — measured on this branch AND
  on `origin/main` (`git grep` over the remote ref this tick: rc=1 on
  both sides after filtering `agent.rs` hits). `AgentDetector` — PR
  #23's seam — still has zero hits on `origin/main` (rc=1),
  re-confirming the deferrals' owner has not landed. The outage buffer,
  the `estimate_tokens` consolidation and the batcher/boundary
  reconciliation stay owed to the unit that wires the runtime; "do not
  build unused" stands.
- The deferrals' owner is still in flight but has not landed: PR #23
  (issue #4) now reads head `d31521f` (tick-17 read `788eeb7`),
  `state=OPEN`, `mergeStateStatus=BLOCKED`, `mergeable=MERGEABLE`,
  `reviews: []`, `reviewDecision` empty — and its CI `test` on the head
  is SUCCESS (run 53324520591, completed 2027-01-02T16:27:04Z).
  `origin/main` carries none of it; the deferrals stay with that unit.
- Both `estimate_tokens` copies still present: `agent.rs:65` "pub fn
  estimate_tokens(text: &str) -> usize {" and `llm/mod.rs:116` "pub fn
  estimate_tokens(text: &str) -> u64 {" — re-read this tick.
- The batcher single-line exception still at `agent.rs:73` "A single
  line over budget alone still forms its own batch"; D-0031's boundary
  is still the last gate (the redaction pass applies inside
  `OpenAiClient::chat` at `llm/openai.rs:46` "let (system, user) = if
  redaction_applies(&self.provider) {" — re-read this tick), so the
  policy tension is recorded, not live.
- D-0013's agent-side redaction pass still at `agent.rs:147` "if
  self.provider.redact.unwrap_or(true) {" — still redundant with the
  client boundary, still left to a dedicated unit, not required for any
  PR to land.
- Issue #20 still OPEN from the API (`closedAt: null`) — separate
  UI-only work with its own ticket. Issue #8 still OPEN (`closedAt:
  null`) and its comment thread is still empty (read this tick via
  `abox issue-comments`: `{"comments":[],"number":8}`): no new human
  verdict or directive since the tick-1 body.
- The exit criterion (clean-VM install) remains an operator action;
  this box runs as uid 1000 (`id -u` this tick) — no root, no systemd
  session — so nothing here narrows the constraint further.
- PR #18 read back from the API before push: OPEN, head `a0de822`, CI
  `test` SUCCESS on the head (run 53322856798, completed
  2027-01-02T16:13:26Z), `reviews: []`, `reviewDecision` empty,
  `mergeStateStatus: BLOCKED`, `mergeable=MERGEABLE`. The
  review-request read (`abox pr-review-requests`) shows `users: []`
  and the `workers` team holding the request — the same hold ticks
  6-17 recorded; an empty `reviewDecision` is not "nobody was ever
  asked". The reviewer ask stays the supervisor's path. Title and body
  still carry the tick-1 wording; both edit routes remain blocked by
  the broker shim (tick-4's measurement stands, not re-probed because
  a probe that succeeded would edit state this unit may not), so the
  PR comments remain the live state record.
- Open-PR sweep this tick (`gh pr list --state open`): five open PRs
  (#14, #17, #18, #19, #23), every `reviewDecision` empty — none
  approved, none merged ahead of this branch.
- This tick adds this page section and one PR comment; no code changed,
  no decision allocated — re-verifying recorded deferrals against live
  state is not a new judgement call (tick-4 set the precedent, ticks
  5-17 repeated it).
- Finding for the supervisor, reinforced: this is the EIGHTEENTH
  consecutive tick dispatched with a premise this page's own verdicts
  refute. The dispatch reads the "What is still owed" heading as
  outstanding unit work on this branch; those items are deliberate
  deferrals owned by the operator, by issue #20, or by the
  runtime-wiring unit (PR #23, still open, CI green at its head
  `d31521f`). The branch's code scope is complete and lands pending the
  supervisor's merge and the operator's clean-VM exit criterion; there
  is no further unit work here until then.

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
- The unit's hardening set is the ticket's (D-0036): do not add call
  filters, address-family restrictions or `ProtectHome` from this repository
  — none is verifiable here, and a wrong one breaks egress or an
  operator-chosen source. Do not drop `ReadWritePaths`: `ProtectSystem=strict`
  without it leaves the state dir unwritable on semantics this repo cannot
  measure.
- `install.sh` keeps its verify-then-start contract (D-0037): never exit 0
  over a monitor that is not verified running, and never touch an existing
  config. The starter config's `[state] path` must stay pointed at
  `/var/lib/log-omen` — the unit's `ProtectSystem=strict` makes every other
  path read-only, and the binary's default state path resolves under the
  service user's home.
- The README's claims are measured claims (D-0038): before adding a feature
  sentence, grep the tree for the mechanism. The five false claims this pass
  removed each survived a review cycle by being plausible.