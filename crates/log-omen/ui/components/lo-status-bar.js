// <lo-status-bar> — connection + monitor state. Shadow DOM, scoped styles.

const template = document.createElement("template");
template.innerHTML = `
  <style>
    :host { display: flex; gap: 1rem; align-items: center; padding: .5rem 1rem;
            border-bottom: 1px solid #2a3142; font-size: .85rem; }
    .dot { width: .6rem; height: .6rem; border-radius: 50%; display: inline-block; }
    .ok { background: var(--lo-ok, #69db7c); }
    .bad { background: var(--lo-crit, #ff6b6b); }
    .meta { color: var(--lo-muted, #8b93a7); }
    .grow { flex: 1; }
  </style>
  <span class="dot" id="dot"></span>
  <span id="state">connecting…</span>
  <span class="grow"></span>
  <span class="meta" id="version"></span>
  <span class="meta" id="uptime"></span>
`;

export class LoStatusBar extends HTMLElement {
  connectedCallback() {
    if (this.shadowRoot) return;
    const root = this.attachShadow({ mode: "open" });
    root.appendChild(template.content.cloneNode(true));
    this._dot = root.getElementById("dot");
    this._state = root.getElementById("state");
    this._version = root.getElementById("version");
    this._uptime = root.getElementById("uptime");
  }

  set connected(v) {
    if (!this._dot) return;
    this._dot.className = "dot " + (v ? "ok" : "bad");
    this._state.textContent = v ? "connected" : "disconnected";
  }

  setStatus(status) {
    if (this._version) this._version.textContent = status.version ?? "";
    if (this._uptime && status.uptime_secs != null) {
      this._uptime.textContent = `up ${status.uptime_secs}s`;
    }
  }
}

customElements.define("lo-status-bar", LoStatusBar);