# log-omen

An AI-backed log monitor for Linux. It reads the logs your machine already
writes, filters out the noise, asks an LLM about what is left — and tells you,
over Telegram, when what is left means **data loss, data exposure or
downtime**.

It watches for software failures, hardware faults, misconfigurations, malware
and system intrusions. Learning which lines are noise — and stopping payment
for them — is the designed next step (PLAN.md §2.4). It never rescans a log
it has already read.

## Features

- **Incremental by construction** — per-source checkpoints (inode, offset,
  journal cursor); rotation-aware; resumes exactly where it stopped, across
  restarts and crashes.
- **Noise suppression** — built-in structural filters: severity floors, dedup
  windows, and builtin rules for the chatty bookkeeping (pam sessions, systemd
  unit lifecycle, CRON, sshd preauth). The designed next step is *learned*
  rules (PLAN.md §2.4): agents propose filters for recurring noise, the
  operator promotes them from the UI — and they can never hide error-and-above
  lines.
- **LLM detection, local or remote** — any OpenAI-compatible server
  (Ollama, llama.cpp, vLLM, OpenAI, a gateway), configured in the config file
  (`[[llm.provider]]`); keys live in the `0600` config or the environment, and
  credential-shaped strings in log lines are masked before egress to a remote
  provider.
- **Per-source sub-agents** — each log source gets its own analysis agent with
  its own context, budget and provider.
