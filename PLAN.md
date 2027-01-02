# log-omen — plan

A proactive log monitor for Linux. It tails the machine's logs, filters out the
noise, asks an LLM about what is left, and pages a human (Telegram) when the
answer is "this can cost you data, expose it, or take the machine down".

This document is the north star: architecture, security posture, milestones and
the decision log. `README.md` is the operator-facing front door; this file is
for whoever builds and extends the system.

## 1. What it watches for

The detection surface, by threat class:

| Class        | Examples                                                                 |
|--------------|--------------------------------------------------------------------------|
| Software     | service crash loops, OOM kills, assertion failures, package errors        |
| Hardware     | disk I/O errors, SMART complaints, MCEs, thermal events, NIC link flap    |
| Misconfig    | failing mounts, denied access that repeats, cert expiry, resource limits  |
| Malware      | crypto-miner signatures, unexpected binaries in tmp, odd outbound bursts  |
| Intrusion    | ssh brute force, sudo storms, new uid-0 users, auditd denials             |

The LLM is the detector of last resort: cheap structural filters run first, so
the model only ever sees lines that survived noise suppression, dedup and
severity floors.

## 2. Architecture

One Rust binary, `log-omen`, async (tokio). Four planes:

```
 sources ──▶ tail engine ──▶ filter pipeline ──▶ analysis agents ──▶ findings
 (journald,      (checkpoints,     (rules, dedup,     (per-source,        │
  files)          rotation-aware)   severity floor)   LLM-backed)         ▼
                                                                     alert routing
                                                                        │
                                          web UI ◀── REST + SSE ◀── (Telegram)
```

### 2.1 Sources (`crates/log-omen/src/source/`)

Pluggable log sources, each independently configured:

- `journald` — reads the journal via `journalctl` (portable; no libsystemd
  bindings). Per-source filters: units, priorities, since-cursor.
- `file` — classic syslog-style files (`/var/log/auth.log`, `syslog`,
  `kern.log`, `dpkg.log`, …) plus any user-listed path or glob.
- `command` (later) — one-shot or streaming external producers, sandboxed.

Source discovery seeds the config on first run (what exists on *this* box),
then the operator curates it from the UI.

### 2.2 Tail engine (`crates/log-omen/src/tail.rs`)

Never rescans. Per source, a checkpoint records: file inode, byte offset, last
timestamp, journal cursor. On every poll the engine reads only
`inode == recorded inode, offset..` — and handles the rotation cases
explicitly:

- rename + create-new (logrotate copytruncate absent): finish the old inode
  from the recorded offset, then switch to the new inode from 0;
- truncate-in-place: offset beyond size ⇒ reset to 0, note the discontinuity;
- journal: cursor-resume, no re-read.

The checkpoint store is SQLite (see D-0002), written transactionally so a
crash cannot double-report or skip a range.

### 2.3 Filter pipeline (`crates/log-omen/src/filter.rs`)

Ordered stages, each cheap and inspectable:

1. **Parse/normalize** — timestamp, facility, severity, unit/process where the
   source provides it; raw line kept alongside.
2. **Severity floor** — per source, drop below a level (default: keep `info`
   and up only for files; journal keeps everything and lets stage 3 decide).
3. **Dedup window** — normalized-message fingerprint (template hash); N
   identical within window T collapse to one finding with a count.
4. **Rule filters** — `regex` or `contains` rules, each with: status
   (`proposed`/`active`/`retired`), hit count, last hit, sample lines, author
   (`builtin`/`learned`/`operator`). A line matched by an *active* rule never
   reaches the LLM.

### 2.4 Noise learning ("proactive filters")

The system must get quieter by itself. Each source's analysis agent periodically
(separate cadence from detection) asks its LLM to summarize the recurring
*low-value* patterns it saw in the recent window and to propose filter rules
for them — regex + justification + expected hit rate. Proposals land in the UI
as `proposed` rules with their evidence (sample lines, projected hit counts)
and are promoted by the operator, or auto-promoted above a hit-count threshold
when the operator has enabled auto-promote per source. Nothing is ever deleted:
retired rules stay for audit, and the UI can show what a rule would have
hidden (its samples).

