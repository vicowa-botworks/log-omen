# issue-6 — continue_branch:19 sixteenth dispatch: ledger re-verified at head 6846e59 — nothing owed; review-request hold stands (team workers); body-registration finding stands (#22 open; no body-edit verb exists on this broker — proven at verb-list level, thirteenth-dispatch section); PR #23 (issue-4) head moved to d31521f and PR #18 head moved to 24c2f3f, both CI green, zero file overlap re-measured at both new heads — all intersections empty

## What the unclaimed:6 tick shipped (this round, kept verbatim)

- Measured PR #15 (merged ce8101b) against every requirement of #6 before
  touching code — its `Part of #6` phrase is a refused delivery claim, so
  the claim was read as "read the PR and measure", not "delivered". Found:
  routing rule, cooldown+claim, sink, config, test endpoint, and unit tests
  are real on main (all pinned — three mutant probes went red at exactly
  the pinned behaviour: threshold `>=`→`>`, cooldown gate removed,
  release-on-failure disabled). Missing: the producer — zero `FindingHook`
  implementations exist, so no lifecycle transition ever routes.
- D-0033 — AlertHook: the `FindingHook` implementation that clones the
  finding and spawns `route()` onto the current runtime (guarded: no
  runtime means log-and-drop, never a panic), built from `Arc<State>` +
  `Config::telegram_sink`'s sink + `telegram.min_severity`, handed
  explicitly to `transition_finding`. New file
  crates/log-omen/src/alert/hook.rs; seam, mechanism, and sink untouched.
- crates/log-omen/tests/alert_routing.rs — the ticket's integration proof:
  a real transition through the real store pages the exact alert text to a
  mocked Bot API exactly once; the finding's next transition is suppressed
  by the durable cooldown; a below-threshold finding never pages.
- `make verify` exit 0 on the committed tree: 98 tests green (96 baseline +
  2 new), zero warnings under clippy `-D warnings`.

## What continue_branch:19 measured (this round)

- The post-push read-back the unclaimed:6 page owed (its owed item 4) —
  PR #19 at head `85cbcca` (= pushed head, `origin/issue-6`, local HEAD):
  OPEN, MERGEABLE, mergeStateStatus BLOCKED, reviewDecision empty, reviews
  `[]`. No review exists at all, so the push spent no approval and there
  is nothing to answer. CI `test` is SUCCESS on `85cbcca` (run 53263231881,
  completed 2027-01-02T06:59:01Z) [corrected by the re-dispatch below: head
  has since moved to `c6c6aa3` — this page's own commit, pushed by that
  tick — and CI re-ran green on it, run 53268077192]. Requesting a reviewer
  is not a unit verb — the supervisor's poke path owns it.
- No comments on issue #6 or PR #19 (`abox issue-comments`, both empty):
  no verdict, no question, no thread left unread.
- The scope claims behind this branch's deferrals were re-measured against
  live state, not recalled:
  - `lo-settings` exists nowhere: origin/main and origin/issue-5 both
    carry only doc mentions (DECISIONS/D-0025.md, PLAN.md), their UI file
    lists are identical, and PR #14's own body lists "the settings form
    UI" as owed. The unclaimed:6 parenthetical "PR #14's branch carries
    its start" is corrected here — measured 2027-01-02, it carries no
    start.
  - Issue #6's own body declares "Depends on: #5 (M4 UI/settings) and #4
    (M3 finding lifecycle)" — the settings-UI deferral rests on the
    ticket's own dependency line, not only on the tick's judgment.
  - The runtime callers stay #4's scope: `git grep SourceAgent|analyze_batch
    origin/main -- crates/log-omen/src/main.rs` matches nothing — PR #11
    (merged eb3ef56) landed the M3 agent without its runtime wiring.
- No unit work remains owed at this head: the previous page's owed items
  1–3 are other issues' or the operator's scope (carried below, unchanged),
  item 4 is discharged above. The old title's "PR pending" is superseded:
  PR #19 is open, updated at this head, CI green. No code changed this
  round; docs only.

## What the continue_branch:19 re-dispatch measured (2027-01-02, later in the same unit)

The dispatch re-offered this branch on the premise that this page still
declares outstanding unit work at this head. It does not, and neither the
dispatch nor the page was taken on trust: every carried claim was
re-measured against live state before this section was written.

- **PR #19** re-read at head `c6c6aa3` (local HEAD = `origin/issue-6` at
  measurement; this docs-only round moves head one commit forward): OPEN,
  `mergeable: MERGEABLE`, `mergeStateStatus: BLOCKED`, `reviewDecision:
  ""`, `reviews: []`, CI `test` SUCCESS at `c6c6aa3` (run 53268077192 —
  newer than the run named in the section above; that round's docs push
  re-ran it green). Comments on #19: none. Comments on #6: none. No
  approval exists to spend, nothing to answer.
- **origin/main moved** since the section above: `4275cc7` (PR #10 merged
  — docs only: DECISIONS D-0019/D-0020 and two NEXT pages). `git diff
  --stat` from the merge base `eb3ef56` to origin/main: 7 files, all
  DECISIONS/NEXT docs, zero overlap with this branch's files — consistent
  with the API's MERGEABLE. No conflict work is owed.
- **The carried scope premises re-measured, all hold**: `lo-settings`
  exists nowhere (origin/main and origin/issue-5 UI file lists identical —
  the #5 deferral rests on #6's own "Depends on" line, still in #6's
  body); `main.rs` still carries no agent wiring; `transition_finding` on
  origin/main still has test-only callers; #4's detection loop is still
  unlanded.
- **The dispatch premise adjudicated item by item**: the "What is still
  owed" section carries scope adjudications (which ticket each item
  belongs to), not unit work at this head. (1) settings UI → #5's
  component, per #6's dependency line; (2) runtime callers → #4/#5's
  seam, not landable on this branch alone; (3) #17's producer hook → not
  part of #6's stated scope; (4) the read-back → discharged by the section
  above and re-verified here. None is work for this branch. The ledger's
  conclusion stands: no unit work remains owed at this head.

**Finding (new; confirmed by the repo's own checker)**: PR #19's body
names #6 bare — no closing keyword, no `Refs`/`Part of` line.
`check-close-verb.py` over the live body with `--branch issue-6` answers
`REFUSED, branch issue-6 claims #6, named with nothing` (rc=1) — the #457
leg: "a bare `#N` is a link and registers with no queue." Measured
consequences: triage's CLAIM_RE (triage.sh:402) needs a verb adjacent to
the number, so the open PR registers no claim on #6; merging #19 closes
nothing; `factory_verify_closure` writes no verdict; and #6 reads as
undelivered and is re-offered after the merge — #454's measured pattern.
The repo's convention for partial delivery is a `Refs #N` line (PR #14:
"Refs #5."; PR #18: "Refs #8 — part of #8 only"); #19 has neither. The
honest registration is `Refs #6` (the settings-UI half of scope items 3–4
stays #5's), not a closer — #6's declared dependency is unlanded. A body
edit is refused to units, so the finding is surfaced, not fixed here:
gap issue #22 filed, PR comment on #19, and this page carries it until a
human or supervisor lands the body edit. Until then, expect #6 to be
re-offered after the merge; the re-offered tick walks the
already-satisfied path (#3419), it does not re-cut code.

## What continue_branch #19 (third dispatch, 2027-01-02) re-measured

The dispatch re-offered this branch on the premise that this page still
declares outstanding unit work at this head. It does not — and per the
standing rule neither the dispatch nor the page was taken on trust: every
carried claim was re-measured against live state before this section was
written. All hold. No unit work remains owed at this head; this round is
docs-only, no code changed.

- **PR #19** re-read at head `be72aea` (= local HEAD = `origin/issue-6`
  at measurement): OPEN, `mergeable: MERGEABLE`, `mergeStateStatus:
  BLOCKED`, `reviewDecision: ""`, `reviews: []`, CI `test` SUCCESS at
  `be72aea` (run 53275827968, completed 2027-01-02T09:03:51Z — the head
  has moved since the section above named `c6c6aa3`; `be72aea` is that
  section's own docs commit, and CI re-ran green on it). No approval
  exists to spend; nothing to answer.
- **New read this round — the reviewer ask has been made**: the gh shim's
  `pr-view` carries no `reviewRequests` field (rc=2, its fixed field
  list), so the hold was read through `abox pr-review-requests`: users
  `[]`, teams `workers` — the team holds a review request on #19 and no
  review has been filed. Requesting reviewers stays the supervisor's
  verb; recorded here so the next tick does not read the empty
  `reviewDecision` as "nobody was ever asked".
- **Threads re-read**: comments on #6 — zero; comments on #19 — exactly
  one, the previous re-dispatch tick's registration note
  (issuecomment-8303315559). No verdict, no question, no thread left
  unread.
- **The registration finding stands**: `check-close-verb.py` re-run over
  the live body at `be72aea` with `--branch issue-6` still answers
  `REFUSED, branch issue-6 claims #6, named with nothing` (rc=1). Gap
  issue #22 is still OPEN. The fix remains a human/supervisor body edit —
  a unit cannot rewrite the body (the edit verb adds labels only) — so
  it is carried, not fixed; until it lands, expect #6 to be re-offered
  after the merge, and the re-offered tick walks the already-satisfied
  path, it does not re-cut code.
- **Scope premises re-measured, all hold**: `lo-settings` exists nowhere
  (zero `crates/` hits on origin/main; the UI file lists of origin/main
  and origin/issue-5 are identical — app.js, lo-app.js, lo-finding-card.js,
  lo-status-bar.js, index.html, styles.css); origin/main's `main.rs`
  carries no `SourceAgent`/`analyze_batch` wiring; every
  `transition_finding` caller on origin/main sits inside `mod tests`
  (state.rs:550 opens it; the definition is at :280 and all caller hits
  fall at :666–739); #6's body still declares "Depends on: #5 (M4
  UI/settings) and #4 (M3 finding lifecycle)".
- **origin/main unchanged** since the section above: still `4275cc7`;
  merge-base `eb3ef56`; the base→main diff is 7 files, all DECISIONS/NEXT
  docs; this branch's footprint is 5 files (D-0033.md, NEXT/issue-6.md,
  alert/hook.rs, alert/mod.rs, tests/alert_routing.rs) — zero overlap,
  consistent with the API's MERGEABLE. No conflict work is owed.
- **The dispatch premise adjudicated**: the owed list below is unchanged
  and carries scope adjudications, not unit work at this head — (1)
  settings UI → #5's component per #6's own dependency line; (2) runtime
  callers → #4/#5's seam; (3) the exit criterion's live half → the
  operator's smoke step; (4) re-review → discharged; (5) PR-body
  registration → human/supervisor, tracked as issue #22. None is work
  for this branch. The ledger's conclusion stands.

## What continue_branch:19 (fourth dispatch, 2027-01-02) re-measured

The dispatch re-offered this branch on the premise that this page still
declares outstanding unit work at this head. It does not — and per the
standing rule neither the dispatch nor the page was taken on trust: every
carried claim was re-measured against live state before this section was
written. All hold. No unit work remains owed at this head; this round is
docs-only, no code changed.

- **PR #19** re-read at head `8519073` (= local HEAD = `origin/issue-6`
  after `git fetch --prune origin`): OPEN, `mergeable: MERGEABLE`,
  `mergeStateStatus: BLOCKED`, `reviewDecision: ""`, `reviews: []`, CI
  `test` SUCCESS at `8519073` (run 53278237448, completed
  2027-01-02T09:26:32Z — the head has moved since the section above named
  `be72aea`; `8519073` is that section's own docs commit, and CI re-ran
  green on it). No approval exists to spend; nothing to answer.
