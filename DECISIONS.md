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