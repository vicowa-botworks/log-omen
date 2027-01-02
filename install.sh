#!/usr/bin/env bash
# log-omen — install script for a clean Linux box.
#
# Issue #8 scope item 5, PLAN.md §6. The contract (what it does, in what
# order, and what counts as success) is decided in DECISIONS/D-0037.md:
#
#   ./install.sh [--binary PATH]
#
# Runs as root. Resolves the binary (--binary, else a cargo release build,
# else a clear refusal), creates the dedicated log-omen system user
# (systemd-journal + adm groups when present) and the state/config
# directories, writes a starter /etc/log-omen/config.toml (0600) only when
# none exists, installs the binary and packaging/systemd/log-omen.service,
# then verifies: check-config as the service user, enable, start, and an
# is-active confirmation. A failed start is a failed install — the script
# never claims success over a monitor that is not running.
set -euo pipefail

usage() {
    cat >&2 <<'EOF'
usage: install.sh [--binary PATH]

Installs log-omen as a systemd system service on this box:
  --binary PATH   use an already-built log-omen binary instead of building
                  one with cargo (release profile).

Runs as root. Creates the dedicated log-omen user (systemd-journal + adm
groups when present), /var/lib/log-omen and /etc/log-omen, writes a
starter /etc/log-omen/config.toml (0600) only when none exists, installs
the binary to /usr/local/bin/log-omen and the unit from
packaging/systemd/log-omen.service, then verifies with check-config,
enables, starts, and confirms the unit is active. A failed start fails
the install. Prints a firewall note for the web bind at the end.
EOF
}

BINARY=""
while [ $# -gt 0 ]; do
    case "$1" in
        --binary)
            [ $# -ge 2 ] || {
                echo "error: --binary needs a path" >&2
                exit 2
            }
            BINARY="$2"
            shift 2
            ;;
        --binary=*)
            BINARY="${1#--binary=}"
            shift
            ;;
        -h | --help)
            usage
            exit 0
            ;;
        *)
            echo "error: unknown argument: $1" >&2
            usage
            exit 2
            ;;
    esac
done

if [ "$(id -u)" -ne 0 ]; then
    echo "error: run as root (sudo ./install.sh)" >&2
    exit 1
fi

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
UNIT_SRC="$REPO_ROOT/packaging/systemd/log-omen.service"
BIN_DST=/usr/local/bin/log-omen
CONF_DIR=/etc/log-omen
CONF_FILE="$CONF_DIR/config.toml"
STATE_DIR=/var/lib/log-omen
SVC_USER=log-omen
UNIT_NAME=log-omen.service

# --- 1. the binary ---------------------------------------------------------
if [ -z "$BINARY" ]; then
    if command -v cargo >/dev/null 2>&1; then
        echo "==> building the release binary (cargo)"
        (cd "$REPO_ROOT" && cargo build --workspace --release)
        BINARY="$REPO_ROOT/target/release/log-omen"
    else
        echo "error: no cargo on this box and no --binary given." >&2
        echo "       build log-omen elsewhere and rerun: ./install.sh --binary PATH" >&2
        exit 1
    fi
fi
if [ ! -f "$BINARY" ] || [ ! -x "$BINARY" ]; then
    echo "error: binary not usable: $BINARY" >&2
    exit 1
fi

# --- 2. user + directories ---------------------------------------------------
if id -u "$SVC_USER" >/dev/null 2>&1; then
    echo "==> user $SVC_USER already exists; leaving it alone"
else
    NOLOGIN=/usr/sbin/nologin
    [ -x "$NOLOGIN" ] || NOLOGIN=/bin/false
    echo "==> creating the system user $SVC_USER"
    useradd --system --home "$STATE_DIR" --shell "$NOLOGIN" "$SVC_USER"
fi
# The monitor reads the journal and /var/log and nothing else (PLAN.md §3):
# these two groups are the whole grant.
for grp in systemd-journal adm; do
    if getent group "$grp" >/dev/null 2>&1; then
        usermod -aG "$grp" "$SVC_USER"
    else
        echo "warning: group $grp does not exist on this box; skipping it" >&2
    fi
done
echo "==> ensuring the state and config directories"
install -d -o "$SVC_USER" -g "$SVC_USER" -m 0750 "$STATE_DIR"
install -d -o "$SVC_USER" -g "$SVC_USER" -m 0755 "$CONF_DIR"

# --- 3. config ---------------------------------------------------------------
if [ -e "$CONF_FILE" ]; then
    echo "==> $CONF_FILE exists; leaving it untouched"
else
    echo "==> writing the starter $CONF_FILE (0600)"
    cat >"$CONF_FILE" <<'EOF'
# log-omen starter config, written by install.sh. Safe to edit; the web UI
# shows the monitor's view of it once running. Add [[source]] entries for
# the files you want watched, then verify:
#   log-omen check-config --config /etc/log-omen/config.toml
[server]
listen = "127.0.0.1:8787"

[state]
path = "/var/lib/log-omen/log-omen.db"

[[source]]
name = "journal"
kind = "journald"
EOF
    chown "$SVC_USER:$SVC_USER" "$CONF_FILE"
    chmod 0600 "$CONF_FILE"
fi

# --- 4. binary + unit --------------------------------------------------------
if [ ! -f "$UNIT_SRC" ]; then
    echo "error: unit file missing: $UNIT_SRC" >&2
    exit 1
fi
echo "==> installing $BIN_DST and the systemd unit"
install -m 0755 -o root -g root "$BINARY" "$BIN_DST"
install -m 0644 -o root -g root "$UNIT_SRC" "/etc/systemd/system/$UNIT_NAME"
systemctl daemon-reload
systemctl enable "$UNIT_NAME" >/dev/null

# --- 5. verify + start -------------------------------------------------------
if ! command -v runuser >/dev/null 2>&1; then
    echo "error: runuser (util-linux) is required to verify as the service user" >&2
    exit 1
fi
echo "==> check-config as $SVC_USER (the config the service will read)"
if ! runuser -u "$SVC_USER" -- "$BIN_DST" check-config --config "$CONF_FILE"; then
    echo "error: check-config failed — the service would not start with this config" >&2
    exit 1
fi

echo "==> starting $UNIT_NAME"
systemctl start "$UNIT_NAME"
if ! systemctl is-active --quiet "$UNIT_NAME"; then
    echo "error: $UNIT_NAME did not become active; the journal follows:" >&2
    journalctl -u "$UNIT_NAME" -n 20 --no-pager || true
    exit 1
fi

echo
echo "install OK: log-omen is running — http://127.0.0.1:8787"
echo
echo "Firewall note (web bind): the UI binds loopback by default and needs"
echo "no firewall rule. If [server] listen is changed to a non-loopback"
echo "address, the binary refuses to start without an auth_token, and the"
echo "port must also be opened in the firewall (ufw allow <port>/tcp or the"
echo "firewalld equivalent) — and only to the hosts that should see it."
echo "After editing the config: log-omen check-config --config $CONF_FILE"
echo "then restart the unit."