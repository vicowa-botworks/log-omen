# log-omen — decision log

Product decisions for this repository, `D-NNNN` ids allocated by the harness
allocator (`next-decision-id.sh`) — never numbered by eye.

Provenance: `D-0001`..`D-0006` below are seeded from `PLAN.md` §5, which
remains the canonical statement of the architecture they fixed; the full
argument for each lives there and in the M0 pull request (#1) that landed
them. From `D-0007` on, this file is the live log: new entries are filed
one-per-file under `DECISIONS/` (the allocator's `EMITS` line names the
destination), and each entry is committed in the same commit as the change
it decides, with a `Decision: D-NNNN` trailer on that commit.

Harness/delivery decisions (factory/, `.opencode/`, the timer) use `H-` ids
and live in the factory harness tree, not here.

## D-0001 — Rust, single binary, tokio async

Rationale: one deployable artifact for a daemon that must run on the box it
watches; async fits fan-out over sources and providers. (PLAN.md §5)

## D-0002 — SQLite (bundled) for all state: checkpoints, findings, rules, providers

Rationale: durability across crashes, transactional checkpoint writes, one
file, no server process. JSON files lose under concurrent UI reads; a server
DB is one process too many. (PLAN.md §5)

## D-0003 — OpenAI-compatible HTTP only; no vendor SDKs

Rationale: local and remote servers converge on that API; an SDK per vendor
is a dependency tax for no capability. (PLAN.md §5)

## D-0004 — UI: vanilla JS web components + Shadow DOM, embedded via rust-embed, no build step, zero runtime dependencies

Rationale: the UI runs on the machine being watched — it must load even when
things are bad. (PLAN.md §5)

## D-0005 — Secrets: 0600 config + env override, write-only through the API, redacted from all egress

Rationale: the monitor reads logs full of credentials; it must not become
one. (PLAN.md §5)

## D-0006 — Learned filters can never suppress severity ≥ err; every rule change is journaled

Rationale: a noise filter that hides the incident is worse than noise.
(PLAN.md §5)
## D-0021 — The live feed is a broadcast bus with emission in the store mutator, not per-caller hooks or store polling

- Question: M4 (issue #5) must stream runtime state to the embedded UI over
  SSE: new findings, status changes, rule proposals. Where do events
  originate, and how do they reach the stream — specifically, how does a
  finding persisted by the M3 detection loop (issue #4, not yet landed)
  surface live without rewiring the web layer when it merges?
- Options: the SSE handler polls the store and diffs it per connection | each
  producer emits at its own call site (scheduler, detection loop, future
  mutators) | an in-process `tokio::sync::broadcast` bus owned by the
  runtime, with emission living in the store's mutator (`State::insert_finding`)
  and the SSE endpoint subscribing to it
- Chose: an in-process `tokio::sync::broadcast` bus owned by the runtime, with
  emission living in the store's mutator (`State::insert_finding`) and the SSE
  endpoint subscribing to it — concretely: `events::EventBus` (capacity 64) is
  constructed in `main` and handed to both `State::open_with_events` and
  `web::serve`; `/api/events` streams bus frames (`finding_new` now;
  `finding_status_changed` and `rule_proposed` fixed as shapes for #4 and M6)
  plus a 15s heartbeat, and a lagged subscriber receives a `resync` frame
  instead of silent gaps.
- Why: handler-side polling cannot express events that have no row (status
  changes, rule proposals) and re-reads the store per connection under N UIs;
  per-caller emission is a discipline that fails on the first miss — this
  repo's own lifecycle design puts mutation hooks in the single mutator for
  exactly that reason. Broadcast `send` is synchronous and non-blocking, which
  fits the sync mutex-held `State`, and per-receiver lag is surfaced at `recv`
  time, so a slow UI re-fetches instead of silently missing events. With
  emission in the mutator, #4's detection loop gets the live feed for free: it
  persists through the same `insert_finding`, and no web-layer rewiring is
  needed when it merges. Measured on tokio 1.55: `send` never blocks the
  producer; a receiver that falls behind its backlog gets
  `TryRecvError::Lagged` first, then the still-buffered events (events.rs
  test).
- Checkpoint: 580b4b44cca5b30366e3e61b132b4ef72d5b9ea1
- Effect: crates/log-omen/src/events.rs (new: `RtEvent` + `EventBus`, four
  unit tests), crates/log-omen/src/state.rs (`events` field,
  `open_with_events`, emission in `insert_finding`, bus test),
  crates/log-omen/src/web/api.rs (`/api/events` streams the bus:
  `next_frame`, resync-on-lag, heartbeat; three unit tests),
  crates/log-omen/src/web/mod.rs (`WebState.events`, `serve` takes the bus),
  crates/log-omen/src/main.rs (one bus, both ends),
  crates/log-omen/src/lib.rs (module map), crates/log-omen/tests/live_feed.rs
  (new: wire proof that a persisted finding arrives as `finding_new` and in
  `/api/findings`).
