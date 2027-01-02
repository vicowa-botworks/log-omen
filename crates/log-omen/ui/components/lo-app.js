// <lo-app> — the application shell. Fetches status + findings, subscribes to
// the SSE live wire, renders into <lo-finding-card>. Shadow DOM, scoped styles.

import "./lo-status-bar.js";
import "./lo-finding-card.js";

const template = document.createElement("template");
template.innerHTML = `
  <style>
    :host { display: block; max-width: 60rem; margin: 0 auto; padding: 0 1rem 2rem; }
    h1 { font-size: 1.2rem; margin: 1rem 0; }
    .empty { color: var(--lo-muted, #8b93a7); padding: 2rem 0; text-align: center; }
  </style>
  <lo-status-bar id="bar"></lo-status-bar>
  <h1>log-omen</h1>
  <div id="findings"></div>
  <div class="empty" id="empty" hidden>no findings yet — the monitor is watching</div>
`;

export class LoApp extends HTMLElement {
  connectedCallback() {
    if (this.shadowRoot) return;
    const root = this.attachShadow({ mode: "open" });
    root.appendChild(template.content.cloneNode(true));
    this._bar = root.getElementById("bar");
    this._findings = root.getElementById("findings");
    this._empty = root.getElementById("empty");
    this._boot();
  }

  async _boot() {
    this._findings = [];
    await this._loadStatus();
    await this._loadFindings();
    this._subscribe();
  }

  async _loadStatus() {
    try {
      const res = await fetch("/api/status");
      const status = await res.json();
      this._bar.connected = true;
      this._bar.setStatus(status);
    } catch {
      this._bar.connected = false;
    }
  }

  async _loadFindings() {
    try {
      const res = await fetch("/api/findings");
      const data = await res.json();
      this._findings = data.findings ?? [];
      this._renderFindings(this._findings);
    } catch {
      /* status bar already reflects the failure */
    }
  }

  _renderFindings(findings) {
    this._findings.replaceChildren(
      ...findings.map((f) => {
        const card = document.createElement("lo-finding-card");
        card.finding = f;
        return card;
      })
    );
    this._empty.hidden = findings.length > 0;
  }

  _subscribe() {
    const es = new EventSource("/api/events");
    es.addEventListener("heartbeat", () => {
      this._bar.connected = true;
    });
    es.addEventListener("finding_new", (ev) => {
      this._bar.connected = true;
      const finding = JSON.parse(ev.data).finding;
      // Newest first, deduped by id: a resync may re-deliver what we have.
      if (!this._findings.some((f) => f.id === finding.id)) {
        this._findings.unshift(finding);
        this._renderFindings(this._findings);
      }
    });
    es.addEventListener("resync", () => {
      // The stream dropped events (subscriber lagged): re-fetch the full
      // list rather than render a silently incomplete one.
      this._loadFindings();
    });
    es.onerror = () => {
      this._bar.connected = false;
    };
  }
}

customElements.define("lo-app", LoApp);