Hard limits (policy, enforced in code):

- a learned rule may not match a line at severity ≥ `err`/`crit` — noise
  suppression can never swallow error-and-above evidence;
- every rule change is journaled (who/what/when, in SQLite) so suppression is
  always explainable after an incident.

### 2.5 Analysis agents (`crates/log-omen/src/agent.rs`)

Sub-agents, one per source, as bounded tokio tasks:

- each owns its working context: a rolling summary of its source, its learned
  noise patterns, its open findings, its token budget;
- batches of surviving lines go to the source's configured provider (§2.6);
- the agent answers in a fixed JSON schema (§2.7); malformed answers are
  retried once with the schema re-stated, then quarantined for review;
- a cross-source correlation agent (M6+) consumes findings from several
  agents to catch things only visible together (disk errors + service
  restarts, auth failures + new sudoers).

Concurrency and spend are capped per agent; a provider outage degrades to
"buffer + alert once", never to a retry storm.

### 2.6 LLM providers (`crates/log-omen/src/llm/`)

OpenAI-compatible only (D-0003): `POST {base_url}/chat/completions`. Named
providers, each `{base_url, model, api_key?, timeout, max_batch_tokens}`; a
default plus per-source overrides. Local servers (Ollama, llama.cpp, vLLM) and
remote ones (OpenAI, gateways) are the same code path — a local server with no
auth simply sets no key.

Key handling (security-critical):

- keys live in the config file with mode `0600`, owned by the service user,
  or in env vars (`LOGOMEN_KEY_<PROVIDER>`, `LOGOMEN_TELEGRAM_TOKEN`);
- env wins over file; the file is only written by the app itself;
- the REST API treats keys as **write-only**: set through `PUT`, never read
  back — the UI sees a mask (`••••last4`);
- keys never appear in logs, findings, prompts or error messages (redaction
  pass before anything leaves the process).

### 2.7 Detection contract (`crates/log-omen/src/detect.rs`)

Every LLM verdict is parsed into a `Finding`:

```json
{
  "is_anomaly": true,
  "category": "software|hardware|misconfig|malware|intrusion|other",
  "severity": "info|warning|critical|emergency",
  "summary": "one line",
  "evidence": ["source line refs"],
  "impact": "data-loss|exposure|downtime|none",
  "recommended_action": "…",
  "confidence": 0.0
}
```

Findings have a lifecycle in SQLite: `open → acknowledged → resolved |
dismissed`, with all evidence retained. Alert routing (§2.8) fires on the
lifecycle transitions, not on re-analysis.

### 2.8 Alerts (`crates/log-omen/src/alert/`)

Telegram first (the requirement): bot token + chat id configured in the UI,
`sendMessage` with Markdown summary, per-finding cooldown so one incident is
one message, and a `test` endpoint the UI exercises before you trust the
channel. Routing rule: `severity ≥ critical` **or** `impact ∈ {data-loss,
exposure, downtime}` ⇒ alert; everything else stays in the UI. Later: generic
webhook, then email — same routing decision, different sink.

### 2.9 Web server + UI (`crates/log-omen/src/web/`, `crates/log-omen/ui/`)