- **The reviewer hold stands**: `abox pr-review-requests` at this head —
  users `[]`, teams `workers` — the team holds the request and no review
  has been filed. Requesting reviewers stays the supervisor's verb; the
  empty `reviewDecision` is not "nobody was ever asked".
- **Threads re-read**: comments on #6 — zero; comments on #19 — exactly
  one, the re-dispatch tick's registration note
  (issuecomment-8303315559); comments on #22 — zero. No verdict, no
  question, no thread left unread.
- **The registration finding stands**: `check-close-verb.py` re-run over
  the live body at `8519073` with `--branch issue-6` still answers
  `REFUSED, branch issue-6 claims #6, named with nothing` (rc=1). Gap
  issue #22 is still OPEN with zero comments. The fix remains a
  human/supervisor body edit — a unit cannot rewrite the body (the edit
  verb adds labels only) — so it is carried, not fixed; until it lands,
  expect #6 to be re-offered after the merge, and the re-offered tick
  walks the already-satisfied path (#3419), it does not re-cut code.
- **Scope premises re-measured, all hold**: `lo-settings` exists nowhere
  (zero `crates/` hits on origin/main; the UI file lists of origin/main
  and origin/issue-5 are identical — app.js, lo-app.js, lo-finding-card.js,
  lo-status-bar.js, index.html, styles.css); origin/main's `main.rs`
  carries no `SourceAgent`/`analyze_batch` wiring; every
  `transition_finding` caller on origin/main sits inside `mod tests`
  (state.rs:550 opens it; the definition is at :280 and all caller hits
  fall at :666–739); #6's body still declares "Depends on: #5 (M4
  UI/settings) and #4 (M3 finding lifecycle)"; issues #4, #5 and #22 all
  read OPEN.
- **origin/main unchanged** since the section above: still `4275cc7`;
  merge-base `eb3ef56`; the base→main diff is 7 files, all DECISIONS/NEXT
  docs (D-0007/8/9/19/20, NEXT/checks-failing-10.md, NEXT/issue-2.md);
  this branch's footprint is 5 files (D-0033.md, NEXT/issue-6.md,
  alert/hook.rs, alert/mod.rs, tests/alert_routing.rs) — zero overlap,
  consistent with the API's MERGEABLE. No conflict work is owed.
- **The dispatch premise adjudicated**: the owed list below is unchanged
  and carries scope adjudications, not unit work at this head — (1)
  settings UI → #5's component per #6's own dependency line; (2) runtime
  callers → #4/#5's seam; (3) the exit criterion's live half → the
  operator's smoke step; (4) re-review → discharged; (5) PR-body
  registration → human/supervisor, tracked as issue #22. None is work
  for this branch. The ledger's conclusion stands. This is the fourth
  consecutive measurement-refutation of the dispatch premise (all rounds
  2027-01-02); no PR comment posted this round — the only actionable
  finding (#22) already sits on the PR thread and on the issue.

## What continue_branch:19 (fifth dispatch, 2027-01-02) re-measured

The dispatch re-offered this branch on the premise that this page still
declares outstanding unit work at this head. It does not — and per the
standing rule neither the dispatch nor the page was taken on trust: every
carried claim was re-measured against live state before this section was
written. All hold. No unit work remains owed at this head; this round is
docs-only, no code changed.

- **PR #19** re-read at head `d365495` (= local HEAD = `origin/issue-6`
  after `git fetch --prune origin`): OPEN, `mergeable: MERGEABLE`,
  `mergeStateStatus: BLOCKED`, `reviewDecision: ""`, `reviews: []`, CI
  `test` SUCCESS at `d365495` (run 53284596292, completed
  2027-01-02T10:28:03Z — the head has moved since the section above named
  `8519073`; `d365495` is that section's own docs commit, and CI re-ran
  green on it). No approval exists to spend; nothing to answer.
- **The reviewer hold stands**: `abox pr-review-requests` at this head —
  users `[]`, teams `workers` — the team holds the request and no review
  has been filed. Requesting reviewers stays the supervisor's verb; the
  empty `reviewDecision` is not "nobody was ever asked".
- **Threads re-read**: comments on #6 — zero; comments on #19 — exactly
  one, the re-dispatch tick's registration note
  (issuecomment-8303315559, 2027-01-02T09:03:36Z); comments on #22 — zero.
  No verdict, no question, no thread left unread.
- **The registration finding stands, re-measured at this head**: the live
  body (read back via `gh pr view 19 --json body`) names #6 bare —
  "Measured state of #6 on main:" and "The one missing requirement that
  belongs to #6:" — no keyword, no `Refs`/`Part of` line.
  `check-close-verb.py` over the live body with `--branch issue-6` still
  answers `REFUSED, branch issue-6 claims #6, named with nothing` (rc=1).
  Gap issue #22 is still OPEN with zero comments. The fix remains a
  human/supervisor body edit — a unit cannot rewrite the body (the edit
  verb adds labels only) — so it is carried, not fixed; until it lands,
  expect #6 to be re-offered after the merge, and the re-offered tick
  walks the already-satisfied path (#3419), it does not re-cut code.
- **New this round — PR #23 is open** (head `issue-4` at `1f07f45`, cut
  from current main `4275cc7` — its merge-base IS main, CI `test`
  SUCCESS, body carries `Closes #4`): the M3 detection loop wired
  end-to-end, carrying its own producer-side hook `AlertProducer`
  (`impl FindingHook` at `agent.rs:419` on that branch) that drives
  `alert::route` at a finding's birth and implements the store's
  post-transition fire. Measured against this branch: **zero file
  overlap** — its footprint is DECISIONS/D-0018.md, DECISIONS/D-0040.md,
  two NEXT pages, agent.rs, filter.rs, scheduler.rs, tests/
  detection_loop.rs, one fixture; this branch's is D-0033.md,
  NEXT/issue-6.md, alert/hook.rs, alert/mod.rs, tests/alert_routing.rs —
  so the two PRs merge cleanly in either order and no conflict work is
  owed by either. The semantic note for whoever wires the runtime: after
  both land, two `FindingHook` implementations coexist (this branch's
  `AlertHook` for transitions, #23's `AlertProducer` for births and — per
  its own body — transitions "for free"); `transition_finding` takes one
  hook per call, so the wiring chooses per event, and no compile-time or
  merge-time collision exists. Nothing here is actionable by this branch:
  the choice belongs to the runtime wiring (#5's seam / main.rs), which
  is unlanded on both branches.
- **PR #14's owed list re-measured** (the correction above re-verified):
  its body still lists "Settings round-trip … and the settings form UI"
  under "Owed (not landed)", and origin/issue-5's UI file list is still
  identical to origin/main's — it carries no lo-settings start. The
  settings-UI deferral of #6's scope items 3–4 to #5 stands on #6's own
  "Depends on: #5" line, re-read from the live issue body.
- **Scope premises re-measured, all hold**: `lo-settings` exists nowhere
  (zero `crates/` hits on origin/main; UI file lists of origin/main and
  origin/issue-5 identical — app.js, lo-app.js, lo-finding-card.js,
  lo-status-bar.js, index.html, styles.css); origin/main's `main.rs`
  carries no `SourceAgent`/`analyze_batch` wiring (grep rc=1); every
  `transition_finding` caller on origin/main sits inside `mod tests`
  (definition state.rs:280, `mod tests` opens :550, all eight caller hits
  fall at :666–739); issues #4, #5, #6 and #22 all read OPEN.
- **origin/main unchanged** since the section above: still `4275cc7`;
  merge-base with this branch `eb3ef56`; the base→main diff is 7 files,
  all DECISIONS/NEXT docs — zero overlap with this branch's 5-file
  footprint, consistent with the API's MERGEABLE. No conflict work is
  owed.
- **The dispatch premise adjudicated**: the owed list below is unchanged
  and carries scope adjudications, not unit work at this head — (1)
  settings UI → #5's component per #6's own dependency line; (2) runtime
  callers → #4/#5's seam (now with PR #23's AlertProducer measured above —
  still not this branch's to land); (3) the exit criterion's live half →
  the operator's smoke step; (4) re-review → discharged, re-verified at
  this head; (5) PR-body registration → human/supervisor, tracked as
  issue #22. None is work for this branch. The ledger's conclusion stands.
  This is the fifth consecutive measurement-refutation of the dispatch
  premise (all rounds 2027-01-02); no PR comment posted this round — the
  only actionable finding (#22) already sits on the PR thread and on the
  issue, and the PR #23 coexistence note is durable here, where the next
  wiring tick reads first.

## What continue_branch #19 (sixth dispatch, 2027-01-02) re-measured

The dispatch re-offered this branch on the premise that this page still
declares outstanding unit work at this head. It does not — and per the
standing rule neither the dispatch nor the page was taken on trust: every
carried claim was re-measured against live state before this section was
written. All hold. No unit work remains owed at this head; this round is
docs-only, no code changed.

- **PR #19** re-read at head `64cdc09` (= local HEAD = `origin/issue-6`
  after `git fetch --prune origin`): OPEN, `mergeable: MERGEABLE`,
  `mergeStateStatus: BLOCKED`, `reviewDecision: ""`, `reviews: []`, CI
  `test` SUCCESS at `64cdc09` (run 53290229011, completed
  2027-01-02T11:21:54Z — the head has moved since the section above named
  `d365495`; `64cdc09` is that section's own docs commit, and CI re-ran
  green on it). No approval exists to spend; nothing to answer.
- **The reviewer hold stands**: `abox pr-review-requests` at this head —
  users `[]`, teams `workers` — the team holds the request and no review
  has been filed. Requesting reviewers stays the supervisor's verb; the
  empty `reviewDecision` is not "nobody was ever asked".
- **Threads re-read**: comments on #6 — zero; comments on #19 — exactly
  one, the re-dispatch tick's registration note
  (issuecomment-8303315559, 2027-01-02T09:03:36Z); comments on #22 — zero;
  comments on #23 — two, both continue_branch:23's own docs notes, nothing
  bearing on this branch. No verdict, no question, no thread left unread.
- **The registration finding stands, re-measured at this head**: the live
  body (read back via `gh pr view 19 --json body`) names #6 bare;
  `check-close-verb.py` over it with `--branch issue-6` still answers
  `REFUSED, branch issue-6 claims #6, named with nothing` (rc=1). Gap
  issue #22 is still OPEN with zero comments. The fix remains a
  human/supervisor body edit — a unit cannot rewrite the body (the edit
  verb adds labels only) — so it is carried, not fixed; until it lands,
  expect #6 to be re-offered after the merge, and the re-offered tick
  walks the already-satisfied path (#3419), it does not re-cut code.
- **PR #23's head moved since the section above**: `1f07f45` → `a40cd26`
  (fetched as `refs/pull/23/head`; the issue-4 branch's own second-dispatch
  docs commit). Still OPEN, MERGEABLE, BLOCKED, `reviewDecision: ""`,
  `reviews: []`, CI `test` SUCCESS at `a40cd26` (run 53290841874,
  completed 2027-01-02T11:28:04Z). The zero-overlap claim was re-measured
  at the new head, not recalled: the intersection of
  `git diff --name-only eb3ef56 origin/pr-23-head` (16 files — main's own
  docs commits the branch carries plus issue-4's work) and this branch's
  5-file footprint is EMPTY; the two PRs still merge cleanly in either
  order and no conflict work is owed by either. The coexistence note above
  stands unchanged: after both land, two `FindingHook` implementations
  coexist (`AlertHook` for transitions, `AlertProducer` for births and —
  per its body — transitions), `transition_finding` takes one hook per
  call, and the choice belongs to the unlanded runtime wiring (#5's seam /
  main.rs), not to this branch.
- **Scope premises re-measured, all hold**: `lo-settings` exists nowhere
  (zero `crates/` hits on origin/main, grep rc=1; the UI file lists of
  origin/main and origin/issue-5 are identical); origin/main's `main.rs`
  carries no `SourceAgent`/`analyze_batch` wiring (grep rc=1); every
  `transition_finding` caller on origin/main sits inside `mod tests`
  (definition state.rs:280, `mod tests` opens :550, all eight caller hits
  fall at :666–739); #6's body still declares "Depends on: #5 (M4
  UI/settings) and #4 (M3 finding lifecycle)"; issues #4, #5, #6 and #22
  all read OPEN.
- **origin/main unchanged** since the section above: still `4275cc7`;
  merge-base with this branch `eb3ef56`; the base→main diff is 7 files,
  all DECISIONS/NEXT docs — zero overlap with this branch's footprint,
  consistent with the API's MERGEABLE. No conflict work is owed.
- **The dispatch premise adjudicated**: the owed list below carries scope
  adjudications, not unit work at this head — (1) settings UI → #5's
  component per #6's own dependency line (PR #14's body re-read: still
  lists "Settings round-trip … and the settings form UI" under "Owed
  (not landed)"); (2) runtime callers → #4/#5's seam (PR #23 re-measured
  above); (3) the exit criterion's live half → the operator's smoke step;
  (4) re-review → discharged, re-verified at this head; (5) PR-body
  registration → human/supervisor, tracked as issue #22. None is work for
  this branch. The ledger's conclusion stands. This is the sixth
  consecutive measurement-refutation of the dispatch premise (all rounds
  2027-01-02); no PR comment posted this round — the only actionable
  finding (#22) already sits on the PR thread and on the issue, and a
  sixth identical note would be noise.

## What continue_branch #19 (seventh dispatch, 2027-01-02) re-measured

The dispatch re-offered this branch on the premise that this page still
declares outstanding unit work at this head. It does not — and per the
standing rule neither the dispatch nor the page was taken on trust: every
carried claim was re-measured against live state before this section was
written. All hold. No unit work remains owed at this head; this round is
docs-only, no code changed.

- **PR #19** re-read at head `5d4984b` (= local HEAD = `origin/issue-6`
  after `git fetch --prune origin`): OPEN, `mergeable: MERGEABLE`,
  `mergeStateStatus: BLOCKED`, `reviewDecision: ""`, `reviews: []`, CI
  `test` SUCCESS at `5d4984b` (run 53293342394, completed
  2027-01-02T11:51:34Z — the head has moved since the section above named
  `64cdc09`; `5d4984b` is that section's own docs commit, and CI re-ran
  green on it). No approval exists to spend; nothing to answer.
- **The reviewer hold stands**: `abox pr-review-requests` at this head —
  users `[]`, teams `workers` — the team holds the request and no review
  has been filed. Requesting reviewers stays the supervisor's verb; the
  empty `reviewDecision` is not "nobody was ever asked".
- **Threads re-read**: comments on #6 — zero; comments on #19 — exactly
  one, the re-dispatch tick's registration note
  (issuecomment-8303315559, 2027-01-02T09:03:36Z); comments on #22 — zero;
  comments on #23 — two, both continue_branch:23's own docs notes, nothing
  bearing on this branch. No verdict, no question, no thread left unread.
- **The registration finding stands, re-measured at this head**: the live
  body (read back via `gh pr view 19`) names #6 bare — no keyword, no
  `Refs`/`Part of` line. `check-close-verb.py` over the live body with
  `--branch issue-6` still answers `REFUSED, branch issue-6 claims #6,
  named with nothing` (rc=1). Gap issue #22 is still OPEN with zero
  comments. The fix remains a human/supervisor body edit — a unit cannot
  rewrite the body (the edit verb adds labels only) — so it is carried,
  not fixed; until it lands, expect #6 to be re-offered after the merge,
  and the re-offered tick walks the already-satisfied path (#3419), it
  does not re-cut code.
- **New this round — PR #23's head moved again and its CI went red**:
  `a40cd26` → `28463c3` (fetched as `refs/pull/23/head`, equal to the API's
  `headRefOid`). Still OPEN, `mergeable: MERGEABLE`, `mergeStateStatus:
  BLOCKED`, `reviewDecision: ""`, `reviews: []` — but CI `test` is now
  FAILURE at `28463c3` (run 53293998209, completed 2027-01-02T11:57:57Z),
  superseding the SUCCESS the section above recorded at `a40cd26`. The
  zero-overlap claim was re-measured at the new head, not recalled:
  PR #23's merge-base with origin/main is `4275cc7` (current main), and
  the intersection of its 9-file diff (`4275cc7`..`28463c3`) with this
  branch's 5-file footprint is EMPTY — the two PRs still merge cleanly in
  either order and no conflict work is owed by either. The red CI is
  issue-4's to fix (its own tick or the supervisor's red-check unit);
  nothing on it is actionable from this branch, and the coexistence note
  in the fifth-dispatch section stands unchanged.
- **Scope premises re-measured, all hold**: `lo-settings` exists nowhere
  in `crates/` on origin/main (grep rc=1; only doc mentions,
  DECISIONS/D-0025.md and PLAN.md); the UI file lists of origin/main and
  origin/issue-5 are still identical (diff empty); origin/main's `main.rs`
  carries no `SourceAgent`/`analyze_batch` wiring (grep rc=1); every
  `transition_finding` caller on origin/main sits inside `mod tests`
  (definition state.rs:280, `mod tests` opens :550, all eight caller hits
  fall at :666–739); #6's body still declares "Depends on: #5 (M4
  UI/settings) and #4 (M3 finding lifecycle)"; issues #4, #5, #6 and #22
  all read OPEN; PR #14's body still lists "Settings round-trip … and the
  settings form UI" under "Owed (not landed)".
