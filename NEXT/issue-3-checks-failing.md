# issue-3 — checks-failing round on PR #9 (wave: checks_failing:9, 2027-01-02)

## What this branch shipped (this round)

- D-0015 — the CI-red test `rotation_without_a_readable_old_file_switches_cleanly`
  is fixed. The old shape (unlink + recreate) left the inode switch to the
  allocator: when the freed inode came back — routine on ext4-class allocators —
  `tail::plan` took `Continue` at the old offset and the read yielded
  `["new2"]`, the CI failure at `6e4cbff` byte for byte (reproduced through
  `read_delta` by a scratch probe forcing the same-inode state; no other plan
  state yields it). The replacement is now created under a staging name while
  the old inode is still linked at the path — two live files never share an
  inode, so the switch is structural, not allocator-dependent — then renamed
  into place, with a premise assertion pinning the inode difference. The pure
  `Switched` decision stays pinned at the `tail::plan` unit level.
- D-0016 — the sshd builtin rule now requires the `[preauth]` marker, so the
  pattern matches the family's declared surface; the post-auth
  `Connection closed by <peer> port <n>` form survives. New pinning test
  (`builtin_ssh_rule_requires_the_preauth_marker`) asserts both halves. Measured
  cost: zero — all 16 sshd noise lines in the corpus carry `[preauth]`, and the
  benchmark is unchanged (94.3% suppressed, zero signal loss).
- PR #9 body correction — delivered as a comment, not a body edit. The
  "Residual, not blocking" note named the wrong test: the CI failure was the
  rotation test (allocator-dependent, D-0015), not the
  `appended_bytes_are_read_once` flake. The corrected note is pinned to the PR
  as a comment (issuecomment-8296995167). The body itself still carries the
  stale note: this box's broker exposes no body-edit verb (measured —
  `gh issue edit 9 --body-file ...` exits 2 with "the issue-edit verb adds one
  label"; the verb list has no body-edit entry), and shared infra is not
  patched or bypassed unilaterally. That gap is the operator's call.

## What is still owed

- Re-review. The head moves past `6e4cbff`, which hermesvicowa reviewed at
  2027-01-02T02:01:37Z; `CHANGES_REQUESTED` stands until a fresh review. Both
  blocking items of that review are addressed here (structural test fix; body
  note corrected via comment, since the body cannot be rewritten from this
  box) and the non-blocking sshd scope item is fixed with a pinning test —
  the reviewer's re-review decides. Requesting the review is not a unit verb
  (H-0010); the supervisor pokes on its own schedule.
- CI must re-run green on the new head. The failing mode is gone structurally
  (D-0015), not dodged; a red re-run would be a new defect, not this one
  recurring.
- The `appended_bytes_are_read_once` flake — observed twice under first
  full-workspace build load on the author's machine, never in CI, never in the
  reviewer's full runs, not reproduced here (passed in this round's
  `make verify`). Not diagnosed, not fixed. If it recurs, it wants its own
  issue. Correcting the earlier page: it was never the CI failure.
- Issue #2 stays open on purpose: its scope rides in this branch but its
  closure belongs to its own evidence path. If this PR merges, the next #2
  tick should take the satisfied-by-main path (measure, comment, close), not
  re-derive. (Carried forward from the earlier page, still true.)

## Constraints a stranger would break

- Do not "simplify" the rotation test back to unlink+create. That shape is
  racy on ext4-class allocators — the inode switch must stay structural
  (D-0015).
- The sshd builtin rule now requires `[preauth]`. Widening it toward
  `Failed password`-shaped evidence, or dropping the marker, would suppress
  lines no decision declared noise — the corpus keeps such lines unmatched on
  purpose; keep the pinning test red before widening a rule. (Carried forward
  from the earlier page, narrowed by D-0016.)
- Noise-corpus ground truth is parsed severity: every signal line parses at or
  above `Severity::NOISE_FLOOR` via a `<N>` prefix or an embedded severity
  word. A new signal line without one silently becomes "noise" to the
  benchmark's arithmetic. (Carried forward.)
- The stack lives on `issue-3` only. Do not push `issue-2` or the at-risk
  bundle from this tree; the two branches carry the same commits. (Carried
  forward.)