- axum; binds `127.0.0.1` by default, optional bearer token for LAN exposure;
- REST: `/api/status`, `/api/sources`, `/api/findings`, `/api/filters`,
  `/api/providers`, `/api/settings`, `/api/alerts/test`,
  `/api/events` (SSE: findings, status, new-rule proposals — the UI's live wire);
- the UI is embedded into the binary (rust-embed): one artifact, no asset
  server, versioned with the code.

UI rules (D-0004): vanilla JavaScript, ES modules, **zero runtime
dependencies**; every element is a web component with Shadow DOM and its own
scoped styles (`<lo-app>`, `<lo-finding-card>`, `<lo-source-list>`,
`<lo-filter-table>`, `<lo-provider-form>`, `<lo-settings>`). No build step —
the files served are the files committed.

## 3. Security posture

- runs as a dedicated `log-omen` system user; needs journal + /var/log read
  access (groups `systemd-journal`, `adm`) — nothing else;
- web UI localhost-first; any non-loopback bind requires an auth token and is
  refused at startup without one;
- prompt redaction: credential-shaped strings are masked before anything is
  sent to a *remote* provider (configurable; local providers may keep them);
- the monitor itself is a target: it writes only its state dir; findings that
  implicate log-omen's own files are flagged, not auto-acted;
- no shell-out with interpolated input anywhere (journalctl args are built as
  arrays); all external commands are fixed binaries.

## 4. Milestones

| #  | Scope                                                                                       | Exit criterion                                   |
|----|---------------------------------------------------------------------------------------------|--------------------------------------------------|
| M0 | scaffold: plan, readme, workspace, compiling skeleton, Makefile, CI, factory instance       | `make verify` green on a fresh clone              |
| M1 | tail engine + file & journald sources + SQLite checkpoints; `log-omen run`                   | fixture logs: incremental read, rotation, resume |
| M2 | filter pipeline: severity floor, dedup, rule engine, builtin rules                           | noise corpus: ≥90% suppressed, no error-line loss|
| M3 | LLM client + provider config + detection loop + findings store                               | fixture anomalies detected end-to-end            |
| M4 | web API + embedded UI shell + SSE live feed                                                  | UI shows live findings from a real run           |
| M5 | Telegram alerts + routing + test-send                                                        | critical fixture finding arrives in a test chat  |
| M6 | per-source sub-agents + learned-filter proposal loop + UI rule management                    | 24h run on a real box with shrinking LLM spend   |
| M7 | hardening: redaction, limits, systemd packaging, install script, docs                        | install on a clean VM, monitored for a week      |

M0 is this commit. Everything after is driven through the delivery factory:
issues filed here, PRs reviewed by a human, merges by the factory.

## 5. Decision log

One line each; the full argument lives in the PR that made it. From `D-0007`
on the live log is `DECISIONS.md` at the repository root (filed entries under
`DECISIONS/`); the six below were seeded into it verbatim.

- **D-0001** Rust, single binary, tokio async. Rationale: one deployable
  artifact for a daemon that must run on the box it watches; async fits
  fan-out over sources and providers.
- **D-0002** SQLite (bundled) for all state: checkpoints, findings, rules,
  providers. Rationale: durability across crashes, transactional checkpoint
  writes, one file, no server process. JSON files lose under concurrent UI
  reads; a server DB is one process too many.
- **D-0003** OpenAI-compatible HTTP only; no vendor SDKs. Rationale: local
  and remote servers converge on that API; an SDK per vendor is a dependency
  tax for no capability.
- **D-0004** UI: vanilla JS web components + Shadow DOM, embedded via
  rust-embed, no build step, zero runtime dependencies. Rationale: the UI runs
  on the machine being watched — it must load even when things are bad.
- **D-0005** Secrets: 0600 config + env override, write-only through the API,
  redacted from all egress. Rationale: the monitor reads logs full of
  credentials; it must not become one.
- **D-0006** Learned filters can never suppress severity ≥ err; every rule
  change is journaled. Rationale: a noise filter that hides the incident is
  worse than noise.

## 6. Operations

- systemd **system** unit `log-omen.service` (the monitor watches the whole
  box; it must outlive user sessions), dedicated user, `CapabilityBoundingSet`
  empty, `ProtectSystem=strict` + write only to its state dir;
- state dir: `/var/lib/log-omen` (package) or `~/.local/state/log-omen` (dev);
- config: `/etc/log-omen/config.toml` (package) or `~/.config/log-omen/config.toml`
  (dev), mode 0600;
- dev mode: `make run` — no privileges needed if you point sources at fixtures
  under `tests/fixtures/`;
- the delivery factory (~/factories/log-omen-factory, timer
  `log-omen-factory.timer`) drives issue→PR→merge for every issue filed in
  `vicowa-botworks/log-omen`; humans hold the reviews.

## 7. Open questions (file as issues when answered)

- journal access without `journalctl` shell-out (sd-journal crate viability);
- per-source token budgets: fixed or adaptive to provider pricing;
- multi-host aggregation (out of scope until single-box is solid);
- retention policy for findings and evidence (disk-bounded?).