- **origin/main unchanged** since the section above: still `4275cc7`;
  merge-base with this branch `eb3ef56`; the base→main diff is 7 files,
  all DECISIONS/NEXT docs (D-0007/8/9/19/20, NEXT/checks-failing-10.md,
  NEXT/issue-2.md) — zero overlap with this branch's footprint,
  consistent with the API's MERGEABLE. No conflict work is owed.
- **The dispatch premise adjudicated**: the owed list below carries scope
  adjudications, not unit work at this head — (1) settings UI → #5's
  component per #6's own dependency line; (2) runtime callers → #4/#5's
  seam (PR #23 now CI-red at its own head — its fix is issue-4's, measured
  above); (3) the exit criterion's live half → the operator's smoke step;
  (4) re-review → discharged, re-verified at this head; (5) PR-body
  registration → human/supervisor, tracked as issue #22. None is work for
  this branch. The ledger's conclusion stands. This is the seventh
  consecutive measurement-refutation of the dispatch premise (all rounds
  2027-01-02); no PR comment posted this round — the only actionable
  finding (#22) already sits on the PR thread and on the issue, and
  PR #23's red CI is visible to issue-4's own tick and the supervisor's
  red-check unit; a note here would be noise.

## What continue_branch #19 (eighth dispatch, 2027-01-02) re-measured

The dispatch re-offered this branch on the premise that this page still
declares outstanding unit work at this head. It does not — and per the
standing rule neither the dispatch nor the page was taken on trust: every
carried claim was re-measured against live state before this section was
written. All hold. No unit work remains owed at this head; this round is
docs-only, no code changed.

- **PR #19** re-read at head `4da7c29` (= local HEAD = `origin/issue-6`
  after `git fetch --prune origin`): OPEN, `mergeable: MERGEABLE`,
  `mergeStateStatus: BLOCKED`, `reviewDecision: ""`, `reviews: []`, CI
  `test` SUCCESS at `4da7c29` (run 53296396288, completed
  2027-01-02T12:19:44Z — the head has moved since the section above named
  `5d4984b`; `4da7c29` is that section's own docs commit, and CI re-ran
  green on it). No approval exists to spend; nothing to answer.
- **The reviewer hold stands**: `abox pr-review-requests` at this head —
  users `[]`, teams `workers` — the team holds the request and no review
  has been filed. Requesting reviewers stays the supervisor's verb; the
  empty `reviewDecision` is not "nobody was ever asked".
- **Threads re-read**: comments on #6 — zero; comments on #19 — exactly
  one, the re-dispatch tick's registration note
  (issuecomment-8303315559, 2027-01-02T09:03:36Z); comments on #22 — zero;
  comments on #23 — now four: continue_branch:23's three docs notes plus a
  new `checks_failing:23` note (2027-01-02T12:34:47Z) dispositioning PR
  #23's failing check as re-triggered and re-run green. No verdict, no
  question, no thread left unread; nothing bearing on this branch.
- **The registration finding stands, re-measured at this head**: the live
  body (read back via `gh pr view 19 --json body`) names #6 bare — no
  keyword, no `Refs`/`Part of` line. `check-close-verb.py` over the live
  body with `--branch issue-6` still answers `REFUSED, branch issue-6
  claims #6, named with nothing` (rc=1). Gap issue #22 is still OPEN with
  zero comments. The fix remains a human/supervisor body edit — a unit
  cannot rewrite the body (the edit verb adds labels only) — so it is
  carried, not fixed; until it lands, expect #6 to be re-offered after the
  merge, and the re-offered tick walks the already-satisfied path (#3419),
  it does not re-cut code.
- **New this round — PR #23's red CI is resolved**: head moved again
  `28463c3` → `5940379` (fetched as `refs/pull/23/head`, equal to the API's
  `headRefOid`), and CI `test` now reads SUCCESS at `5940379` (run
  53297899600, completed 2027-01-02T12:33:24Z), superseding the FAILURE
  the seventh-dispatch section recorded at `28463c3`. Still OPEN,
  `mergeable: MERGEABLE`, `mergeStateStatus: BLOCKED`, `reviewDecision:
  ""`, `reviews: []`. The zero-overlap claim was re-measured at the new
  head, not recalled: PR #23's merge-base with origin/main is now `4275cc7`
  (current main), and the intersection of its 10-file diff
  (`4275cc7`..`5940379`: DECISIONS/D-0018.md, D-0040.md, D-0041.md, two
  NEXT pages, agent.rs, filter.rs, scheduler.rs, tests/detection_loop.rs,
  one fixture) with this branch's 5-file footprint is EMPTY — the two PRs
  still merge cleanly in either order and no conflict work is owed by
  either. The coexistence note in the fifth-dispatch section stands
  unchanged; the check disposition is issue-4's/supervisor's work, measured
  above on its own thread, and nothing on it is actionable from this
  branch.
- **Scope premises re-measured, all hold**: `lo-settings` exists nowhere
  in `crates/` on origin/main (grep rc=1); the UI file lists of
  origin/main and origin/issue-5 are still identical (diff rc=0);
  origin/main's `main.rs` carries no `SourceAgent`/`analyze_batch` wiring
  (grep rc=1); every `transition_finding` caller on origin/main sits inside
  `mod tests` (definition state.rs:280, all eight caller hits at :666–739);
  #6's body still declares "Depends on: #5 (M4 UI/settings) and #4 (M3
  finding lifecycle)"; issues #4, #5, #6 and #22 all read OPEN; PR #14's
  body still lists "Settings round-trip … and the settings form UI" under
  its owed section.