- **Telegram alerting** — `critical`/`emergency` findings, or anything whose
  impact is data loss, exposure or downtime, are pushed to your chat; deduped
  per incident. `POST /api/alerts/test` proves the wiring end to end (the UI
  button is owed — issue #20).
- **Self-target guard** — a finding that references log-omen's own footprint
  (state dir, config, unit, binary, process tag) is badged in the UI and
  marked in alerts: flagged for the operator, never auto-acted.
- **Local web UI** — vanilla JavaScript web components with Shadow DOM, zero
  runtime dependencies, embedded in the binary. Live findings over SSE.
  Binds to localhost by default.

## Architecture at a glance

```
sources ─▶ tail engine ─▶ filter pipeline ─▶ analysis agents ─▶ findings ─▶ alerts
(journal,     (checkpoints,    (rules, dedup,    (per-source LLM,     (Telegram,   │
 files)        rotation)        severity floor)   JSON verdicts)       routing)    ▼
                                                    web UI ◀── REST + SSE ◀────────┘
```

Full architecture, milestones and the decision log: [`PLAN.md`](PLAN.md).

## Quick start (development)

Requirements: Rust stable (rustup), `make`. On a real box the monitor also
needs read access to the journal and `/var/log` (groups `systemd-journal`,
`adm`), or root.

```sh
make build          # cargo build
make run            # run against the default config (~/.config/log-omen/config.toml)
make verify         # fmt check + clippy (-D warnings) + tests — keep it green
```

The binary's verbs: `log-omen run` (the daemon), `log-omen check-config`
(validate a config and print a masked summary; exits nonzero on error),
`log-omen version`.

Open http://127.0.0.1:8787 — the UI is served by the same binary.

### Configuration

TOML, mode `0600`, at `~/.config/log-omen/config.toml` (dev) or
`/etc/log-omen/config.toml` (packaged). Secrets may alternatively come from
the environment: `LOGOMEN_KEY_<PROVIDER>` for LLM keys,
`LOGOMEN_TELEGRAM_TOKEN` for the bot token. Env wins over file.

```toml
[server]
listen = "127.0.0.1:8787"

[[source]]
name = "auth"
kind = "file"
path = "/var/log/auth.log"

[[source]]
name = "journal"
kind = "journald"

[llm]
default_provider = "local"

[[llm.provider]]
name = "local"
base_url = "http://127.0.0.1:11434/v1"
model = "llama3.1"
# api_key = ""            # omit for auth-less local servers

[telegram]
# chat_id = "123456789"
min_severity = "critical"

[filter]
dedup_window_secs = 300
```

On this milestone the config is file-driven: the UI has no settings write
surface yet (PLAN.md §4, M4 owes the round-trip).

## First run: finding your sources

The monitor reads what it is pointed at; there is no auto-discovery. Two
kinds of source:

- **journald** — the journal, available out of the box on any systemd box.
  The packaged service reads it through the `systemd-journal` group
  (`install.sh` grants it); a dev run needs the group for your user, or
  root.
- **file** — any log file, by path. Pick the ones that matter on your
  distro (`/var/log/auth.log` or `/var/log/secure`, `/var/log/syslog` or
  `/var/log/messages`, your application's own logs); the packaged service
  reads them through the `adm` group.

Add them under `[[source]]` in the config, then verify before starting:

```sh
log-omen check-config --config /etc/log-omen/config.toml
```

It validates every source (a name, and a path for file sources) and prints
a masked summary — nonzero exit on any error.

## The web UI

Open http://127.0.0.1:8787 (or your configured `listen`). Zero runtime
dependencies, embedded in the binary, vanilla web components with Shadow
DOM:

- **Status bar** — the server's version and uptime, and the connection
  state: the page subscribes to the SSE wire (`/api/events`) and marks
  itself connected on each heartbeat (15 s), disconnected on error.
- **Findings list** — newest first, from the state store, refreshed on each
  heartbeat. Each finding card carries its category, severity, impact,
  summary, evidence and recommended action — and a **self-target badge**
  when the finding references log-omen's own files (state dir, config,
  unit, binary, process tag): such findings are flagged for the operator
  and never auto-acted.
- The list stays empty until the detection loop is wired to a provider at
  runtime — the agent machinery has landed (PLAN.md §4, M3 slice) and the
  runtime wiring is owed work. Until then the monitor's work is visible in
  its logs (`RUST_LOG=log_omen=debug` traces each batch reaching the
  detection stage) and in the state DB's checkpoints.

## Alert trust: the test-send

Before relying on the alert path, prove it end to end. With Telegram
configured (`[telegram] chat_id`, and the bot token via
`LOGOMEN_TELEGRAM_TOKEN` or the config), fire the test-send:

```sh
curl -X POST http://127.0.0.1:8787/api/alerts/test
```

- `200 {"ok": true}` — the probe message landed in your chat: token, chat
  id and egress all work.
- `503` — no sink configured; the refusal names what to set. Delivering a
  "success" without delivering would be a lie, so it refuses.
- `502` — the sink failed; the body carries the error, token-free by
  construction.

The UI button that would drive this is owed work (issue #20); the endpoint
is the contract, and it is wire-proven in `tests/telegram_alerts.rs`.

## Dev mode: run against fixtures

The repo carries a syslog fixture (`crates/log-omen/tests/fixtures/syslog.sample`).
Point a source at it and run:

```sh
cat > /tmp/log-omen-dev.toml <<'EOF'
[server]
listen = "127.0.0.1:8787"

[[source]]
name = "sample"
kind = "file"
path = "crates/log-omen/tests/fixtures/syslog.sample"
EOF

make build
./target/debug/log-omen run --config /tmp/log-omen-dev.toml
# — or copy the file to ~/.config/log-omen/config.toml and use `make run`
```

The monitor tails the fixture, applies the filter pipeline, and checkpoints
incrementally — it never rescans what it read. Restart it: the checkpoint
resumes where it stopped. `crates/log-omen/tests/fixtures/noise-corpus.log`
is the noise-corpus benchmark's input (M2's spend guard), not a runtime
fixture.

## Install (a real box)

`sudo ./install.sh` — on a clean Linux box with systemd. What it does, in
order:

- resolves the binary: `--binary PATH` if given, else a cargo release
  build, else a clear refusal (no downloads);
- creates the dedicated `log-omen` system user — groups `systemd-journal`
  and `adm`, nothing else — plus `/var/lib/log-omen` (state, `0750`) and
  `/etc/log-omen` (config);
- writes a starter `/etc/log-omen/config.toml` (`0600`, loopback bind,
  journald source) only when none exists; an existing config is never
  touched;
- installs the binary to `/usr/local/bin/log-omen` and
  `packaging/systemd/log-omen.service` as a system unit: empty
  `CapabilityBoundingSet`, `ProtectSystem=strict` with the state dir the
  only writable path, `NoNewPrivileges`, restart on failure;
- verifies before claiming success: `check-config` as the service user,
  then enable, start, and an `is-active` confirmation. A failed start is a
  failed install — the journal excerpt is printed and the script exits
  nonzero.

The script prints a firewall note for the web bind: loopback needs no rule;
a non-loopback bind is refused at startup without an auth token, and the
port must then be opened in the firewall deliberately.

## Security notes

- The monitor runs as a dedicated system user with read-only access to logs.
- API keys and the Telegram token live in the `0600` config file or the
  environment (`LOGOMEN_KEY_<PROVIDER>`, `LOGOMEN_TELEGRAM_TOKEN`);
  `check-config` prints a masked summary, never the values.
- The web UI binds to loopback by default; a non-loopback bind requires an
  auth token and is refused without one.
- Credential-shaped strings in log lines are masked before egress to remote
  LLM providers.
- The packaged systemd unit runs with an empty capability set,
  `ProtectSystem=strict` (the state dir the one writable path) and
  `NoNewPrivileges` — see `packaging/systemd/log-omen.service`.

## Delivery

Work on this repository is driven by a [delivery-factory](https://github.com/vicowa-botworks/delivery-factory)
instance: file an issue, the factory implements it and opens a PR, humans hold
the reviews, the factory merges when everything is green and approved.

## Status

Pre-1.0, in active development through the delivery factory. Milestones land
as slices: [`PLAN.md`](PLAN.md) §4 is the standing table of what each
milestone owes, and every design decision is filed under `DECISIONS/`.

## License

MIT — see [LICENSE](LICENSE).