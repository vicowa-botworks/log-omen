// <lo-finding-card> — one finding. Shadow DOM, scoped styles.
// Renders the fields from detect.rs's Finding shape.

const template = document.createElement("template");
template.innerHTML = `
  <style>
    :host { display: block; }
    .card { border: 1px solid #2a3142; border-left: 4px solid var(--lo-accent, #6ea8fe);
            border-radius: 6px; padding: .75rem 1rem; margin: .5rem 0; background: #151a24; }
    .crit { border-left-color: var(--lo-crit, #ff6b6b); }
    .warn { border-left-color: var(--lo-warn, #ffc078); }
    .head { display: flex; gap: .5rem; align-items: baseline; flex-wrap: wrap; }
    .sev { font-weight: 700; text-transform: uppercase; font-size: .75rem; }
    .cat { color: var(--lo-muted, #8b93a7); font-size: .75rem; }
    .src { margin-left: auto; color: var(--lo-muted, #8b93a7); font-size: .75rem; }
    .summary { margin: .4rem 0; }
    .impact { font-size: .8rem; color: var(--lo-crit, #ff6b6b); }
    .action { font-size: .8rem; color: var(--lo-muted, #8b93a7); }
    .self { font-size: .75rem; font-weight: 700; color: var(--lo-warn, #ffc078); }
    ul { margin: .3rem 0; padding-left: 1.2rem; font-size: .8rem; }
  </style>
  <div class="card" id="card">
    <div class="head">
      <span class="sev" id="sev"></span>
      <span class="cat" id="cat"></span>
      <span class="src" id="src"></span>
    </div>
    <div class="summary" id="summary"></div>
    <div class="self" id="self" hidden>⚠ self-target — implicates log-omen's own files; flagged, not auto-acted</div>
    <div class="impact" id="impact"></div>
    <ul id="evidence"></ul>
    <div class="action" id="action"></div>
  </div>
`;

const SEV_CLASS = { crit: "crit", emergency: "crit", err: "warn", warning: "warn" };

export class LoFindingCard extends HTMLElement {
  connectedCallback() {
    if (this.shadowRoot) return;
    const root = this.attachShadow({ mode: "open" });
    root.appendChild(template.content.cloneNode(true));
    this._root = root;
  }

  set finding(f) {
    if (!this._root || !f) return;
    const q = (id) => this._root.getElementById(id);
    q("card").className = "card " + (SEV_CLASS[f.severity] ?? "");
    q("sev").textContent = f.severity ?? "";
    q("cat").textContent = f.category ?? "";
    q("src").textContent = f.source ?? "";
    q("summary").textContent = f.summary ?? "";
    q("self").hidden = !f.self_target;
    q("impact").textContent =
      f.impact && f.impact !== "none" ? `impact: ${f.impact}` : "";
    const ev = q("evidence");
    ev.replaceChildren(
      ...(f.evidence ?? []).map((line) => {
        const li = document.createElement("li");
        li.textContent = line;
        return li;
      })
    );
    q("action").textContent = f.recommended_action ?? "";
  }
}

customElements.define("lo-finding-card", LoFindingCard);