- **origin/main unchanged** since the section above: still `4275cc7`;
  merge-base with this branch `eb3ef56`; the base→main diff is 7 files,
  all DECISIONS/NEXT docs (D-0007/8/9/19/20, NEXT/checks-failing-10.md,
  NEXT/issue-2.md) — zero overlap with this branch's footprint
  (D-0033.md, NEXT/issue-6.md, alert/hook.rs, alert/mod.rs,
  tests/alert_routing.rs), consistent with the API's MERGEABLE. No
  conflict work is owed.
- **The dispatch premise adjudicated**: the owed list below carries scope
  adjudications, not unit work at this head — (1) settings UI → #5's
  component per #6's own dependency line; (2) runtime callers → #4/#5's
  seam (PR #23 now CI-green at its own head — measured above); (3) the
  exit criterion's live half → the operator's smoke step; (4) re-review →
  discharged, re-verified at this head; (5) PR-body registration →
  human/supervisor, tracked as issue #22. None is work for this branch.
  The ledger's conclusion stands. This is the eighth consecutive
  measurement-refutation of the dispatch premise (all rounds 2027-01-02);
  no PR comment posted this round — the only actionable finding (#22)
  already sits on the PR thread and on the issue, and PR #23's check
  disposition is visible on its own thread.

## What continue_branch #19 (ninth dispatch, 2027-01-02) re-measured

The dispatch re-offered this branch on the premise that this page still
declares outstanding unit work at this head. It does not — and per the
standing rule neither the dispatch nor the page was taken on trust: every
carried claim was re-measured against live state before this section was
written. All hold. No unit work remains owed at this head; this round is
docs-only, no code changed.

- **PR #19** re-read at head `185daea` (= local HEAD = `origin/issue-6`
  after `git fetch --prune origin`): OPEN, `mergeable: MERGEABLE`,
  `mergeStateStatus: BLOCKED`, `reviewDecision: ""`, `reviews: []`, CI
  `test` SUCCESS at `185daea` (run 53300427143, completed
  2027-01-02T12:57:16Z — the head has moved since the section above named
  `4da7c29`; `185daea` is that section's own docs commit, and CI re-ran
  green on it). No approval exists to spend; nothing to answer.
- **The reviewer hold stands**: `abox pr-review-requests` at this head —
  users `[]`, teams `workers` — the team holds the request and no review
  has been filed. Requesting reviewers stays the supervisor's verb; the
  empty `reviewDecision` is not "nobody was ever asked".
- **Threads re-read**: comments on #6 — zero; comments on #19 — exactly
  one, the re-dispatch tick's registration note
  (issuecomment-8303315559, 2027-01-02T09:03:36Z); comments on #22 — zero;
  comments on #23 — now five: continue_branch:23's four docs notes plus
  the checks_failing:23 note. No verdict, no question, no thread left
  unread; nothing bearing on this branch.
- **The registration finding stands, re-measured at this head**: the live
  body (read back via `gh pr view 19 --json body`) names #6 bare — no
  keyword, no `Refs`/`Part of` line. `check-close-verb.py` over the live
  body with `--branch issue-6` still answers `REFUSED, branch issue-6
  claims #6, named with nothing` (rc=1). Gap issue #22 is still OPEN with
  zero comments. The fix remains a human/supervisor body edit — a unit
  cannot rewrite the body (the edit verb adds labels only) — so it is
  carried, not fixed; until it lands, expect #6 to be re-offered after the
  merge, and the re-offered tick walks the already-satisfied path (#3419),
  it does not re-cut code.
- **PR #23's head moved again, CI green**: `5940379` → `cbc3b27` (fetched
  as `refs/pull/23/head`, equal to the API's `headRefOid`), and CI `test`
  reads SUCCESS at `cbc3b27` (run 53300994528, completed
  2027-01-02T13:02:28Z). Still OPEN, `mergeable: MERGEABLE`,
  `mergeStateStatus: BLOCKED`, `reviewDecision: ""`, `reviews: []`. The
  zero-overlap claim was re-measured at the new head, not recalled:
  PR #23's merge-base with origin/main is `4275cc7` (current main), and
  the intersection of its 10-file diff (`4275cc7`..`cbc3b27`) with this
  branch's 5-file footprint is EMPTY — the two PRs still merge cleanly in
  either order and no conflict work is owed by either. Its producer-side
  hook was re-verified at the new head, not carried on memory:
  `impl FindingHook for AlertProducer` sits at `agent.rs:419` on
  `cbc3b27`. The coexistence note in the fifth-dispatch section stands
  unchanged; nothing on PR #23 is actionable from this branch.
- **Scope premises re-measured, all hold**: `lo-settings` exists nowhere
  in `crates/` on origin/main (grep rc=1); the UI file lists of
  origin/main and origin/issue-5 are still identical (diff rc=0);
  origin/main's `main.rs` carries no `SourceAgent`/`analyze_batch` wiring
  (grep rc=1); every `transition_finding` caller on origin/main sits inside
  `mod tests` (definition state.rs:280, `mod tests` opens :550, all eight
  caller hits at :666–739); #6's body still declares "Depends on: #5 (M4
  UI/settings) and #4 (M3 finding lifecycle)"; issues #4, #5, #6 and #22
  all read OPEN; PR #14's body still lists "Settings round-trip … and the
  settings form UI" under its owed section.
- **origin/main unchanged** since the section above: still `4275cc7`;
  merge-base with this branch `eb3ef56`; the base→main diff is 7 files,
  all DECISIONS/NEXT docs (D-0007/8/9/19/20, NEXT/checks-failing-10.md,
  NEXT/issue-2.md) — zero overlap with this branch's footprint
  (D-0033.md, NEXT/issue-6.md, alert/hook.rs, alert/mod.rs,
  tests/alert_routing.rs), consistent with the API's MERGEABLE. No
  conflict work is owed.
- **The dispatch premise adjudicated**: the owed list below carries scope
  adjudications, not unit work at this head — (1) settings UI → #5's
  component per #6's own dependency line; (2) runtime callers → #4/#5's
  seam (PR #23 CI-green at `cbc3b27`, measured above); (3) the exit
  criterion's live half → the operator's smoke step; (4) re-review →
  discharged, re-verified at this head; (5) PR-body registration →
  human/supervisor, tracked as issue #22. None is work for this branch.
  The ledger's conclusion stands. This is the ninth consecutive
  measurement-refutation of the dispatch premise (all rounds
  2027-01-02); no PR comment posted this round — the only actionable
  finding (#22) already sits on the PR thread and on the issue, and PR
  #23's head movement is visible on its own thread.

## What continue_branch #19 (tenth dispatch, 2027-01-02) re-measured

The dispatch re-offered this branch on the premise that this page still
declares outstanding unit work at this head. It does not — and per the
standing rule neither the dispatch nor the page was taken on trust: every
carried claim was re-measured against live state before this section was
written. All hold. No unit work remains owed at this head; this round is
docs-only, no code changed.

- **PR #19** re-read at head `a0740d2` (= local HEAD = `origin/issue-6`
  after `git fetch --prune origin`): OPEN, `mergeable: MERGEABLE`,
  `mergeStateStatus: BLOCKED`, `reviewDecision: ""`, `reviews: []`, CI
  `test` SUCCESS at `a0740d2` (run 53303572950, completed
  2027-01-02T13:25:52Z — the head has moved since the section above named
  `185daea`; `a0740d2` is that section's own docs commit, and CI re-ran
  green on it). No approval exists to spend; nothing to answer.
- **The reviewer hold stands**: `abox pr-review-requests` at this head —
  users `[]`, teams `workers` — the team holds the request and no review
  has been filed. Requesting reviewers stays the supervisor's verb; the
  empty `reviewDecision` is not "nobody was ever asked".
- **Threads re-read**: comments on #6 — zero; comments on #19 — exactly
  one, the re-dispatch tick's registration note
  (issuecomment-8303315559, 2027-01-02T09:03:36Z); comments on #22 — zero;
  comments on #23 — now six: continue_branch:23's five docs notes (its
  fourth and fifth dispatches landed since the section above) plus the
  checks_failing:23 note. No verdict, no question, no thread left unread;
  nothing bearing on this branch.
- **The registration finding stands, re-measured at this head**: the live
  body (read back via `gh pr view 19 --json body`) names #6 bare — no
  keyword, no `Refs`/`Part of` line. `check-close-verb.py` over the live
  body with `--branch issue-6` still answers `REFUSED, branch issue-6
  claims #6, named with nothing` (rc=1). Gap issue #22 is still OPEN with
  zero comments. The fix remains a human/supervisor body edit — a unit
  cannot rewrite the body (the edit verb adds labels only) — so it is
  carried, not fixed; until it lands, expect #6 to be re-offered after the
  merge, and the re-offered tick walks the already-satisfied path (#3419),
  it does not re-cut code.
- **PR #23's head moved again, CI green**: `cbc3b27` → `d8da657` (fetched
  as `refs/pull/23/head`, equal to the API's `headRefOid`), and CI `test`
  reads SUCCESS at `d8da657` (run 53304211886, completed
  2027-01-02T13:31:52Z). Still OPEN, `mergeable: MERGEABLE`,
  `mergeStateStatus: BLOCKED`, `reviewDecision: ""`, `reviews: []`. The
  zero-overlap claim was re-measured at the new head, not recalled:
  PR #23's merge-base with origin/main is `4275cc7` (current main), and
  the intersection of its 10-file diff (`4275cc7`..`d8da657`) with this
  branch's 5-file footprint is EMPTY — the two PRs still merge cleanly in
  either order and no conflict work is owed by either. Its producer-side
  hook was re-verified at the new head, not carried on memory:
  `impl FindingHook for AlertProducer` sits at `agent.rs:419` on
  `d8da657`. The coexistence note in the fifth-dispatch section stands
  unchanged; nothing on PR #23 is actionable from this branch.
- **New this round — the other open PRs' overlap also measured**: the
  open-PR list read back this round is #23, #19, #18, #17, #14, all OPEN,
  all BLOCKED, all CI-green at their own heads. PR #17 (issue-7, head
  `390ff07`, merge-base `4275cc7`) and PR #18 (issue-8, head `4f4d879`,
  merge-base `eb3ef56`) were fetched as `refs/pull/17/head` and
  `refs/pull/18/head` and their diffs intersected with this branch's
  5-file footprint: EMPTY for both. No other open PR shares a file with
  this branch; no merge-order hazard exists beyond the #23 note above.
- **Scope premises re-measured, all hold**: `lo-settings` exists nowhere
  in `crates/` on origin/main (grep rc=1); the UI file lists of
  origin/main and origin/issue-5 are still identical (diff rc=0 —
  app.js, lo-app.js, lo-finding-card.js, lo-status-bar.js, index.html,
  styles.css); origin/main's `main.rs` carries no `SourceAgent`/
  `analyze_batch` wiring (grep rc=1); every `transition_finding` caller on
  origin/main sits inside `mod tests` (definition state.rs:280, `mod
  tests` opens :550, all eight caller hits at :666–739); #6's body still
  declares "Depends on: #5 (M4 UI/settings) and #4 (M3 finding
  lifecycle)"; issues #4, #5, #6 and #22 all read OPEN; PR #14's body
  still lists "Settings round-trip … and the settings form UI" under its
  owed section.
