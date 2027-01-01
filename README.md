# log-omen

An AI-backed log monitor for Linux. It reads the logs your machine already
writes, filters out the noise, asks an LLM about what is left — and tells you,
over Telegram, when what is left means **data loss, data exposure or
downtime**.

It watches for software failures, hardware faults, misconfigurations, malware
and system intrusions. It learns which lines are noise and stops paying to
read them. It never rescans a log it has already read.

## Features

- **Incremental by construction** — per-source checkpoints (inode, offset,
  journal cursor); rotation-aware; resumes exactly where it stopped, across
  restarts and crashes.
- **Noise suppression, two ways** — built-in structural filters (severity
  floors, dedup windows) plus *learned* rules: the analysis agents propose
  filters for recurring noise, with evidence, and the operator promotes them
  from the UI. Learned rules can never hide error-and-above lines.
- **LLM detection, local or remote** — any OpenAI-compatible server
  (Ollama, llama.cpp, vLLM, OpenAI, a gateway). Providers are configured in
  the web UI; API keys are write-only and never leave the box in the clear.
- **Per-source sub-agents** — each log source gets its own analysis agent with
  its own context, budget and provider; a correlation agent ties findings
  across sources together.
- **Telegram alerting** — `critical`/`emergency` findings, or anything whose
  impact is data loss, exposure or downtime, are pushed to your chat; deduped
  per incident, with a test-send button in the UI.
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

Everything above is also editable from the web UI once running.

## Security notes

- The monitor runs as a dedicated system user with read-only access to logs.
- API keys and the Telegram token are stored `0600`, are **write-only** through
  the API (the UI shows a mask), and are redacted from logs, findings and
  prompts before anything is sent to a remote provider.
- The web UI binds to loopback by default; a non-loopback bind requires an
  auth token and is refused without one.
- Credential-shaped strings in log lines are masked before egress to remote
  LLM providers.

## Delivery

Work on this repository is driven by a [delivery-factory](https://github.com/vicowa-botworks/delivery-factory)
instance: file an issue, the factory implements it and opens a PR, humans hold
the reviews, the factory merges when everything is green and approved.

## Status

M0 — scaffold. See [`PLAN.md`](PLAN.md) §4 for the milestone table.

## License

MIT — see [LICENSE](LICENSE).