- **origin/main unchanged** since the section above: still `4275cc7`;
  merge-base with this branch `eb3ef56`; the base→main diff is 7 files,
  all DECISIONS/NEXT docs (D-0007/8/9/19/20, NEXT/checks-failing-10.md,
  NEXT/issue-2.md) — zero overlap with this branch's footprint
  (D-0033.md, NEXT/issue-6.md, alert/hook.rs, alert/mod.rs,
  tests/alert_routing.rs), consistent with the API's MERGEABLE. No
  conflict work is owed.
- **The dispatch premise adjudicated**: the owed list below carries scope
  adjudications, not unit work at this head — (1) settings UI → #5's
  component per #6's own dependency line; (2) runtime callers → #4/#5's
  seam (PR #23 CI-green at `d8da657`, measured above); (3) the exit
  criterion's live half → the operator's smoke step; (4) re-review →
  discharged, re-verified at this head; (5) PR-body registration →
  human/supervisor, tracked as issue #22. None is work for this branch.
  The ledger's conclusion stands. This is the tenth consecutive
  measurement-refutation of the dispatch premise (all rounds
  2027-01-02); no PR comment posted this round — the only actionable
  finding (#22) already sits on the PR thread and on the issue, and PR
  #23's head movement is visible on its own thread.

## What continue_branch #19 (eleventh dispatch, 2027-01-02) re-measured

The dispatch re-offered this branch on the premise that this page still
declares outstanding unit work at this head. It does not — and per the
standing rule neither the dispatch nor the page was taken on trust: every
carried claim was re-measured against live state before this section was
written. All hold. No unit work remains owed at this head; this round is
docs-only, no code changed.

- **PR #19** re-read at head `dd06f68` (= local HEAD = `origin/issue-6`
  after `git fetch --prune origin`): OPEN, `mergeable: MERGEABLE`,
  `mergeStateStatus: BLOCKED`, `reviewDecision: ""`, `reviews: []`, CI
  `test` SUCCESS at `dd06f68` (run 53306743448, completed
  2027-01-02T13:54:59Z — the head has moved since the section above named
  `a0740d2`; `dd06f68` is that section's own docs commit, and CI re-ran
  green on it). No approval exists to spend; nothing to answer.
- **The reviewer hold stands**: `abox pr-review-requests` at this head —
  users `[]`, teams `workers` — the team holds the request and no review
  has been filed. Requesting reviewers stays the supervisor's verb; the
  empty `reviewDecision` is not "nobody was ever asked".
- **Threads re-read**: comments on #6 — zero; comments on #19 — exactly
  one, the re-dispatch tick's registration note
  (IC_kwDOWqj1Xc8AAAAB7uqKZw, 2027-01-02T09:03:36Z); comments on #22 —
  zero; comments on #23 — now seven: continue_branch:23's six docs notes
  (its sixth dispatch landed since the section above) plus the
  checks_failing:23 note. No verdict, no question, no thread left unread;
  nothing bearing on this branch.
- **The registration finding stands, re-measured at this head**: the live
  body (read back via `gh pr view 19 --json body`) names #6 bare — no
  keyword, no `Refs`/`Part of` line. `check-close-verb.py` over the live
  body with `--branch issue-6` still answers `REFUSED, branch issue-6
  claims #6, named with nothing` (rc=1). Gap issue #22 is still OPEN with
  zero comments. The fix remains a human/supervisor body edit — a unit
  cannot rewrite the body (the edit verb adds labels only) — so it is
  carried, not fixed; until it lands, expect #6 to be re-offered after the
  merge, and the re-offered tick walks the already-satisfied path (#3419),
  it does not re-cut code.
- **PR #23's head moved again, CI green**: `d8da657` → `b322f7e` (fetched
  as `refs/pull/23/head`, equal to the API's `headRefOid`), and CI `test`
  reads SUCCESS at `b322f7e` (run 53307263731, completed
  2027-01-02T13:59:59Z). Still OPEN, `mergeable: MERGEABLE`,
  `mergeStateStatus: BLOCKED`, `reviewDecision: ""`, `reviews: []`. The
  zero-overlap claim was re-measured at the new head, not recalled:
  PR #23's merge-base with origin/main is `4275cc7` (current main), and
  the intersection of its 10-file diff (`4275cc7`..`b322f7e`) with this
  branch's 5-file footprint is EMPTY — the two PRs still merge cleanly in
  either order and no conflict work is owed by either. Its producer-side
  hook was re-verified at the new head, not carried on memory:
  `impl FindingHook for AlertProducer` sits at `agent.rs:419` on
  `b322f7e`. The coexistence note in the fifth-dispatch section stands
  unchanged; nothing on PR #23 is actionable from this branch.
- **New this round — PR #18's head moved and PR #14's overlap measured
  for the first time**: the open-PR list read back this round is #23,
  #19, #18, #17, #14, all OPEN, all BLOCKED, all CI-green at their own
  heads. PR #18 (issue-8) head moved `4f4d879` → `6fb56d8` (merge-base
  `eb3ef56`): its diff intersected with this branch's 5-file footprint —
  EMPTY. PR #14 (issue-5, head `3c13ee2`, merge-base `eb3ef56`) was named
  in the tenth round's open-PR list but was never intersected; measured
  this round: its 13-file diff (DECISIONS.md monolith, D-0021/22/23/30,
  events.rs, lib.rs, main.rs, state.rs, web/api.rs, web/mod.rs,
  tests/live_feed.rs, tests/telegram_alerts.rs, ui/components/lo-app.js)
  intersects this branch's footprint — EMPTY. PR #17 unchanged at
  `390ff07`, still empty. Every other open PR now carries a
  measured-empty intersection with this branch; no merge-order hazard
  exists beyond the #23 note above.
- **Scope premises re-measured, all hold**: `lo-settings` exists nowhere
  in `crates/` on origin/main (grep rc=1); the UI file lists of
  origin/main and origin/issue-5 are still identical (app.js, index.html,
  styles.css; components: lo-app.js, lo-finding-card.js,
  lo-status-bar.js); origin/main's `main.rs` carries no `SourceAgent`/
  `analyze_batch` wiring (grep rc=1); every `transition_finding` caller on
  origin/main sits inside `mod tests` (definition state.rs:280, `mod
  tests` opens :550, all eight caller hits at :666–739); #6's body still
  declares "Depends on: #5 (M4 UI/settings) and #4 (M3 finding
  lifecycle)"; issues #4, #5, #6 and #22 all read OPEN; PR #14's body
  still lists "Settings round-trip … and the settings form UI" under its
  "Owed (not landed)" section.
- **origin/main unchanged** since the section above: still `4275cc7`;
  merge-base with this branch `eb3ef56`; the base→main diff is 7 files,
  all DECISIONS/NEXT docs (D-0007/8/9/19/20, NEXT/checks-failing-10.md,
  NEXT/issue-2.md) — zero overlap with this branch's footprint
  (D-0033.md, NEXT/issue-6.md, alert/hook.rs, alert/mod.rs,
  tests/alert_routing.rs), consistent with the API's MERGEABLE. No
  conflict work is owed.
- **The dispatch premise adjudicated**: the owed list below carries scope
  adjudications, not unit work at this head — (1) settings UI → #5's
  component per #6's own dependency line; (2) runtime callers → #4/#5's
  seam (PR #23 CI-green at `b322f7e`, measured above); (3) the exit
  criterion's live half → the operator's smoke step; (4) re-review →
  discharged, re-verified at this head; (5) PR-body registration →
  human/supervisor, tracked as issue #22. None is work for this branch.
  The ledger's conclusion stands. This is the eleventh consecutive
  measurement-refutation of the dispatch premise (all rounds
  2027-01-02); no PR comment posted this round — the only actionable
  finding (#22) already sits on the PR thread and on the issue, and PR
  #23's head movement is visible on its own thread.

## What continue_branch #19 (twelfth dispatch, 2027-01-02) re-measured

The dispatch re-offered this branch on the premise that this page still
declares outstanding unit work at this head. It does not — and per the
standing rule neither the dispatch nor the page was taken on trust: every
carried claim was re-measured against live state before this section was
written. All hold. No unit work remains owed at this head; this round is
docs-only, no code changed.

- **PR #19** re-read at head `a68415f` (= local HEAD = `origin/issue-6`
  after `git fetch --prune origin`): OPEN, `mergeable: MERGEABLE`,
  `mergeStateStatus: BLOCKED`, `reviewDecision: ""`, `reviews: []`, CI
  `test` SUCCESS at `a68415f` (run 53309872666, completed
  2027-01-02T14:22:31Z — the head has moved since the section above named
  `dd06f68`; `a68415f` is that section's own docs commit, and CI re-ran
  green on it). No approval exists to spend; nothing to answer.
- **The reviewer hold stands**: `abox pr-review-requests` at this head —
  users `[]`, teams `workers` — the team holds the request and no review
  has been filed. Requesting reviewers stays the supervisor's verb; the
  empty `reviewDecision` is not "nobody was ever asked". Two tooling notes
  measured this round so the next tick does not re-spend calls on them:
  the gh shim's `pr-view` still carries no `reviewRequests` field (rc=2,
  same fixed field list), and this box's abox verb set has **no
  `pr-comments` verb** — PR threads are read through `issue-comments`
  (a PR is an issue in the REST sense), which is what the earlier rounds
  used and what this round used. `abox repo-status --ref <sha>` answers
  with a single check object `{"conclusion","name","status"}`, not a
  check-runs array — parse it as one object.
- **Threads re-read**: comments on #6 — zero; comments on #19 — exactly
  one, the re-dispatch tick's registration note
  (IC_kwDOWqj1Xc8AAAAB7uqKZw); comments on #22 — zero; comments on #23 —
  now eight: continue_branch:23's seven docs notes (its seventh dispatch
  landed since the section above) plus the checks_failing:23 note. No
  verdict, no question, no thread left unread; nothing bearing on this
  branch.
- **The registration finding stands, re-measured at this head**: the live
  body (read back via `gh pr view 19 --json body` into scratch) names #6
  bare — "Measured state of #6 on main:" and "The one missing requirement
  that belongs to #6:" — no keyword, no `Refs`/`Part of` line.
  `check-close-verb.py` over the live body with `--branch issue-6` still
  answers `REFUSED, branch issue-6 claims #6, named with nothing` (rc=1).
  Gap issue #22 is still OPEN with zero comments. The fix remains a
  human/supervisor body edit — a unit cannot rewrite the body (the edit
  verb adds labels only) — so it is carried, not fixed; until it lands,
  expect #6 to be re-offered after the merge, and the re-offered tick
  walks the already-satisfied path (#3419), it does not re-cut code.
- **PR #23's head moved again, CI green**: `b322f7e` → `3d6b9fd` (fetched
  as `refs/pull/23/head`, equal to the API's `headRefOid`), and CI `test`
  reads SUCCESS at `3d6b9fd` (run 53310422731, created
  2027-01-02T14:26:38Z). The zero-overlap claim was re-measured at the
  new head, not recalled: PR #23's merge-base with origin/main is
  `4275cc7` (current main), and the intersection of its 10-file diff
  (`4275cc7`..`3d6b9fd`) with this branch's 5-file footprint is EMPTY.
  Its producer-side hook was re-verified at the new head, not carried on
  memory: `impl FindingHook for AlertProducer` sits at `agent.rs:419` on
  `3d6b9fd`. The coexistence note in the fifth-dispatch section stands
  unchanged; nothing on PR #23 is actionable from this branch.
- **PR #18's head moved again**: `6fb56d8` → `83da17e` (merge-base
  `eb3ef56`), CI `test` SUCCESS there (run 53312175595, created
  2027-01-02T14:41:52Z). Its diff is now 20 files
  (`eb3ef56`..`83da17e`); the intersection with this branch's footprint
  is EMPTY — still no shared file with this branch.
- **PR #17 and #14 unchanged, re-confirmed**: #17 still `390ff07`
  (14-file diff, intersection empty), #14 still `3c13ee2` (14-file diff,
  intersection empty); both CI SUCCESS at their heads (`repo-status`).
  Every open PR now carries a measured-empty intersection with this
  branch at its current head; no merge-order hazard exists beyond the #23
  note above.
- **Scope premises re-measured, all hold**: `lo-settings` exists nowhere
  in `crates/` on origin/main (grep rc=1); the UI file lists of
  origin/main and origin/issue-5 are still identical (app.js, lo-app.js,
  lo-finding-card.js, lo-status-bar.js, index.html, styles.css);
  origin/main's `main.rs` carries no `SourceAgent`/`analyze_batch` wiring
  (grep rc=1); every `transition_finding` caller on origin/main sits
  inside `mod tests` (definition state.rs:280, all eight caller hits at
  :666–739); #6's body still declares "Depends on: #5 (M4 UI/settings)
  and #4 (M3 finding lifecycle)"; issues #4, #5, #6 and #22 all read
  OPEN; PR #14's body still lists "Settings round-trip … and the settings
  form UI" under its "Owed (not landed)" section.
- **origin/main unchanged** since the section above: still `4275cc7`;
  merge-base with this branch `eb3ef56`; the base→main diff is 7 files,
  all DECISIONS/NEXT docs (D-0007/8/9/19/20, NEXT/checks-failing-10.md,
  NEXT/issue-2.md) — zero overlap with this branch's footprint
  (D-0033.md, NEXT/issue-6.md, alert/hook.rs, alert/mod.rs,
  tests/alert_routing.rs), consistent with the API's MERGEABLE. No
  conflict work is owed.
- **The dispatch premise adjudicated**: the owed list below carries scope
  adjudications, not unit work at this head — (1) settings UI → #5's
  component per #6's own dependency line; (2) runtime callers → #4/#5's
  seam (PR #23 CI-green at `3d6b9fd`, measured above); (3) the exit
  criterion's live half → the operator's smoke step; (4) re-review →
  discharged, re-verified at this head; (5) PR-body registration →
  human/supervisor, tracked as issue #22. None is work for this branch.
  The ledger's conclusion stands. This is the twelfth consecutive
  measurement-refutation of the dispatch premise (all rounds
  2027-01-02); no PR comment posted this round — the only actionable
  finding (#22) already sits on the PR thread and on the issue, and PR
  #23's and #18's head movements are visible on their own threads.

## What continue_branch #19 (thirteenth dispatch, 2027-01-02) re-measured

The dispatch re-offered this branch on the premise that this page still
declares outstanding unit work at this head. It does not — and per the
standing rule neither the dispatch nor the page was taken on trust: every
carried claim was re-measured against live state before this section was
written. All hold. No unit work remains owed at this head; this round is
docs-only, no code changed.

- **PR #19** re-read at head `bf4d07f` (= local HEAD = `origin/issue-6`
  after `git fetch --prune origin`): OPEN, `mergeable: MERGEABLE`,
  `mergeStateStatus: BLOCKED`, `reviewDecision: ""`, `reviews: []`, CI
  `test` SUCCESS at `bf4d07f` (run 53313092631, completed
  2027-01-02T14:50:37Z — the head has moved since the section above named
  `a68415f`; `bf4d07f` is that section's own docs commit, and CI re-ran
  green on it). No approval exists to spend; nothing to answer.
- **The reviewer hold stands**: `abox pr-review-requests` at this head —
  users `[]`, teams `workers` — the team holds the request and no review
  has been filed. Requesting reviewers stays the supervisor's verb; the
  empty `reviewDecision` is not "nobody was ever asked".
- **Threads re-read**: comments on #6 — zero; comments on #19 — exactly
  one, the re-dispatch tick's registration note
  (IC_kwDOWqj1Xc8AAAAB7uqKZw, 2027-01-02T09:03:36Z); comments on #22 —
  zero; comments on #23 — now nine: continue_branch:23's eight docs notes
  (its eighth dispatch landed since the section above,
  2027-01-02T14:55:50Z) plus the checks_failing:23 note. No verdict, no
  question, no thread left unread; nothing bearing on this branch.
- **The registration finding stands, re-measured at this head**: the live
  body (read back via `gh pr view 19 --json body` into scratch) names #6
  bare — no keyword, no `Refs`/`Part of` line. `check-close-verb.py` over
  the live body with `--branch issue-6` still answers `REFUSED, branch
  issue-6 claims #6, named with nothing` (rc=1). Gap issue #22 is still
  OPEN with zero comments.
- **New this round — the "a unit cannot rewrite the body" verdict
  re-verified at the tooling level, not just by refused calls**: the gh
  shim's source translates `issue edit` to the `issue-add-label` verb
  only ("the issue-edit verb adds one label: pass --add-label"), carries
  no `pr edit` entry at all (it dies "no abox verb"), and the broker's
  full verb set (`abox verbs`) contains no body-edit verb —
  `issue-add-label`'s own description: "add one label to an issue
  (existing labels are kept; gh edits nothing else here)". So the
  canonical skill's `gh issue edit "$PR" --body-file` body-rewrite route
  is inexpressible on this broker; the #22 fix stays a human/supervisor
  act (web UI or broker-host-side gh), and no future tick should re-spend
  calls re-deriving this. Until it lands, expect #6 to be re-offered
  after the merge, and the re-offered tick walks the already-satisfied
  path (#3419), it does not re-cut code.
- **PR #23's head moved again, CI green**: `3d6b9fd` → `173549f` (fetched
  as `refs/pull/23/head`, equal to the API's `headRefOid`), and CI `test`
  reads SUCCESS at `173549f` (run 53313749063, completed
  2027-01-02T14:56:14Z). Still OPEN, `mergeable: MERGEABLE`,
  `mergeStateStatus: BLOCKED`, `reviewDecision: ""`. The zero-overlap
  claim was re-measured at the new head, not recalled: PR #23's
  merge-base with origin/main is `4275cc7` (current main), and the
  intersection of its 10-file diff (`4275cc7`..`173549f`) with this
  branch's 5-file footprint is EMPTY. Its producer-side hook was
  re-verified at the new head, not carried on memory: `impl FindingHook
  for AlertProducer` sits at `agent.rs:419` on `173549f`. Its diff now
  also carries `NEXT/issue-4-conflict.md` — a conflict-resolution
  artifact of issue-4's own tick; nothing actionable from this branch,
  and the coexistence note in the fifth-dispatch section stands
  unchanged.
- **PR #18's head moved again**: `83da17e` → `e1b556a` (merge-base
  `eb3ef56`), CI `test` SUCCESS there (run 53315538257, completed
  2027-01-02T15:11:37Z). Its diff is 20 files (`eb3ef56`..`e1b556a`);
  the intersection with this branch's footprint is EMPTY — still no
  shared file with this branch.
- **PR #17 and #14 unchanged, re-confirmed**: #17 still `390ff07`
  (CI SUCCESS, run 53271594321), #14 still `3c13ee2` (CI SUCCESS, run
  53260171942; its body still lists "Settings round-trip … and the
  settings form UI" under "Owed (not landed)"). Every open PR now carries
  a measured-empty intersection with this branch at its current head; no
  merge-order hazard exists beyond the #23 note above.
- **Scope premises re-measured, all hold**: `lo-settings` exists nowhere
  in `crates/` on origin/main (grep rc=1); the UI file lists of
  origin/main and origin/issue-5 are still identical (app.js, lo-app.js,
  lo-finding-card.js, lo-status-bar.js, index.html, styles.css);
  origin/main's `main.rs` carries no `SourceAgent`/`analyze_batch` wiring
  (grep rc=1); every `transition_finding` caller on origin/main sits
  inside `mod tests` (definition state.rs:280, all eight caller hits at
  :666–739); #6's body still declares "Depends on: #5 (M4 UI/settings)
  and #4 (M3 finding lifecycle)"; issues #4, #5, #6 and #22 all read
  OPEN.
- **origin/main unchanged** since the section above: still `4275cc7`;
  merge-base with this branch `eb3ef56`; the base→main diff is 7 files,
  all DECISIONS/NEXT docs (D-0007/8/9/19/20, NEXT/checks-failing-10.md,
  NEXT/issue-2.md) — zero overlap with this branch's footprint
  (D-0033.md, NEXT/issue-6.md, alert/hook.rs, alert/mod.rs,
  tests/alert_routing.rs), consistent with the API's MERGEABLE. No
  conflict work is owed.
- **The dispatch premise adjudicated**: the owed list below carries scope
  adjudications, not unit work at this head — (1) settings UI → #5's
  component per #6's own dependency line; (2) runtime callers → #4/#5's
  seam (PR #23 CI-green at `173549f`, measured above); (3) the exit
  criterion's live half → the operator's smoke step; (4) re-review →
  discharged, re-verified at this head; (5) PR-body registration →
  human/supervisor, tracked as issue #22, now proven at verb-list level
  above. None is work for this branch. The ledger's conclusion stands.
  This is the thirteenth consecutive measurement-refutation of the
  dispatch premise (all rounds 2027-01-02); no PR comment posted this
  round — the only actionable finding (#22) already sits on the PR
  thread and on the issue, and PR #23's and #18's head movements are
  visible on their own threads.

## What continue_branch #19 (fourteenth dispatch, 2027-01-02) re-measured

The dispatch re-offered this branch on the premise that this page still
declares outstanding unit work at this head. It does not — and per the
standing rule neither the dispatch nor the page was taken on trust: every
carried claim was re-measured against live state before this section was
written. All hold. No unit work remains owed at this head; this round is
docs-only, no code changed.

- **PR #19** re-read at head `bc1a440` (= local HEAD = `origin/issue-6`
  after `git fetch --prune origin`): OPEN, `mergeable: MERGEABLE`,
  `mergeStateStatus: BLOCKED`, `reviewDecision: ""`, `reviews: []`, CI
  `test` SUCCESS at `bc1a440` (run 53316537033, completed
  2027-01-02T15:20:02Z — the head has moved since the section above named
  `bf4d07f`; `bc1a440` is that section's own docs commit, and CI re-ran
  green on it). No approval exists to spend; nothing to answer.
- **The reviewer hold stands**: `abox pr-review-requests` at this head —
  users `[]`, teams `workers` — the team holds the request and no review
  has been filed. Requesting reviewers stays the supervisor's verb; the
  empty `reviewDecision` is not "nobody was ever asked".
- **Threads re-read**: comments on #6 — zero; comments on #19 — exactly
  one, the re-dispatch tick's registration note
  (IC_kwDOWqj1Xc8AAAAB7uqKZw, 2027-01-02T09:03:36Z); comments on #22 —
  zero; comments on #23 — now ten: continue_branch:23's nine docs notes
  (its ninth dispatch landed 2027-01-02T15:26:42Z) plus the
  checks_failing:23 note. No verdict, no question, no thread left unread;
  nothing bearing on this branch.
- **The registration finding stands, re-measured at this head**: the live
  body (read back via `gh pr view 19 --json body` into scratch) names #6
  bare — no keyword, no `Refs`/`Part of` line. `check-close-verb.py` over
  the live body with `--branch issue-6` still answers `REFUSED, branch
  issue-6 claims #6, named with nothing` (rc=1). Gap issue #22 is still
  OPEN with zero comments. The fix remains a human/supervisor body edit —
  proven at the verb-list level in the section above; no future tick
  should re-spend calls re-deriving it.
- **PR #23's head moved again, CI green**: `173549f` → `8f9034c` (fetched
  as `refs/pull/23/head`, equal to the API's `headRefOid`), and CI `test`
  reads SUCCESS at `8f9034c` (run 53317225966, created
  2027-01-02T15:25:09Z). Still OPEN, `mergeable: MERGEABLE`,
  `mergeStateStatus: BLOCKED`, `reviewDecision: ""`. The zero-overlap
  claim was re-measured at the new head, not recalled: PR #23's
  merge-base with origin/main is `4275cc7` (current main), and the
  intersection of its 10-file diff (`4275cc7`..`8f9034c`) with this
  branch's 5-file footprint is EMPTY. Its producer-side hook was
  re-verified at the new head, not carried on memory: `impl FindingHook
  for AlertProducer` sits at `agent.rs:419` on `8f9034c`. The
  coexistence note in the fifth-dispatch section stands unchanged;
  nothing on PR #23 is actionable from this branch.
- **PR #18's head moved again**: `e1b556a` → `6d91e1d` (merge-base
  `eb3ef56`), CI `test` SUCCESS there (run 53319227890, created
  2027-01-02T15:42:18Z). Its diff is 20 files (`eb3ef56`..`6d91e1d`);
  the intersection with this branch's footprint is EMPTY — still no
  shared file with this branch.
- **PR #17 and #14 unchanged, re-confirmed**: #17 still `390ff07` (CI
  SUCCESS), #14 still `3c13ee2` (CI SUCCESS; its body still lists
  "Settings round-trip … and the settings form UI" under "Owed (not
  landed)"). Every open PR now carries a measured-empty intersection with
  this branch at its current head; no merge-order hazard exists beyond
  the #23 note above.
- **Scope premises re-measured, all hold**: `lo-settings` exists nowhere
  in `crates/` on origin/main (grep rc=1); the UI file lists of
  origin/main and origin/issue-5 are still identical (app.js, lo-app.js,
  lo-finding-card.js, lo-status-bar.js, index.html, styles.css);
  origin/main's `main.rs` carries no `SourceAgent`/`analyze_batch` wiring
  (grep rc=1); every `transition_finding` caller on origin/main sits
  inside `mod tests` (definition state.rs:280, `mod tests` opens :550,
  all eight caller hits at :666–739); #6's body still declares "Depends
  on: #5 (M4 UI/settings) and #4 (M3 finding lifecycle)"; issues #4, #5,
  #6 and #22 all read OPEN.
- **origin/main unchanged** since the section above: still `4275cc7`;
  merge-base with this branch `eb3ef56`; the base→main diff is 7 files,
  all DECISIONS/NEXT docs (D-0007/8/9/19/20, NEXT/checks-failing-10.md,
  NEXT/issue-2.md) — zero overlap with this branch's footprint
  (D-0033.md, NEXT/issue-6.md, alert/hook.rs, alert/mod.rs,
  tests/alert_routing.rs), consistent with the API's MERGEABLE. No
  conflict work is owed.
- **The dispatch premise adjudicated**: the owed list below carries scope
  adjudications, not unit work at this head — (1) settings UI → #5's
  component per #6's own dependency line; (2) runtime callers → #4/#5's
  seam (PR #23 CI-green at `8f9034c`, measured above); (3) the exit
  criterion's live half → the operator's smoke step; (4) re-review →
  discharged, re-verified at this head; (5) PR-body registration →
  human/supervisor, tracked as issue #22. None is work for this branch.
  The ledger's conclusion stands. This is the fourteenth consecutive
  measurement-refutation of the dispatch premise (all rounds
  2027-01-02); no PR comment posted this round — the only actionable
  finding (#22) already sits on the PR thread and on the issue, and PR
  #23's and #18's head movements are visible on their own threads.

## What continue_branch #19 (fifteenth dispatch, 2027-01-02) re-measured

The dispatch re-offered this branch on the premise that this page still
declares outstanding unit work at this head. It does not — and per the
standing rule neither the dispatch nor the page was taken on trust: every
carried claim was re-measured against live state before this section was
written. All hold. No unit work remains owed at this head; this round is
docs-only, no code changed.

- **PR #19** re-read at head `a75c1d1` (= local HEAD = `origin/issue-6`
  after `git fetch --prune origin`): OPEN, `mergeable: MERGEABLE`,
  `mergeStateStatus: BLOCKED`, `reviewDecision: ""`, `reviews: []`, CI
  `test` SUCCESS at `a75c1d1` (run 53320006274, completed
  2027-01-02T15:49:46Z — the head has moved since the section above named
  `bc1a440`; `a75c1d1` is that section's own docs commit, and CI re-ran
  green on it). No approval exists to spend; nothing to answer.
- **The reviewer hold stands**: `abox pr-review-requests` at this head —
  users `[]`, teams `workers` — the team holds the request and no review
  has been filed. Requesting reviewers stays the supervisor's verb; the
  empty `reviewDecision` is not "nobody was ever asked".
- **Threads re-read**: comments on #6 — zero; comments on #19 — exactly
  one, the re-dispatch tick's registration note
  (IC_kwDOWqj1Xc8AAAAB7uqKZw, 2027-01-02T09:03:36Z); comments on #22 —
  zero; comments on #23 — now eleven: continue_branch:23's ten docs notes
  (its tenth dispatch landed 2027-01-02T15:56:07Z, after the section
  above) plus the checks_failing:23 note. No verdict, no question, no
  thread left unread; nothing bearing on this branch.
- **The registration finding stands, re-measured at this head**: the live
  body (read back via `gh pr view 19 --json body` into scratch) names #6
  bare — no keyword, no `Refs`/`Part of` line. `check-close-verb.py` over
  the live body with `--branch issue-6` still answers `REFUSED, branch
  issue-6 claims #6, named with nothing` (rc=1). Gap issue #22 is still
  OPEN with zero comments. The fix remains a human/supervisor body edit —
  proven at the verb-list level in the thirteenth-dispatch section; no
  future tick should re-spend calls re-deriving it.
- **PR #23's head moved again, CI green**: `8f9034c` → `788eeb7` (fetched
  as `refs/pull/23/head`). CI `test` reads success at `788eeb7`
  (`abox repo-status --ref`, single check object). Its merge-base with
  origin/main is still `4275cc7` (current main), and the intersection of
  its 10-file diff (`4275cc7`..`788eeb7`) with this branch's 5-file
  footprint (re-derived this round from `git diff --name-only eb3ef56
  HEAD`, not recalled: D-0033.md, NEXT/issue-6.md, alert/hook.rs,
  alert/mod.rs, tests/alert_routing.rs) is EMPTY. Its producer-side hook
  was re-verified at the new head, not carried on memory:
  `impl FindingHook for AlertProducer` sits at `agent.rs:419` on
  `788eeb7`. The coexistence note in the fifth-dispatch section stands
  unchanged; nothing on PR #23 is actionable from this branch.
- **PR #18's head moved again**: `6d91e1d` → `a0de822` (merge-base
  `eb3ef56`), CI `test` success there (`repo-status`). Its diff is 20
  files (`eb3ef56`..`a0de822`); the intersection with this branch's
  footprint is EMPTY — still no shared file with this branch.
- **PR #17 and #14 unchanged, re-confirmed**: #17 still `390ff07` (21-file
  diff from `eb3ef56`, intersection empty, CI success), #14 still
  `3c13ee2` (14-file diff, intersection empty, CI success; its body still
  lists "Settings round-trip … and the settings form UI" under "Owed (not
  landed)", re-read from the live body this round). Every open PR now
  carries a measured-empty intersection with this branch at its current
  head; no merge-order hazard exists beyond the #23 note above.
- **Scope premises re-measured, all hold**: `lo-settings` exists nowhere
  in `crates/` on origin/main (grep rc=1); the UI file lists of
  origin/main and origin/issue-5 are still identical (diff rc=0 —
  app.js, lo-app.js, lo-finding-card.js, lo-status-bar.js, index.html,
  styles.css); origin/main's `main.rs` carries no `SourceAgent`/
  `analyze_batch` wiring (grep rc=1); every `transition_finding` caller
  on origin/main sits inside `mod tests` (definition state.rs:280, all
  eight caller hits at :666–739, re-grepped this round); #6's body still
  declares "Depends on: #5 (M4 UI/settings) and #4 (M3 finding
  lifecycle)" (re-read from the live issue body); issues #4, #5, #6 and
  #22 all read OPEN.
- **origin/main unchanged** since the section above: still `4275cc7`;
  merge-base with this branch `eb3ef56`; the base→main diff is 7 files,
  all DECISIONS/NEXT docs (D-0007/8/9/19/20, NEXT/checks-failing-10.md,
  NEXT/issue-2.md) — zero overlap with this branch's footprint,
  consistent with the API's MERGEABLE. No conflict work is owed.
- **The dispatch premise adjudicated**: the owed list below carries scope
  adjudications, not unit work at this head — (1) settings UI → #5's
  component per #6's own dependency line; (2) runtime callers → #4/#5's
  seam (PR #23 CI-green at `788eeb7`, measured above); (3) the exit
  criterion's live half → the operator's smoke step; (4) re-review →
  discharged, re-verified at this head; (5) PR-body registration →
  human/supervisor, tracked as issue #22. None is work for this branch.
  The ledger's conclusion stands. This is the fifteenth consecutive
  measurement-refutation of the dispatch premise (all rounds
  2027-01-02); no PR comment posted this round — the only actionable
  finding (#22) already sits on the PR thread and on the issue, and PR
  #23's and #18's head movements are visible on their own threads.

## What continue_branch #19 (sixteenth dispatch, 2027-01-02) re-measured

The dispatch re-offered this branch on the premise that this page still
declares outstanding unit work at this head. It does not — and per the
standing rule neither the dispatch nor the page was taken on trust: every
carried claim was re-measured against live state before this section was
written. All hold. No unit work remains owed at this head; this round is
docs-only, no code changed.

- **PR #19** re-read at head `6846e59` (= local HEAD = `origin/issue-6`
  after `git fetch --prune origin`): OPEN, `mergeable: MERGEABLE`,
  `mergeStateStatus: BLOCKED`, `reviewDecision: ""`, `reviews: []`, CI
  `test` SUCCESS at `6846e59` (run 53323431102, completed
  2027-01-02T16:18:05Z — the head has moved since the section above named
  `a75c1d1`; `6846e59` is that section's own docs commit, and CI re-ran
  green on it). No approval exists to spend; nothing to answer.
- **The reviewer hold stands**: `abox pr-review-requests` at this head —
  users `[]`, teams `workers` — the team holds the request and no review
  has been filed. Requesting reviewers stays the supervisor's verb; the
  empty `reviewDecision` is not "nobody was ever asked".
- **Threads re-read**: comments on #6 — zero; comments on #19 — exactly
  one, the re-dispatch tick's registration note
  (issuecomment-8303315559, 2027-01-02T09:03:36Z); comments on #22 —
  zero; comments on #23 — now twelve: continue_branch:23's eleven docs
  notes (its eleventh dispatch landed 2027-01-02T16:26:46Z) plus the
  checks_failing:23 note. No verdict, no question, no thread left unread;
  nothing bearing on this branch.
- **The registration finding stands, re-measured at this head**: the live
  body (read back via `gh pr view 19 --json body` into scratch) names #6
  bare — no keyword, no `Refs`/`Part of` line. `check-close-verb.py` over
  the live body with `--branch issue-6` still answers `REFUSED, branch
  issue-6 claims #6, named with nothing` (rc=1). Gap issue #22 is still
  OPEN with zero comments. The fix remains a human/supervisor body edit —
  proven at the verb-list level in the thirteenth-dispatch section; no
  future tick should re-spend calls re-deriving it.
- **PR #23's head moved again, CI green**: `788eeb7` → `d31521f` (fetched
  as `refs/pull/23/head`). CI `test` reads success at `d31521f`
  (`abox repo-status --ref`, single check object). Its merge-base with
  origin/main is still `4275cc7` (current main), and the intersection of
  its 10-file diff (`4275cc7`..`d31521f`) with this branch's 5-file
  footprint (re-derived this round from `git diff --name-only eb3ef56
  HEAD`, not recalled: D-0033.md, NEXT/issue-6.md, alert/hook.rs,
  alert/mod.rs, tests/alert_routing.rs) is EMPTY. Its producer-side hook
  was re-verified at the new head, not carried on memory:
  `impl FindingHook for AlertProducer` sits at `agent.rs:419` on
  `d31521f`. The coexistence note in the fifth-dispatch section stands
  unchanged; nothing on PR #23 is actionable from this branch.
- **PR #18's head moved again**: `a0de822` → `24c2f3f` (merge-base
  `eb3ef56`), CI `test` success there (`repo-status`). Its diff is 20
  files (`eb3ef56`..`24c2f3f`); the intersection with this branch's
  footprint is EMPTY — still no shared file with this branch.
- **PR #17 and #14 unchanged, re-confirmed**: #17 still `390ff07` (21-file
  diff from `eb3ef56`, intersection empty, CI success), #14 still
  `3c13ee2` (14-file diff, intersection empty, CI success; its body still
  lists "Settings round-trip … and the settings form UI" under "Owed (not
  landed)", re-read from the live body this round). Every open PR now
  carries a measured-empty intersection with this branch at its current
  head; no merge-order hazard exists beyond the #23 note above.
- **Scope premises re-measured, all hold**: `lo-settings` exists nowhere
  in `crates/` on origin/main (grep rc=1); the UI file lists of
  origin/main and origin/issue-5 are still identical (diff rc=0);
  origin/main's `main.rs` carries no `SourceAgent`/`analyze_batch` wiring
  (grep rc=1); every `transition_finding` caller on origin/main sits
  inside `mod tests` (definition state.rs:280, all eight caller hits at
  :666–739, re-grepped this round); #6's body still declares "Depends on:
  #5 (M4 UI/settings) and #4 (M3 finding lifecycle)" (re-read from the
  live issue body); issues #4, #5, #6 and #22 all read OPEN.
- **origin/main unchanged** since the section above: still `4275cc7`;
  merge-base with this branch `eb3ef56`; the base→main diff is 7 files,
  all DECISIONS/NEXT docs (D-0007/8/9/19/20, NEXT/checks-failing-10.md,
  NEXT/issue-2.md) — zero overlap with this branch's footprint,
  consistent with the API's MERGEABLE. No conflict work is owed.
- **The dispatch premise adjudicated**: the owed list below carries scope
  adjudications, not unit work at this head — (1) settings UI → #5's
  component per #6's own dependency line; (2) runtime callers → #4/#5's
  seam (PR #23 CI-green at `d31521f`, measured above); (3) the exit
  criterion's live half → the operator's smoke step; (4) re-review →
  discharged, re-verified at this head; (5) PR-body registration →
  human/supervisor, tracked as issue #22. None is work for this branch.
  The ledger's conclusion stands. This is the sixteenth consecutive
  measurement-refutation of the dispatch premise (all rounds
  2027-01-02); no PR comment posted this round — the only actionable
  finding (#22) already sits on the PR thread and on the issue, and PR
  #23's and #18's head movements are visible on their own threads.

## What is still owed (scope calls carried forward; one new item this round)

- The settings UI half of #6 — token/chat fields and the send-test button
  in lo-settings — is issue #5's scope (the lo-settings component does not
  exist yet; PR #14's branch carries the start [corrected 2027-01-02 —
  measured: it carries no start; see the measurements section above]).
  This branch deliberately did not build it; #6's endpoint is reachable
  and proven, the button is the missing UI, and building the component
  here would build #5's scope on an unmerged base.
- The runtime callers of `transition_finding` — #4's detection loop and
  #5's status-change producers — are unimplemented scope on their own
  issues. AlertHook is the mechanism they will drive; until they exist, no
  production transition fires routing. This is the same mechanism/producer
  split PR #15 drew for `route` itself. (Updated 2027-01-02, fifth
  dispatch: #4's detection loop is now proposed by open PR #23, which
  carries its own `AlertProducer` hook — measured zero file overlap with
  this branch, so nothing is owed here; the runtime's choice between the
  two hooks belongs to the unlanded wiring, not to this branch. Sixth
  dispatch: PR #23's head moved to `a40cd26`; zero file overlap re-measured
  at the new head — see the section above. Seventh dispatch: PR #23's head
  moved again to `28463c3` and its CI now reads FAILURE there (run
  53293998209) — issue-4's to fix, measured above; zero file overlap
  re-measured at the new head, still empty. Eighth dispatch: PR #23's
  head moved again to `5940379` and its CI now reads SUCCESS there (run
  53297899600) — the FAILURE above is superseded, its check
  dispositioned on #23's own thread; zero file overlap re-measured at the
  new head (10 vs 5 files), still empty. Ninth dispatch: PR #23's head
  moved again to `cbc3b27` with CI SUCCESS there (run 53300994528) — zero
  file overlap re-measured at the new head (10 vs 5 files), still empty;
  its `AlertProducer` hook re-verified at the new head (`impl FindingHook
  for AlertProducer`, `agent.rs:419` on `cbc3b27`). Tenth dispatch:
  head moved again to `d8da657`, CI SUCCESS there (run 53304211886);
  zero file overlap re-measured at the new head (10 vs 5 files), still
  empty; `AlertProducer` re-verified at `agent.rs:419` on `d8da657`.
  Also new this round: PR #17 and #18 measured — zero overlap with this
  branch's footprint for both. Eleventh dispatch: PR #23's head moved
  again to `b322f7e`, CI SUCCESS there (run 53307263731); zero file
  overlap re-measured at the new head (10 vs 5 files), still empty;
  `AlertProducer` re-verified at `agent.rs:419` on `b322f7e`. PR #18's
  head moved to `6fb56d8` — overlap re-measured at the new head, still
  empty; PR #14 (`3c13ee2`) overlap measured for the first time — empty.
  Every other open PR now carries a measured-empty intersection with
  this branch. Twelfth dispatch: PR #23's head moved again to `3d6b9fd`,
  CI SUCCESS there (run 53310422731); zero file overlap re-measured at
  the new head (10 vs 5 files), still empty; `AlertProducer` re-verified
  at `agent.rs:419` on `3d6b9fd`. PR #18's head moved again to `83da17e`
  (20-file diff), CI SUCCESS there (run 53312175595) — overlap
  re-measured at the new head, still empty. Thirteenth dispatch: PR #23's
  head moved again to `173549f`, CI SUCCESS there (run 53313749063); zero
  file overlap re-measured at the new head (10 vs 5 files), still empty;
  `AlertProducer` re-verified at `agent.rs:419` on `173549f`; its diff
  now also carries `NEXT/issue-4-conflict.md` (issue-4's own
  conflict-resolution artifact). PR #18's head moved again to `e1b556a`
  (20-file diff), CI SUCCESS there (run 53315538257) — overlap
  re-measured at the new head, still empty. Fourteenth dispatch: PR
  #23's head moved again to `8f9034c`, CI SUCCESS there (run
  53317225966); zero file overlap re-measured at the new head (10 vs 5
  files), still empty; `AlertProducer` re-verified at `agent.rs:419` on
  `8f9034c`. PR #18's head moved again to `6d91e1d` (20-file diff), CI
  SUCCESS there (run 53319227890) — overlap re-measured at the new
  head, still empty. Fifteenth dispatch: PR #23's head moved again to
  `788eeb7`, CI success there; zero file overlap re-measured at the new
  head (10 vs 5 files), still empty; `AlertProducer` re-verified at
  `agent.rs:419` on `788eeb7`. PR #18's head moved again to `a0de822`
  (20-file diff), CI success there — overlap re-measured at the new
  head, still empty. Sixteenth dispatch: PR #23's head moved again to
  `d31521f`, CI success there; zero file overlap re-measured at the new
  head (10 vs 5 files), still empty; `AlertProducer` re-verified at
  `agent.rs:419` on `d31521f`. PR #18's head moved again to `24c2f3f`
  (20-file diff), CI success there — overlap re-measured at the new
  head, still empty.)
- The exit criterion's live half — a critical fixture finding arriving in
  the actual test chat — stays the operator's smoke step, per the ticket's
  own pattern (tests never touch the real network; the mocked-API proof is
  the CI-verifiable half).
- Re-review after push — discharged 2027-01-02 by continue_branch:19: the
  read-back above shows no approval existed to spend (reviews `[]`), CI
  SUCCESS, MERGEABLE, and nothing to answer. If a review is ever filed and
  a new head then lands, the same read-back applies again — approvals do
  not survive a new head in this repo.
- **New this round — PR #19 body registration (human/supervisor action; a
  unit tick cannot fix it)**: the live body names #6 bare, so the open PR
  registers no claim and the merge closes nothing (checker REFUSED, rc=1 —
  evidence and consequences in the re-dispatch section above; gap issue
  #22; PR comment on #19). The fix is a body edit: `Refs #6` plus what
  stays unfinished (the settings-UI half of scope items 3–4, owed to #5 by
  this ticket's own "Depends on" line) — or a documented keyword touching
  the number if the ticket is judged fully delivered by the merge. Body
  edits are refused to units (the edit verb adds labels only), so the
  finding is surfaced, not fixed. (Re-verified 2027-01-02, thirteenth
  dispatch, at the tooling level: the gh shim translates `issue edit` to
  `issue-add-label` only, carries no `pr edit` verb at all, and the
  broker's full verb set (`abox verbs`) contains no body-edit verb —
  `issue-add-label`'s own description says "gh edits nothing else here";
  the skill's `gh issue edit "$PR" --body-file` route is inexpressible on
  this broker. See the thirteenth-dispatch section.) (Re-verified 2027-01-02,
  fifteenth dispatch: checker still REFUSED rc=1 over the live body at
  head `a75c1d1`; #22 still OPEN with zero comments; PR #19's single
  thread comment is still the registration note.) (Re-verified 2027-01-02,
  sixteenth dispatch: checker still REFUSED rc=1 over the live body at
  head `6846e59`; #22 still OPEN with zero comments; PR #19's single
  thread comment is still the registration note.)

## Constraints a stranger would break

- AlertHook spawns; it never blocks. Do not add `block_on` (panics inside a
  runtime) or make `FindingHook` async (rewrites D-0017's merged API while
  #4 is being written against it) — the guard-and-spawn shape is the
  decision, not an oversight.
- tests/alert_routing.rs asserts exact hit counts through mockito's
  `matched()` (default expectation: exactly 1). A second `sendMessage`
  breaks the assertion; that is the cooldown proof, keep it.
- `State::alert_claimed` is `#[cfg(test)]` — integration targets cannot
  see it. The "never claims" half of the below-threshold proof lives in
  the router's unit test, not in alert_routing.rs.
- Do not re-declare #6 satisfied without re-measuring: the `Part of`
  phrase on a merged PR is a refused claim, and the measurement that
  found the gap is this page's first section.