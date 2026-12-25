# Plan: v1e1d-plan (tag comments that stay right; a lighter project model)

<!-- task-router plan v1. Edit only checkboxes; change the plan with amend_plan. -->

Request: build V1e-1d of `docs/plans/v1e1-outline.md` (row V1e-1d; decisions D620–D639): (1) a comment-only stale
record is corrected, (2) one comment names several tags by position (`# 3.12, 3.13`), (3) the YAML tree is dropped after
the `Value` is built and `Value` gets compact (D499, D565). Sources: main spec
`docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` §12 D420, D427, D429, D431, D432, D437–D440, D499, D565, D567,
D574, §14.1 "V1e-1c close-out" ("Carry-overs to V1e-1d" (1)–(3)); V
`docs/superpowers/specs/2026-11-12-variable-resolution-design.md` §5.4 step 6, §5.7, §5.9 ("What resolved anyway writes",
"A later run"), S55, S62, rows 76, 87; `.superpowers/sdd/2026-12-10-v1e1c/final-review-1.md` answer 1;
`.superpowers/sdd/2026-12-08-v1e1/rss-after.md`; `git show handoff:.superpowers/sdd/handoff-2026-12-10.md`.

Scope check against "V1e-1c close-out": its other carry-overs are not 1d's: X1 for `!reference` (recorded, no row), the
`<local>` failure texts (V1e-2a, D654), the N1 widening (V1e-2b). Its accepted acceptance gaps stay accepted.

Branch and review status:
- Branch `v1e1d`, worktree `/home/pallon/projects/pin-toolkit/.worktrees/v1e1d`, from `main`. **BA = the `main` commit
  T0 names** (never `merge-base`, D343). Planned against `d204f365`.
- **V1e-2a runs in parallel.** Whichever merges second rebases and repeats T0 (greps §A.3, line numbers, names, BA).
  As planned, 1d edits **no line of `crates/pin-core/src/run/pass/follow.rs`** (`run_paths_left` keeps calling
  `yaml::tree_within`, whose signature stays); the outline's remark that it does is obsolete unless T0 finds otherwise.
  Files both touch, in different places: `pin-core/src/plugin.rs` (2a: `ProjectEnv.local`; 1d: `Plugin::record_slot`),
  `README.md`, `tests/readme_keys.rs`, both specs.
- Review dir `$RD = /home/pallon/projects/pin-toolkit/.superpowers/sdd/2026-12-23-v1e1d/` (not committed).
- Plan review (`$RD/plan-review.md`): approve-with-fixes; all findings verified and applied, §P. Owner overview and
  questions: `$RD/overview.md`; §L.

Invariants:
- ENV: `cd <wt> && source /home/pallon/projects/pin-toolkit/.tmp/env.sh && export CARGO_TARGET_DIR=/home/pallon/projects/pin-toolkit/.worktrees/.target-<name>`
  (rustc 1.99.1; sets `CARGO_HOME`, `CARGO_INCREMENTAL=0`, `XDG_CACHE_HOME`, `PATH`). `<name>` = `v1e1d` or `v1e1d-<lane>`.
  GATE = ENV `&& bash scripts/gate.sh`. NIX = ENV `&& bash scripts/nix-check.sh --fallback`. The repository moved: any
  `pin-ci-images` path in an older plan now reads `pin-toolkit`.
- Disk: at most two targets of this milestone at once; before a Fork `df --output=avail -BG . | tail -1` ≥ 45 GB per lane
  opened (V1e-2a builds too). The serial target is deleted before a Fork.
- TC `<f>` = `cargo test -p pin-core --all-features -- <f> && cargo clippy -p pin-core --all-targets --all-features -- -D warnings`;
  TG `<f>` = `INSTA_UPDATE=no cargo test -p pin-gitlab-ci -- <f> && cargo clippy -p pin-gitlab-ci --all-targets -- -D warnings`;
  TT `<f>` = `INSTA_UPDATE=no cargo test -p pin-toolkit -- <f> && cargo clippy -p pin-toolkit --all-targets -- -D warnings`.
  TA = `INSTA_UPDATE=no cargo test -p pin-toolkit --test variables_anyway --test variables_anyway_families_scope && cargo
  clippy -p pin-toolkit --all-targets -- -D warnings` (`TT <f>` filters test *names*, never file names). **A filter that runs 0
  tests is a failure**: the commit body quotes each `N passed`, N > 0.
  LEGS, BUILDS, DRIFT as in `docs/plans/v1b-pipeline-merge.md` §Invariants. MEM = `cargo test -p pin-gitlab-ci --release
  --test budget_memory -- --include-ignored --nocapture --test-threads=1 <test>` (never in a gate; not beside another build).
- SNAP0: no `.snap` modified or deleted vs BA; new ones only with prefix `model_parity__`; no `.snap.new`. GOLD:
  `git diff --quiet "$BA" -- 'crates/pin-toolkit/tests/snapshots/{follow_base,variables_anyway,anyway_keys_off}__*'`
  (T0 confirms that no golden holds a changed row). PARITY (from T1): `git diff --quiet "$T1" -- 'crates/pin-gitlab-ci/tests/snapshots/model_parity__*'`.
  CARGO0 `git diff --quiet "$BA" -- Cargo.lock '*Cargo.toml'`. SPEC0 `git diff --quiet "$BA" -- docs/superpowers` (until
  T32). OPT0 = SNAP0 && GOLD && PARITY && CARGO0. Gates run after `git add -N crates docs`.
- One commit per task, `git -c commit.gpgsign=false commit`, message `V1e1d.Tn: <summary>`; body: `red seen: <test>:
  <failure>`, one `planted: <what> -> <test> red seen` per plant, the `check:` and `verify:` commands. `cargo fmt` before
  every commit. `check:` is grep-only.
- RED first against a typed wrong stub (no `todo!`); never more than one failing check at a time. Existing tests are
  preserved; the only permitted changes are named in the task that makes them. Guards are named `guard_*`.
- Splices byte-exact. Loops over uses, tokens or alias-shared trees have a step-bound test (`steps::tick`); bounds are
  release `if`s. Text written into a comment is made of tag tokens (D78) or bytes already in that comment.
- **In doubt, a comment is a hand-written note and stays byte for byte** (`# approved`, `# latest`, `# reviewed, ok`): only a
  tag this run verified for that image is ever replaced.
- pin-core stays generic: which token holds a record is the plugin's answer. Tests write under
  `$CARGO_MANIFEST_DIR/.tmp/`, wiremock only, ≤ 40 stub runs per test binary (it hangs at about the 43rd).
- ≤ 50 production lines per task (else a letter suffix). Build-up allowance D337 with `// build-up: V1e1d.Tn`; none left
  at T30. Review fixes get a spot check by a fresh read-only subagent. A lane leg is ≤ 6 tasks.

## V1e-1d (≈ 430 production lines, ≈ 100 removed, ≈ 1 500 test lines; 34 tasks, 20 with production code) (branch: v1e1d; depends: V1e-1c merged)

Acceptance:
- S71–S75 (§E) pass by the named checks; S55 and S62 hold with their amended variants; every §E and §G plant seen red.
- D439's refusal text is gone from the code: a line whose images have different tags is pinned and maintained.
- Memory: `pass_peak_memory_follow_heavy` (realistic) ≤ 14 × the followed bytes **after T21** (23.6 × in `rss-after.md`);
  the tree drop alone (T18) reaches ≤ 15.5 × (arithmetic: §B.2). The bound in the test = final measurement + 15 %; no other
  `budget_memory` row more than 2 % above T0's; `refalias` (T1) within 55 B/unit and the 500 MB target.
- A hand-written note survives every kind of run (§G.2 R8).
- The model is unchanged: PARITY at every commit of lane M.
- GATE, NIX, DRIFT, LEGS, BUILDS green at T30.

### Lane 0 — base (serial; worktree `v1e1d`; target `.target-v1e1d`)

- [x] V1e1d.T0: Base and inventory (repeat after every rebase). Name BA; GATE and NIX at BA into `$RD/base.md`. Run §A.3
  and correct §A.2 in place, ending with a line that starts `A.2 verified at BA (`. Record: every test that asserts
  `one comment on this line`, `no safe place for comment` or a kept version comment that is not the composed tag (must equal the permitted changes of T2,
  T10, T12, T31; a new hit joins its task); every golden row with a `# <tag>` that differs from its composed tag (expected
  none; the shared registry stub serves every tag, so in those tests any version word counts as a tag); `git diff --stat` of any merged V1e-2a commit against
  §B.3's files. MEM at BA: `pass_peak_memory_follow_heavy`, `pass_peak_memory_hostile_at_cap`, `measure_bytes_per_unit`,
  `timing_at_cap`. Probes (worktree `.tmp/`, output `$RD/probes.md`): P1 `image: $REG/app:$TAG@<d(1.1)>  # 1.0`, `TAG` = 1.1:
  row and `--check` code; P2 S55's two-tag line; P3 T45a's shape. No production code.
  files: docs/plans/v1e1d-plan.md · verify: GATE · check: `grep -q '^A.2 verified at BA (' docs/plans/v1e1d-plan.md` · depends: —
- [x] V1e1d.T1: Model parity capture (the before-evidence of lane M). New `tests/model_parity.rs` `model_parity`: ∀ fixture
  of `common::fixtures()` and ∀ inline shape of §G.1: one line `name uses defs occurrences claimed declared exceeded
  <FNV-1a of format!("{:?}", project)>`, one insta snapshot. In-crate test `spend_table` (`pipeline/mod.rs`): `budget::spent()`
  per §G.1 shape as literals. A capture on BA's code: no red; its plant runs at T14. Also a `budget_memory` shape
  `refalias` (anchored nodes dense in `!reference` tags, each aliased at every kind of position of `occur::at_use`): the GATE
  test `hostile_shapes_cost_at_most_55_bytes_per_unit` covers it from here on; its MEM rows go to `$RD/base.md`. If it breaks
  a bound on BA's code: record and report. The commit is `$T1` (`$RD/base.md`).
  files: crates/pin-gitlab-ci/tests/model_parity.rs, crates/pin-gitlab-ci/tests/common/shapes.rs (§G.1, since T1b), crates/pin-gitlab-ci/tests/snapshots/model_parity__*, crates/pin-gitlab-ci/src/pipeline/mod.rs (tests), crates/pin-gitlab-ci/tests/budget_memory.rs · verify: TG model_parity && TG spend_table && TG hostile_shapes && OPT0 · check: `grep -q 'fn model_parity' crates/pin-gitlab-ci/tests/model_parity.rs` · depends: T0

**Fork A** (orchestrator, from T1): lanes R and M; the file sets are disjoint (§B.3).

### Lane R — the tag comment (`.worktrees/v1e1d-r`; ∥ M; T2–T13; legs R1 T2–T7, R2 T8–T13)

- [x] V1e1d.T2: A stale version comment is corrected (D620, D622; §F.1; S71). `oci/decide.rs` `plan_image_recorded`. Let
  *wrong(w)* = the record `w ≠ tag`, both are tag tokens, `w` is a version word (starts with a digit, or `v` and a digit) and
  `repo:w` exists today. Arm `Current`: *wrong* → `Pinned`: the held digest again and the comment `tag`, with D622's reason.
  Arm `Repin`: *wrong* → the comment `tag` too (else the next run's `Current` arm would fail `--check` again). RED
  (`decide.rs` tests, one at a time): `current_pin_with_other_version_comment_is_relabelled` (record `2.4.2` → `D2`, composed
  `2.4.1` → `D1` held: `Pinned`, comment `2.4.1`, one edit `D1 → D1`, `Notice::Plain`; warn and block),
  `current_pin_with_retag_comment_is_relabelled` (record `2.4` serves the digest too),
  `current_pin_with_word_comment_is_ok` (`latest` and `stable` served, `approved` 404: `ok`, no request for the word),
  `current_pin_with_unknown_version_is_ok` (`2.4.9`, 404), `moved_repin_corrects_the_comment` (record `2.4.2`, composed
  `2.5.0`, neither serves the held digest: under `warn`, `quiet` and `--accept-moved` comment `2.5.0`, reason and notice as
  today; planning again on the result: `ok`), `off_decision_never_relabels` (no request). Stub: both arms unchanged. Planted:
  drop the version-word test → `current_pin_with_word_comment_is_ok` red; drop the existence test →
  `current_pin_with_unknown_version_is_ok` red. **Permitted changes:** `recorded_tag_unverified_keeps_moved_verdict`: for
  `2.4.2` the comment is `2.5.0` under `warn` and accept (status, digest, reason, notice as before; `approved` and `block`
  unchanged); toolkit `t26a_foreign_word_keeps_moved_verdict`: with `--accept-moved`, `# 2.4.1.3` becomes `# 2.4.1` (its stub
  serves every tag; `# approved`, `# TODO` stay). `composed_tag_serving_the_held_digest_is_ok` and
  `t26h_alias_comment_on_a_current_pin_is_ok` (both `# latest`) stay **unchanged**. Size ≈ 35.
  files: crates/pin-core/src/oci/decide.rs, crates/pin-toolkit/tests/variables_anyway.rs · verify: TC decide && TA && OPT0 · check: `grep -q 'fn current_pin_with_word_comment_is_ok' crates/pin-core/src/oci/decide.rs` · depends: Fork A
- [x] V1e1d.T3: A comment-only plan replaces no digest (D621). `run/pass/stale.rs` `replaced_pin`: skip an edit whose text
  equals what it replaces. So `held` is `None`: a refused comment-only plan is `skipped (<reason>)`, never `stale pin … kept`;
  a context file's correct pin with a stale label gets no row (`kept` → `None`). RED (`stale.rs` tests):
  `relabel_is_no_stale_pin`, `context_relabel_has_no_row`. Planted: revert → both red. Size ≈ 6.
  files: crates/pin-core/src/run/pass/stale.rs · verify: TC stale && OPT0 · check: `grep -q 'fn relabel_is_no_stale_pin' crates/pin-core/src/run/pass/stale.rs` · depends: T2
- [x] V1e1d.T4: The record grammar (D624; §F.2). `edit.rs`: `Record { body, items }`, `record_in(seg)`: one version item
  (exactly `version_in`) or ≥ 2 tag tokens separated by `,` and blanks; `tag_token` moves here from `site_edit.rs` (re-used
  there). `version_in` is untouched, so the per-file rule (M4b-2) still takes no list. RED (`edit.rs` tests):
  `record_in_forms` (table: `3.12`; `3.12, 3.13`; `3.12,3.13`; `a, b, c`; none for `a,`, `, a`, `a b`, `a, b c`, `a, "b"`,
  `a, b # c` → the last comment's `c`), property `record_in_single_is_version_in` (∀ `seg` of `version_in`'s test table:
  `version_in(seg) = Some(r) ⇔ record_in(seg).items = [r]`), `record_in_linear`. Stub: `version_in` only. Planted: accept an
  empty item → `record_in_forms` red. Size ≈ 30.
  files: crates/pin-core/src/edit.rs, crates/pin-core/src/run/pass/site_edit.rs · verify: TC record_in && TC tag_token && OPT0 · check: `grep -q 'pub fn record_in' crates/pin-core/src/edit.rs` · depends: T3
- [x] V1e1d.T5: Which tokens hold a record (D623; §F.3). `Plugin::record_slot(&self, token: &str) -> bool` (default `false`),
  told from the token's text alone. GitLab: unquoted, it ends in `@sha256:<64 hex>` and its own text names no literal tag (no
  tag, or a tag with a `$`). `fake.rs` gets the same rule. RED (`lib.rs` tests): `record_slot_forms` (yes: `$R/a:$T@d`,
  `"$IMG@d"`, `$R/a:${T}-slim@d`, `$R/app@d`; no: `$R/a:1.2@d`, `$R/a:$T`, `h/g/p/c@<sha>`, `$REG:5000/a:1@d`, a short
  digest), `every_reader_with_a_digest_is_a_slot` (∀ use of the crate's fixtures with a digest: `reads_record` ⇒
  `record_slot(token)`). Stub: `false`. Planted: drop the `$` test → `record_slot_forms` red. Size ≈ 25.
  files: crates/pin-core/src/plugin.rs, crates/pin-core/src/run/pass/fake.rs, crates/pin-gitlab-ci/src/lib.rs · verify: TC plugin && TG record_slot && TG every_reader && OPT0 · check: `grep -q 'fn record_slot' crates/pin-core/src/plugin.rs` · depends: T4
- [x] V1e1d.T6: The line index (D623, D624; §F.4). New `run/pass/line_record.rs`: `Lines::new(p, project, files)`: per
  (file, line of the token's end) the sorted, distinct starts of the slots and the record after the last slot;
  `recorded(site)`: one item → that item; `n ≥ 2` items → the item at the slot's rank iff `n` = the number of slots; else
  `None`. A list whose length does not match, or on a line without slots, is a **note**, no record (D624). Failed uses count too
  (the rule is textual). RED: `recorded_by_position`, `recorded_single_for_every_slot`,
  `recorded_none_on_count_mismatch` (2 items over 1 and 3 slots: `Note`), `list_without_slots_is_a_note`, `slot_of_a_failed_use_counts`,
  `slot_shared_by_two_jobs_counts_once`, `lines_index_linear` (2 000 services on one line: `steps::tick` ≤ 4 · 2 000).
  Stub: `recorded` = `None`. Planted: rank among readers instead of slots → `slot_of_a_failed_use_counts` red. Size ≈ 48.
  files: crates/pin-core/src/run/pass/line_record.rs, crates/pin-core/src/run/pass.rs (`mod`) · verify: TC line_record && OPT0 · check: `grep -q 'fn recorded_none_on_count_mismatch' crates/pin-core/src/run/pass/line_record.rs` · depends: T5
- [x] V1e1d.T7: Every reader reads by position (D624). `pass.rs` `over` builds `Lines` once, before `resolve`;
  `recorded_tag(u, files, on_line)` takes the on-line record from it, so `resolve`, `stale::context_rows` and `stale::failed`
  share one rule. Lines with one tag read as before; a list was no record. Writing is unchanged (D439 still refuses), so no
  wrong byte is possible between T7 and T10. RED (`pass.rs`, `stale.rs` tests): `resolve_asks_with_the_slot_tag` (the fake's
  `asked`: `[a:$A@d, b:$B@d]  # 1, 2` → `Some("1")`, `Some("2")`), `context_row_reads_its_slot`, `failed_use_reads_its_slot`.
  Planted: the first item for every slot → the first red. Size ≈ 30.
  files: crates/pin-core/src/run/pass.rs, crates/pin-core/src/run/pass/stale.rs · verify: TC pass && TA && OPT0 · check: `grep -q 'fn resolve_asks_with_the_slot_tag' crates/pin-core/src/run/pass.rs` · depends: T6
- [x] V1e1d.T8: The line's tags after the run (D625, D626; pure; §F.5). `line_record.rs` `after(&[Slot], single) ->
  Option<String>` and `body(&[&str]) -> String` (all equal → one tag, else joined with `, `). Per slot: the tag a plan writes;
  else its item in the record; else the composed tag of a pin that is current. **An item that is not surely the slot's record
  counts as a note:** when one item stands for all slots (`single`), or a first pin joins the line, a slot that writes nothing
  keeps its item only if the item equals its composed tag; else the result is `None`. RED: `body_forms`, `after_table` (§F.5),
  property `after_changes_only_written_slots` (∀ records and writers: `None`, or item k of the result = item k before, k not a
  writer), property `after_round_trips` (∀ tag lists: `record_in("  # " + body(tags))` gives, per rank, `tags`; one item when
  all are equal). Stub: `None`. Planted: drop the `single` test → the `# latest` row of `after_table` red; test `composed` only
  when it is known → the `cache / none` row red. Size ≈ 35.
  files: crates/pin-core/src/run/pass/line_record.rs · verify: TC line_record && OPT0 · check: `grep -q 'fn after_changes_only_written_slots' crates/pin-core/src/run/pass/line_record.rs` · depends: T7
- [x] V1e1d.T9: Refactor: a group's comment is `Own(Splice)` or `Tag(String)` (§F.6). `route.rs` `Written`/`Commented` carry
  `Comment`; components and includes give `Own`; site groups and digest re-pins on a readable record give `Tag`, turned into
  today's splice in `per_line`. No behaviour change: no test changes; evidence: TC route, TC site_edit, TA
  before and after in the commit body. Size ≈ 45.
  files: crates/pin-core/src/run/pass/route.rs, crates/pin-core/src/run/pass/site_edit.rs · verify: TC route && TC site_edit && TA && OPT0 · check: `grep -q 'Tag(String)' crates/pin-core/src/run/pass/route.rs` · depends: T8
- [x] V1e1d.T10: Re-pins write by position (D625; S73; replaces D439). `per_line`: per line with a `Tag` writer, build the
  slots (each with the composed tag of its parsed use, `None` when it failed), take `after`, replace the record's body once
  (the first writer holds the splice; an equal body → none; §F.6 rules 3–5). `one_line_tag`, `shared_comment` and `LineRead`
  are deleted: a blocked, off or ignored slot keeps its item and stops no other (but T8's rule for one item over several
  slots). A note is never replaced: without a readable record a re-pin does what it does today (alone on its line it appends
  its tag; beside other slots it writes none, T26c). **Site groups keep today's rule until T12** (equal tags → one comment,
  different → refused). RED (`route.rs`): `repin_comments_different_make_a_list` (was
  `repin_comments_different_refused`), `repin_keeps_the_blocked_slots_tag`, `repin_list_back_to_one_tag`, `repin_never_replaces_a_note` (`# reviewed, ok` on a
  line with one and with three slots), `repin_beside_a_word_is_refused` (`# latest` over two slots, one bumped: nothing
  written, `stale pin … kept`, as today). **Permitted
  changes:** that rename; `pass.rs` `shared_comment_names_composed_tags` deleted with its function; toolkit
  `s62_flow_line_bump_repins` (second half: `api` pinned, `worker` `ok`, `# 1.1, 1.0`, exit 0);
  `t41a_partial_bump_names_the_stale_pin` → `t41a_partial_bump_names_both_tags` and
  `t45a_shared_comment_row_names_tags_and_remedy` → `t45a_shared_comment_lists_both_tags` (`# 3.12, 3.13`, exit 0, `--check`
  exit 1 before and 0 after). Planted: write the bumped tag alone → the first red; take a mismatched list as a record →
  `repin_never_replaces_a_note` red. Size ≈ 50 (−75).
  files: crates/pin-core/src/run/pass.rs, crates/pin-core/src/run/pass/route.rs, crates/pin-toolkit/tests/{variables_anyway.rs,variables_anyway_families_scope.rs} · verify: TC pass && TA && OPT0 · check: `! grep -q 'fn one_line_tag' crates/pin-core/src/run/pass.rs` · depends: T9
- [x] V1e1d.T11: The site guard knows lists (D628; before T12 writes them). `site_edit.rs` `own_splice`: a comment splice of a
  site group is its own iff it is an insertion of `  # <record>` or replaces exactly the line's record body, every item is a
  tag token, the group's tag is among them, and today's line tests hold. RED (`site_edit.rs`): `anyway_guard_accepts_own_list`,
  `anyway_guard_refuses_list_without_own_tag`, `anyway_guard_refuses_replacing_other_bytes`. Planted: drop the range test →
  the last red. Size ≈ 20.
  files: crates/pin-core/src/run/pass/site_edit.rs · verify: TC anyway_guard && OPT0 · check: `grep -q 'fn anyway_guard_refuses_replacing_other_bytes' crates/pin-core/src/run/pass/site_edit.rs` · depends: T10
- [x] V1e1d.T12: First pins write and join lists (D626; S72, S75). `per_line`: site groups with different tags on one line
  write one list; on a line that already holds slots and a readable record they join it; `after` = `None`, an `Own` comment on
  the line, or user text → `skipped (no safe place for comment)` as today. Without slots before the run, `site_edit::comment`'s
  rules stay (its tests unchanged; it now takes a record of one or more tags), so `# do, not` is never replaced. RED (`route.rs`): `site_comments_different_tags_make_a_list` (was
  `site_comments_different_tags_refused`), `site_pin_joins_a_record`, `site_pin_beside_unknown_slot_refused`,
  `site_pin_beside_a_note_refused` (`# cache`, also beside a blocked slot; `# reviewed, ok`; `# do, not` without slots: the
  line byte-identical). **Permitted changes:** that rename; toolkit `s55_variants`, the two-tag
  part (both `pinned`, `# 2.4.1, 2.5.0`). Planted: `after` without the unknown rule → the third red. Size ≈ 35.
  files: crates/pin-core/src/run/pass/route.rs, crates/pin-core/src/run/pass/site_edit.rs, crates/pin-toolkit/tests/variables_anyway.rs · verify: TC route && TC site_edit && TA && OPT0 · check: `grep -q 'fn site_pin_joins_a_record' crates/pin-core/src/run/pass/route.rs` · depends: T11
- [x] V1e1d.T13: One comment is written whole or not (D627). A *unit* = the groups of a line whose tags go into its planned
  comment splice, when there are ≥ 2; `line_record::units(&routed, groups)` takes the units right after `route::edits`, so an
  image refused in routing (escapes, D433) is in none and stops nobody. `site_edit::whole(m, &units)`: a member that lost its
  splices since then drops the others with N2's text, as `stale pin … kept: not written: …` when it replaces a held digest
  (D438's rule). It runs after `site_edit::guard` and in `over`'s `drop_pins` closure, since `post::updated` drops single
  groups after the guard. `line_units` (first pins, N2) is untouched. RED (`site_edit.rs`, `post.rs`): `unit_covers_repins`,
  `unit_repin_names_the_stale_pin`, `routing_refusal_stops_no_repin`, `digest_only_repin_is_in_no_unit`,
  `updated_drop_takes_the_line`. Planted: no call in `drop_pins` → the last red; units from every group of the line →
  `routing_refusal_stops_no_repin` red. Existing `line_unit_*` and `n2_*` tests unchanged. Size ≈ 40.
  files: crates/pin-core/src/run/pass/{line_record.rs,site_edit.rs,post.rs (tests)}, crates/pin-core/src/run/pass.rs · verify: TC unit && TC n2_ && TC post && TC routing_refusal && OPT0 · check: `grep -q 'fn updated_drop_takes_the_line' crates/pin-core/src/run/pass/post.rs` · depends: T12

Lane R ends with TC '', TG '' and TT ''.

### Lane M — a lighter model (`.worktrees/v1e1d-m`; ∥ R; T14–T21; legs M1 T14–T18, M2 T19–T21)

Every task is a refactor: the before/after evidence is PARITY and `spend_table`, quoted in the commit body.

- [x] V1e1d.T14: Facts of a file, part 1 (D629; §F.7). `load.rs`: `FileModel.facts: Facts`, built in `Loader::read` while the
  tree is alive; `Loader::with_image_paths(&ImagePaths)`; `evaluate_within` passes `inputs.image_paths`. `Facts.targets` and
  `Facts.declared` = what `uses.rs` `file_targets` and `declared_images` return; `mod.rs` l.719–720 read them. RED:
  `facts_targets_equal_the_walk` (∀ §G.1 shape). The walk functions take the documents, no longer the `FileModel`; the three
  `*_equal_the_walk` tests (here, T16, T17) walk a tree parsed again from `m.text` (`yaml::tree_within`), so they outlive
  `docs`. Permitted change: `occur.rs` `setup_with` calls `with_image_paths`. Planted
  (also T1's plant): a loader without `image_paths` → `model_parity` red on the `image-paths` shape. Size ≈ 45.
  files: crates/pin-gitlab-ci/src/pipeline/{load.rs,uses.rs,mod.rs,occur.rs (tests)} · verify: TG '' && OPT0 · check: `grep -q 'fn with_image_paths' crates/pin-gitlab-ci/src/pipeline/load.rs` · depends: Fork A
- [x] V1e1d.T15: Facts, part 2: documents GitLab does not read (D630). `Facts.others: Vec<(usize, Vec<EntryUse>)>`; `entry_docs`
  goes; `entry_uses_of` reads the config's entries, then `others` with `unread(m, i)`. These documents are charged once, when
  read, not once per pipeline. RED: `other_documents_charged_once` (two pipelines including one two-document file).
  Permitted change: the multi-document rows of `spend_table` (new literals in this commit). Size ≈ 30.
  files: crates/pin-gitlab-ci/src/pipeline/{load.rs,mod.rs} · verify: TG '' && OPT0 · check: `grep -q 'fn other_documents_charged_once' crates/pin-gitlab-ci/src/pipeline/mod.rs` · depends: T14
- [x] V1e1d.T16: Facts, part 3: alias reads. `occur::alias_reads` splits: the walk gives `Facts.alias_reads: Vec<(usize, usize)>`
  (scalar start, line of its first alias), the reason text is rendered where `also` is filled. RED:
  `alias_facts_equal_the_walk`. Permitted changes: `use_alias_scan_budget`, `nested_alias_scan_budget` set their step budget
  before `load`, since the walk runs there. Planted: drop the `direct` clause → `include_entry_alias_reads_its_anchor` red.
  Size ≈ 25.
  files: crates/pin-gitlab-ci/src/pipeline/{load.rs,occur.rs,mod.rs} · verify: TG alias && TG scan_budget && OPT0 · check: `grep -q 'alias_reads: Vec<(usize, usize)>' crates/pin-gitlab-ci/src/pipeline/load.rs` · depends: T15
- [x] V1e1d.T17: Facts, part 4: `!reference` tags. `Facts.tags: Vec<RefTag>` (offset, canonical open path of `Seg<'static>`,
  arguments), from `Deep::visit`, and `Facts.own_tags` (arguments only), from `visit`; `reference_reads` and
  `reference_bindings` read them. The open path has 15 forms (`at_use`), so it borrows nothing from the tree. RED:
  `reference_facts_equal_the_walk`. Permitted change: `reference_read_scan_budget` as in T16. Planted: `own_tags` from
  `Deep::visit` → `spend_table` or PARITY red (name which). The tags of every file now live for the whole pass: MEM and
  `hostile_shapes_…` on `refalias`; above 55 B/unit or 500 MB → charge one unit per `RefTag` (D634; new `spend_table`
  literals) and report. Size ≈ 45.
  files: crates/pin-gitlab-ci/src/pipeline/{load.rs,occur.rs,mod.rs} · verify: TG reference && TG scan_budget && TG hostile_shapes && OPT0 · check: `grep -q 'own_tags' crates/pin-gitlab-ci/src/pipeline/load.rs` · depends: T16
- [x] V1e1d.T18: Drop the tree (D629). `FileModel.docs` goes; the tree dies at the end of `Loader::read`. The type checker is
  the red: any reader left does not compile. The rustdoc of `Loader.paths` and D567's comments now say what the budget bounds
  (the walk). MEM `pass_peak_memory_follow_heavy`: realistic ≤ **15.5 ×** or stop and report (§B.2; with another BA value `b` at
  T0: ≤ `b` − 8.1 ×); lower `FOLLOW_HEAP`/`FOLLOW_RSS` to measurement + 15 %. Planted: keep `docs` → the new bound red. Size ≈ 10.
  files: crates/pin-gitlab-ci/src/pipeline/{load.rs,mod.rs,occur.rs,uses.rs}, crates/pin-gitlab-ci/tests/budget_memory.rs · verify: TG '' && MEM && OPT0 · check: `! grep -q 'pub docs' crates/pin-gitlab-ci/src/pipeline/load.rs` · depends: T17
- [x] V1e1d.T19: `Map` holds each key once (D631; §F.8). Keys are `Rc<str>`, shared by the entries, the index and every copy
  (merge, extends, default); `insert(impl Into<Rc<str>>, …)`; `entries()` gives `(&Rc<str>, &Value)` for the merges. Charges
  unchanged. RED: `map_copy_shares_keys` (`Rc::ptr_eq` after `clone` and `deep_merge`). Size ≈ 40.
  files: crates/pin-gitlab-ci/src/pipeline/{value.rs,structure.rs,merge.rs} · verify: TG '' && OPT0 · check: `grep -q 'fn map_copy_shares_keys' crates/pin-gitlab-ci/src/pipeline/value.rs` · depends: T18
- [x] V1e1d.T20: Small maps have no index (D631). `index: Option<HashMap<Rc<str>, u32>>`, built when a map passes 8 entries;
  below, a lookup compares ≤ 8 keys (one `steps::probe` per lookup, as today); `Ctx::value` shrinks a finished entry list.
  RED: `small_map_has_no_index`, property `map_equals_model` (∀ random insert/remove/get sequences up to 20 keys: equal to an
  ordered model, crossing the threshold both ways). Planted: do not shift positions on `remove` → the property red. Size ≈ 40.
  files: crates/pin-gitlab-ci/src/pipeline/value.rs · verify: TG value && TG '' && OPT0 · check: `grep -q 'fn map_equals_model' crates/pin-gitlab-ci/src/pipeline/value.rs` · depends: T19
- [x] V1e1d.T21: `Scalar.top` is shared (D632) and the final numbers. `top: Option<Rc<str>>`, one `Rc` per top-level key of a file
  (`Ctx` and `file_scalars` keep the last one). RED: `scalars_of_one_job_share_top`. Then every MEM row of T0 again into
  `$RD/memory.md` (before/after); follow-heavy realistic ≤ **14 ×** or **stop and report** with the massif split; only
  `FOLLOW_HEAP`/`FOLLOW_RSS` follow the measurement (+ 15 %), `TARGET_BYTES`/`TARGET_RSS` stay; the comments with byte figures in `budget.rs` and
  `budget_memory.rs` get the new numbers; weights and the default of `limits.project-units` unchanged (D633). Size ≈ 20.
  files: crates/pin-gitlab-ci/src/pipeline/{value.rs,budget.rs (comments)}, crates/pin-gitlab-ci/tests/budget_memory.rs · verify: TG '' && MEM && OPT0 · check: `grep -q 'fn scalars_of_one_job_share_top' crates/pin-gitlab-ci/src/pipeline/value.rs` · depends: T20
- [x] V1e1d.T21b: Facts cost nothing where there is nothing to find (found by T21's numbers: the 2 MiB flow-file rows were
  7.9 % above BA, from the facts of T14 and T17). `reference_facts` follows aliases only in a document that writes a
  `!reference`; `file_scalars` scans the token line ends only when a scalar is selected. Same facts, same charges. RED:
  `reference_facts_skip_edges` (a tag reached only through an alias, and another tag), `unselected_scalars_cost_no_token_scan`.
  MEM: both 2 MiB flow-file rows within 2 % of BA, into `$RD/memory.md`. Size ≈ 10.
  files: crates/pin-gitlab-ci/src/pipeline/{occur.rs,value.rs,load.rs (tests),budget.rs (comments)}, crates/pin-gitlab-ci/tests/budget_memory.rs (comments) · verify: TG '' && MEM && OPT0 · check: `grep -q 'fn reference_facts_skip_edges' crates/pin-gitlab-ci/src/pipeline/load.rs` · depends: T21

Lane M ends with TG ''.

**Join A** (orchestrator): merge M, then R; GATE, DRIFT, NIX; remove the lane worktrees, branches and targets. If V1e-2a
merged meanwhile: rebase, repeat T0, GATE again.

### Reviews (after Join A)

- [x] V1e1d.T22: CHECKPOINT REVIEW (fresh read-only subagent, `review` card): BA..HEAD against §C–§F. Output
  `$RD/checkpoint-1.md`; fixes `T22a…` (RED first, spot check each), decisions from D635.
  files: — · verify: a verdict line · check: — · depends: Join A
- [x] V1e1d.T22a: Fixes of checkpoint-1 (`$RD/fix1-report.md`). H1 D635; H2 D636; M1 D636 (main: D625's refusal stays, its row names the
  remedy; README is T31's). RED: `issue_reference_is_a_note`, `accept_beside_a_failed_slot_keeps_the_comment`,
  `repin_beside_an_unknown_tag_names_the_remedy`. Permitted change (main): `repin_beside_a_word_is_refused`, the row's text.
- [x] V1e1d.T23: SECURITY REVIEW (∥ T22; Opus, `model: "anthropic/claude-opus-5-5"`, read-only, scratch in `.tmp/`): §G.2; can a
  comment (from a merge request, or written beside a followed value) turn a moved tag into a quiet re-pin; can a wrong
  position do so; what is written into the comment; requests per line; quadratic lines. Output `$RD/security-review-1.md`.
  files: — · verify: a verdict line · check: — · depends: Join A

- [x] V1e1d.T23a: Fixes of security-review-1 (`$RD/fix1-report.md`). H1 D638; H2 `value::LineEnds`, once per file; M1, L2 D637; M2 D639;
  L1 D635. RED: `uses_of_an_unread_document_are_charged_per_pipeline` and the `budget_memory` shape `unreaddoc`,
  `many_documents_cost_linear_probes`, `guarded_neighbour_is_no_oracle`, `first_pin_writes_no_followed_neighbour_tag`,
  `comment_ok_false_inside_multiline_key_and_tag`, `relabel_never_writes_into_a_key`, `string_at_the_line_end_is_no_record`. Permitted change:
  `spend_table`, + 80 units per use.
- [x] V1e1d.T23b: Fixes of security-review-2 (`$RD/fix2-report.md`); no new decision, the rows named here are amended. N1 D638; N2, N3
  D635; N4, N5 D637; N6 D620, D637. RED: `parts_past_the_eighth_are_charged`, `variable_names_cost_at_most_55_bytes_per_unit`,
  `two_models_of_variable_names_stay_bounded` (release), `hash_in_a_string_starts_no_comment`,
  `anyway_guard_finds_the_record_past_a_string`, `stale_pin_of_followed_text_is_no_oracle`, `first_pin_beside_a_followed_registry`,
  `comment_not_corrected_to_a_followed_tag`. No existing assertion changed; one added to the test of a use's charge.

**Fork B** (after every T22x/T23x fix): test-only lanes A1 ∥ A2, each with its own new test files; helpers live there.
Lane control: `git diff --quiet <fork> -- 'crates/*/src'`.

### Lane A1 — several tags on one line (`.worktrees/v1e1d-a1`; `tests/line_tags.rs`, `tests/line_tags_settle.rs`)

- [x] V1e1d.T24: S72, S73 end to end. `s72_two_tags_first_pin` (S55 with `$A`, `$B`: two `pinned` rows, `]  # 2.4.1, 2.5.0`;
  second run 0 edits; `--check` 0), `s73_one_tag_bumped` (only its digest and item change), `s73_from_one_tag_to_two_and_back`,
  `s73_blocked_neighbour` (`image-exact = "block"`, `api`'s tag moved, `worker` bumped: `worker` re-pinned, `api`
  `unresolved (tag moved …)` with its item kept, exit 1); both modes (`MODES`), table on and off where it applies. Planted:
  swap two items on write → `s73_one_tag_bumped` red.
  files: crates/pin-toolkit/tests/line_tags.rs · verify: `cargo test -p pin-toolkit --test line_tags` && OPT0 · check: `grep -q 'fn s72_two_tags_first_pin' crates/pin-toolkit/tests/line_tags.rs` · depends: Fork B
- [x] V1e1d.T25: S74, S75. `s74_removed_image_never_misreads` (`# 3.12, 3.13` over one image: `ok` while current; after a bump
  the moved verdict, never a quiet re-pin; `--accept-moved` appends its tag after the list, and the next run reads that), `s74_swapped_images_are_relabelled`
  (D620 per slot), `s75_third_service_joins`, `s75_own_tag_image_not_listed` (`$REG/busybox:1.36` beside two variable tags),
  `s74_notes_survive` (`# reviewed, ok`, `# approved` and `# latest` over one and two images: byte-identical after a plain run,
  after a third image is added, and with `--accept-moved`, which at most appends a tag), `list_in_context_file` (D437 by position), `list_with_escaped_neighbour` (D438 by position). Planted: read the first item
  on a count mismatch → the first red; replace a mismatched list → `s74_notes_survive` red.
  files: crates/pin-toolkit/tests/line_tags.rs · verify: `cargo test -p pin-toolkit --test line_tags` && OPT0 · check: `grep -q 'fn s74_removed_image_never_misreads' crates/pin-toolkit/tests/line_tags.rs` · depends: T24
- [x] V1e1d.T26: Property `runs_settle` (V §10 style), in its own binary (stub runs): ∀ line of 1–4 services over tags {1.0, 1.1,
  2.0}, ∀ one-variable bump, ∀ {the old tag unchanged, rebuilt between the runs}, under `warn` and `quiet`: run, bump, run,
  then `--check` exits 0 and a third run writes nothing; the files differ only in digests and the comment. All lines of a
  round sit in one repository (≤ 40 stub runs). Planted: `after` keeps the old item of a writer → red; T2's `Repin` arm
  without the comment → red on the rebuilt tag.
  files: crates/pin-toolkit/tests/line_tags_settle.rs · verify: `cargo test -p pin-toolkit --test line_tags_settle` && OPT0 · check: `grep -q 'fn runs_settle' crates/pin-toolkit/tests/line_tags_settle.rs` · depends: T25

### Lane A2 — comment-only correction (`.worktrees/v1e1d-a2`; `tests/comment_only.rs`)

- [x] V1e1d.T27: S71 end to end. `s71_stale_label_corrected` (P1: `--check` exit 1, file unchanged; run: exit 0, only the
  comment's bytes change; second run 0 edits; human row, JSON), `s71_retag_then_bump_is_no_moved_tag` (`3` → `3.19` same
  digest, run, then `3.20` with `3` moved on, `image-exact = "block"`: `pinned`, no `tag moved`), `s71_words_kept`
  (`# approved`, `# latest`, `# stable`: `ok`, `--check` 0, file unchanged, although the stub serves them as tags),
  `s71_unknown_version_kept` (`# 9.9`, 404 in this file's own stub). Planted: T2's arm removed → the first two red.
  files: crates/pin-toolkit/tests/comment_only.rs · verify: `cargo test -p pin-toolkit --test comment_only` && OPT0 · check: `grep -q 'fn s71_retag_then_bump_is_no_moved_tag' crates/pin-toolkit/tests/comment_only.rs` · depends: Fork B
- [x] V1e1d.T28: Its limits. `s71_context_file_silent`, `s71_escaped_token_skipped` (`skipped (edit site has escapes)`, exit 0),
  `s71_case_d_and_e_pins` (a held case D and a held case E pin), `s71_requests` (record = tag: one manifest request; differing:
  one more, none repeated), `s71_registry_error_is_no_row` (the lookup of the recorded tag fails: `ok`). Planted: revert T3 →
  the first red.
  files: crates/pin-toolkit/tests/comment_only.rs · verify: `cargo test -p pin-toolkit --test comment_only` && OPT0 · check: `grep -q 'fn s71_requests' crates/pin-toolkit/tests/comment_only.rs` · depends: T27

**Join B** (orchestrator): merge A1, A2; GATE; remove lane worktrees, branches, targets.

### Close (serial)

- [x] V1e1d.T29: Coverage-gap runs (§J) by the orchestrator, into `$RD/acceptance-1.md`.
  files: — · verify: the file names every §J item · check: — · depends: Join B
- [x] V1e1d.T30: ACCEPTANCE SWEEP (scratch worktree): re-plant every §E and §G.2 row, tick what was red; GATE, NIX, DRIFT, LEGS,
  BUILDS; no `build-up: V1e1d` marker; MEM bounds once more. Into `$RD/acceptance-1.md`.
  files: docs/plans/v1e1d-plan.md (boxes) · verify: GATE && NIX && LEGS && BUILDS · check: `! grep -rq 'build-up: V1e1d' crates` · depends: T29
- [x] V1e1d.T31: README "Behaviour changes (V1e-1d)" (§D); amend the V1d entry (Recorded tag, Stale pins), "What gets skipped",
  "Why a reference is skipped"; the memory figures at `limits.project-units` if T21 moved them by more than 10 %. RED:
  `readme_keys.rs` `readme_behaviour_changes_v1e1d`. Permitted change: `readme_documents_stale_pin_row` loses the two D439
  strings.
  files: README.md, crates/pin-toolkit/tests/readme_keys.rs · verify: TT readme_ && bash scripts/check-readme-anchors.sh · check: `grep -q 'Behaviour changes (V1e-1d)' README.md` · depends: T30
- [x] V1e1d.T32: CLOSE-OUT. Main spec §12 rows D620–D633, D635–D639, §6.2 "Not covered" (D639); D418, D419, D420, D427, D429, D431, D439, D496, D499, D565 annotated;
  §14.1 "V1e-1d close-out" (residuals of §K). V: S55 and S62 variants amended, S71–S75, rows 93–95 (§E), §5.4 step 6, §5.7,
  §5.9. `docs/plans/v1e1-outline.md` row ticked; `v1e2-outline.md`'s remark on 1d corrected if that file is on `main`.
  files: docs/superpowers/specs/{2026-11-09-pin-toolkit-design.md,2026-11-12-variable-resolution-design.md}, docs/plans/v1e1-outline.md · verify: `cargo test -p pin-toolkit --test readme_keys` · check: `grep -q 'V1e-1d close-out' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` · depends: T31
- [x] V1e1d.T33: FINAL REVIEW (Opus, `model: "anthropic/claude-opus-5-5"`, read-only): BA..HEAD against this plan. Output
  `$RD/final-review-1.md`; fixes `T33a…`, spot check each; then GATE and NIX at the tip.
  files: — · verify: verdict approve · check: — · depends: T32
- [x] V1e1d.T33a: README fixes from `final-review.md` M1, M2, L1–L3: the memory bound holds for typical configs only; a heavy project may reach `limits.project-units` earlier (skipped uses, exit 0; raise the setting to lift it); the comment correction covers pins whose tag comes from a variable; L2 and L3 wording. files: README.md, docs/plans/v1e1d-plan.md · verify: `scripts/check-readme-anchors.sh`, `cargo test -p pin-toolkit --test readme_keys` · depends: T33

## Design notes (not router tasks; read first)

### §A Motivation and inventory

**A.1 Requirement.** A resolve-anyway pin (`app:$TAG@sha256:<d>  # 1.0`) keeps its tag in a comment, and a later run compares
that comment with the variable (V §5.7, S62). Two things go wrong. (a) If the digest is right but the comment is not (a
hand edit, or a retag `3` → `3.19` with one digest), the row is `ok`; at the next bump the wrong record can raise a false
`tag moved` alarm (final review 1, answer 1). (b) One comment holds one tag, so two images with different tags on one line
are refused (D439); the owner asked for `# 3.12, 3.13` by position (2026-12-09). Separately, every file model keeps its
YAML tree for the whole pass (85 of 230 MB in the follow-heavy case, D565) though only four kinds of facts are read later.

**A.2 Touch points** (at `d204f365`; T0 verifies):
- `pin-core/src/oci/decide.rs`: `plan_image_recorded` l.307, `taken_for` l.352, `plan_bumped` l.365, `edited` l.401; tests
  `composed_tag_serving_the_held_digest_is_ok` l.834, `recorded_tag_unverified_keeps_moved_verdict` l.848.
- `pin-core/src/edit.rs`: `coalesce_comments` l.60, `comment_body` l.144, `version_in` l.171, `comment_insert` l.184.
- `pin-core/src/origin.rs`: `Site::recorded_tag` l.82, `line_tag` l.93, `Use::own_tail` l.522.
- `pin-core/src/run/pass.rs`: `Routed` l.161, `over` l.274 (`drop_pins` closure), `resolve` l.352, `LineRead` l.430,
  `one_line_tag` l.442, `shared_comment` l.484, `recorded_tag` l.514, `on_foreign_line` l.532, `foreign_lines` l.549, test l.776 (`LineRead` l.430 is a type alias).
- `pin-core/src/run/pass/route.rs`: `edits` l.22, `per_line` l.80, `settle` l.105, `refused` l.131, `route` l.171,
  `shares_line` l.217, `recorded` l.226, `comment` l.249; tests l.813, l.892.
- `pin-core/src/run/pass/site_edit.rs`: `route` l.25, `comment` l.71, `tag_token` l.91, `guard` l.121, `line_units` l.149,
  `own_splice` l.202. `stale.rs`: `replaced_pin` l.35, `context_rows` l.93 (l.112), `failed` l.184 (l.215). `post.rs`:
  `check` l.36, `updated` l.102. `fake.rs` `pin_tag` l.447.
- `pin-core/src/plugin.rs`: `recorded_on_line` l.493, `reads_record` l.500, `record_differs` l.507, `composed_tag` l.513.
  `pin-gitlab-ci/src/lib.rs`: l.196–238, `resolve_use` l.258, `anyway_pin` l.321, `tag_range` l.327.
- `pin-gitlab-ci/src/pipeline/`: `load.rs` `FileModel` l.18, `Loader` l.42, `read` l.199; `uses.rs` `file_targets` l.41,
  `declared_images` l.59; `mod.rs` `build` l.173 (l.203–204), `evaluate_within` l.352 (l.443), l.719–720, `entry_docs` l.793;
  `occur.rs` `alias_reads` l.454, `reference_reads` l.507, `reference_bindings` l.553, `at_use` l.665, `Deep` l.702;
  `value.rs` `Scalar` l.43, `Map` l.72, `Ctx` l.338, `file_scalars` l.527, `scalar` l.564.
- `pin-gitlab-ci/tests/budget_memory.rs`: `FOLLOW_HEAP`, `FOLLOW_RSS`, `pass_peak_memory_follow_heavy`.
- Toolkit tests: `variables_anyway.rs` l.585, l.763, l.917; `variables_anyway_families_scope.rs` l.633, l.668; `readme_keys.rs`
  l.571. README l.1108 (V1e-1c), l.1217–1238, l.3304–3312, l.3585–3586, l.1195, l.1948, l.3667.

A.2 verified at BA (d204f365) by T0: every name and line number above matches; only the `LineRead` and `on_foreign_line`/`foreign_lines` items are corrected. Test-line hits of A.3 are in `$RD/base.md`.

**A.3 Greps T0 runs** (worktree root):
- `grep -rn 'one comment on this line\|no safe place for comment\|put the images on separate lines' crates README.md`
- `grep -rn 'recorded_tag\|line_tag\|one_line_tag\|shared_comment\|replaced_pin\|tag_token' crates/pin-core/src`
- `grep -rn 'm\.docs\|\.docs\b\|FileModel {\|Loader::new(' crates/pin-gitlab-ci/src` (docs readers at planning: `occur.rs` 3,
  `uses.rs` 2, `mod.rs` 2)
- `grep -rn 'Routed {' crates/pin-core/src/run/pass*` (no field is added)
- `git log --oneline "$BA" -- crates/pin-core/src/run/pass crates/pin-core/src/plugin.rs | head`

**A.4 Files to read first** (implementer; T0 for all): V §5.4 step 6, §5.7, §5.9, S55, S62; main spec D420–D440, D565, D567.
Lane R: `run/pass.rs` (`over` … `foreign_lines`), `route.rs`, `site_edit.rs`, `stale.rs` (production halves), `oci/decide.rs` from
l.283. Lane M: `load.rs`, `uses.rs`, `occur.rs` l.445–860, `value.rs` to l.600, `budget.rs` l.1–125.

### §B Approach

**B.1 Records.** One new module, `run/pass/line_record.rs`, owns the comment of a line: which tokens hold a record (slots, from
the text alone), what each reads, and what the comment says after the run. Reading (`resolve`, `context_rows`, `failed`) and
writing (`route::per_line`) both go through it:

```
Lines::new(project text) ── recorded(site) ─→ resolve_use(…, recorded) ─→ Plan{comment: Some(tag)}
        │                                                               │  route/site_edit: Comment::Tag(tag)
        └── slots + record ──────────→ per_line: after(slots) ─→ one splice for the line, or refuse its writers
                                              ↓
                    site_edit::guard (own_splice, line_units) → post::check → line_units again (drop_pins)
```

`one_line_tag` settled plans before routing because one comment could hold one tag; with a tag per slot that step is not
needed and is deleted.

**B.2 Memory.** `Loader::read` computes what later steps read from the tree (`Facts`) and lets the tree die with the call. One
tree is alive at a time. Then `Map` stores each key once and an index only for maps above 8 entries, and `Scalar.top` is shared.
No output, no budget weight and no limit changes; PARITY proves it.
Arithmetic (`rss-after.md`, realistic, 9.76 MB followed): 230.3 MB (23.6 ×) − tree 85 MB = 145.3 MB = **14.9 ×**, plus `Facts`
(small here) → gate 15.5 × at T18. 14 × = 136.6 MB needs ≥ 8.7 MB more from T19–T21; they work on 22 MB of `Map` entries and
key index, the same parts in 27 MB of merged copies, and `Scalar.top`. So 14 × is a claim about T21, not about the tree drop.

**B.3 Lane file ownership.**

| Lane | Owns |
|---|---|
| 0 | `pin-gitlab-ci/tests/model_parity.rs` and its snapshot; the `spend_table` test; the `refalias` shape (before Fork A) |
| R | `pin-core/src/{edit.rs,plugin.rs,oci/decide.rs,run/pass.rs}`, `pin-core/src/run/pass/{line_record,route,site_edit,stale,post,fake}.rs`, `pin-gitlab-ci/src/lib.rs`, `pin-toolkit/tests/{variables_anyway.rs,variables_anyway_families_scope.rs}` |
| M | `pin-gitlab-ci/src/pipeline/**`, `pin-gitlab-ci/tests/budget_memory.rs` |
| A1 / A2 | `pin-toolkit/tests/{line_tags.rs,line_tags_settle.rs}` / `pin-toolkit/tests/comment_only.rs` |

### §C Decisions (D620–D633; D634 = T17's charge, not needed; D635–D639 from the reviews)

| # | Choice | Rationale | Rejected alternative, why |
|---|---|---|---|
| D620 | A comment that records another **version** than the composed tag is corrected: a version word (starts with a digit, or `v` and a digit) that is a tag of that repository today (one more request, on a differing version only). A current pin is re-pinned with the same digest and the right comment (`--check` exits 1); a moved re-pin writes the right comment at once. Every other word (`# latest`, `# stable`, `# approved`) stays, so D427's T26h holds. **Narrowed by D635** (what is a record at all) and D637 (no correction to a followed tag) | the comment is the pin's record; a wrong version raises a false alarm later, or lets a moved tag pass as a bump (`# 3.19.1` beside `TAG: "3"`). In doubt a word is a note (main, plan review). Without the re-pin half a run would not settle (H5) | the carry-over's literal fix (any word ≠ tag): overwrites notes; any word that is a tag: overwrites `# latest`, `# prod`; a note only: `--check` stays green on a wrong record |
| D621 | An edit that writes the digest it replaces holds no stale pin: refused → `skipped`; in a context file → no row | the pin is right, only its label is old; exit 1 for a file the run may not write cannot be fixed by the user's run | D437's `unresolved` row: a red pipeline for a label |
| D622 | Row: `pinned (tag comment <old> corrected to <new>, same digest)`, notice plain | old and new token are equal, so the row must say what changed; both words are tag tokens (D78) | no reason: a `pinned` row without a visible change |
| D623 | The slots of a line are its tokens that end in a digest and name no literal tag in their own text, told by `Plugin::record_slot(token)`; a token shared by jobs counts once, a failed use counts | the position must not move when a variable cannot be resolved in one run | rank among the uses that read their record this run (`reads_record`): one unresolved neighbour shifts every position; every image on the line: contradicts today's lines (busybox beside `$T`, T41a) |
| D624 | A record is one version item (every slot's tag, as today) or n ≥ 2 tag tokens separated by commas **when n = the number of slots before the run**; any other list, and a list on a line without slots, is a note: not read, never replaced. **Narrowed by D635** | the safe side: the moved-tag guard decides, as without a comment; `# reviewed, ok` stays | nearest match: reads a wrong tag; a list with names (`api=3.12`): not what the owner asked, longer lines |
| D625 | The comment of a line is computed once, in `per_line`: a written slot takes its new tag, every other slot keeps its item; all equal → one tag. When one item stands for several slots, a slot that writes nothing keeps it only if it equals its composed tag, else the line's writers are refused as today (`stale pin … kept`). Replaces D439, D431's line rule and `one_line_tag`. **Narrowed by D636** (a comment that stays right refuses nobody) and D637 | slots are independent, so a blocked neighbour no longer stops a re-pin; one word over several images is a record only if it is right for each (`# latest` never becomes `# 3, latest`) | keep the pre-routing settlement and patch each plan's comment: two places decide one comment; the neighbour's composed tag in place of the word: overwrites a note |
| D626 | First pins write a list when their tags differ and join a readable record; refused (`no safe place for comment`) unless every other slot's item equals its composed tag (or, without a comment, its pin is current), and beside a note. T26c stays. **Narrowed by D637** (followed text) | never write a tag the run did not verify; user text is never extended | always join: `# cache` becomes `# cache, 3.13`; test only slots whose tag is known: a failed neighbour lets the note through (H3) |
| D627 | The groups whose tags share one planned comment splice are a unit: one dropped after routing (guard, include update, post-check) drops the others, re-pins included; an image refused in routing is in no unit | a list whose items do not fit the digests is worse than no change; a routing refusal is already known to the comment | every slot of the line: an escaped neighbour would block a bump; recompute the comment after each drop: a third writer of it |
| D628 | `own_splice` accepts a list only with the group's own tag, tag tokens only, at the line's end or over the exact record | defence in depth (D419, D436) | trust `per_line` |
| D629 | `FileModel` keeps `Facts` (targets, declared images, entries of other documents, alias reads, `!reference` tags), not the tree; for run files and followed files alike | the four readers need little; the tree was 37 % of the peak | keep trees of run files only: two shapes of one type; parse again when needed: time, and the shared path budget would pay twice |
| D630 | A document GitLab does not read is charged when the file is read, once, not once per pipeline (its uses are charged per pipeline: **D638**) | it is built once now; the difference is a few nodes (`spec:` headers) | replay the old charge: a counter for a cost that no longer exists |
| D631 | `Map`: `Rc<str>` keys shared by entries, index and copies; an index only past 8 entries | keys were stored twice and copied by every merge; most maps are small | an ordered-map crate: a new dependency (CARGO0) |
| D632 | `Scalar.top: Option<Rc<str>>`, one per top-level key | one heap string per scalar for a handful of names | drop `top` and pass the key down: every constructor changes |
| D633 | `limits.project-units`, its weights and the 256 MiB path budget stay (**D638** adds one weight; V1e-2a's D706 and D707 change the one of copied texts and add one per part) | a cheaper model is a margin first; raising limits changes which projects are refused (§L Q4) | raise the default in the same milestone |
| D635 | A comment is a record only when its `#` starts the line's comment or follows two blanks, as the tool appends a tag, and never on a line that ends inside a string (`comment_ok` false for a token starting there); else a note (narrows D620, D624). A `#` in a string of the line starts no comment (T23b) | `# see issue #3` is a sentence, and `3` is often a real tag: D620 rewrote it to `#3.19` (T22 H1). `X: "K # 0.9⏎ Y"` is a value (T23 L1). The site guard reads by the same rule, from its own token, so the scan must know strings: without that a first pin beside `"y # z"` ended in an `internal:` row (T23b N2) and a real record was a note (N3) | only the first `#` of a line: loses the tag the tool appends after a user's comment (M4b-2) |
| D636 | Where the line keeps its slots and every tag written is the one its slot records, the comment stays and no other slot is asked (narrows D625). A re-pin D625 does refuse says how to go on: `…; write one tag per image in the comment` | `--accept-moved` beside an image whose variable is unknown was refused on every run with nothing to write (T22 H2); the refusal had no remedy in its row (T22 M1, main) | write the neighbour's unverified tag into a list: D625's rejected alternative |
| D637 | Followed text does not reach a line's comment through a neighbour: a use holding some that was not looked up (leak guard) has no known tag, and a first pin writes no followed tag of another image; both refuse the first pin (`no safe place for comment`). Also with case D on: there the neighbour's own first pin writes its tag (narrows D625, D626). Only the bytes of the tag count: a followed registry before the run file's own tag refuses nothing (T23b N5). A wrong comment is not corrected (D620) where that would write a followed tag without case D (`followed-definition`): a right pin is `ok`, a moved one is re-pinned beside its old comment. A bump and `--accept-moved` write the tag as before (R-l). The stale-pin checks (D437, D438) ask the leak guard before they compare followed text with the comment | the row told whether the comment names the withheld text, one guess per line (T23 M1; D501's rule for rows); the tag would land in a commit without the opt-in (T23 L2, T23b N6, main); asking may print a line, once per run, which told one guess (T23b N4) | ask the policy for case D of the neighbour: a lookup for a hand-made line (a held pin of a followed tag without a comment) |
| D638 | Every use spends `USE_UNITS` = 80 beside its texts, in every document (narrows D630, D633), and `MANY_PARTS_UNITS` = 10 for each part of its value past the eighth (`FREE_PARTS`; `$REG/app:$TAG` is five parts); part lists have no spare room (T23b). Merged with V1e-2a: 10, not 20 as built in V1e-1d, as D707 charges every part (2 units and its text) | a use without a value keeps about 1 930 bytes in the whole pass; without the charge 63 KB of YAML took 5.3 GB (T23 H1). 500 MB at the default cap (D387, D408) needs 76. A part keeps about 200 bytes more in two models: `$A` × 50 took 5.1 GB (T23b N1). Image names as people write them pay no surcharge. V1e-1d alone: two models of names of up to eight parts peaked at 738 MB; merged, two models of any name measured (2 to 100 parts) peak at 478 MB. With 20 beside D707, an honest project (200 pipelines, a template of 100 jobs with three images of 12 parts) needed 103 % of the default; with 10 it needs 91 % (`main`: 44 %) | 24 (the review: 1.3 KB at 55 B/unit): holds for one model only, two peak at 1.1 GB; 64: two models fit (450 MB), the pass does not (571 MB); undo D630: leaves the uses of the configuration at 2 units; charge every part: about 100 units more for `$REG/app:$TAG`; share the parts between pipelines: a redesign |
| D639 | A line whose end lies in a mapping key, or in any scalar below a local tag or in a complex key, holds no comment; one rule for the pipeline and discover (`Doc::breaks`, `yaml::scan_breaks`; widens D297, main spec §6.2 "Not covered") | a plain run changed a variable's name (T23 M2) | the whole span of a tagged node: refuses pins beside `!reference [.a,⏎ b]`, where a comment is safe |

### §D Behaviour (README "Behaviour changes (V1e-1d)")

- A pin whose digest is right but whose comment names another version of the same image is corrected: `pinned (tag comment 1.0
  corrected to 1.1, same digest)`; `--check` exits 1 until a run has done it. This overwrites a hand-written version too
  (`# 3.19.1` beside `TAG: "3"` becomes `# 3`). Only versions (`1.0`, `v2`) that are tags of the image are corrected; words
  (`# approved`, `# latest`, `# reviewed, ok`) stay.
- A moved tag that is re-pinned gets the right version in its comment in the same run (before: the old one stayed).
- Several images with different tags on one line are pinned: `services: [api:$A@…, worker:$B@…]  # 2.4.1, 2.5.0`. The tags follow
  the order of the images whose own text names no tag (`$REG/app:$TAG`, `$IMG`; an image without any tag counts as `latest`,
  as in today's comment); `busybox:1.36` is not listed; equal tags stay one tag. A line that said `one comment on this line for
  tags …` (exit 1) is now re-pinned (exit 0).
- When the number of tags does not match the images (one was removed by hand), the comment is a note: not read, not changed;
  the moved-tag guard decides the next bump. Correct the comment by hand.
- If one image of a shared comment cannot be written late in the run (such as an include updated in the same run), the others
  wait too: `stale pin … kept: not written: another image on this line is refused (…)`, exit 1.
- One tag over several images, one of which may have another (its variable is unknown, or it has no tag of its own): a bump beside it is
  refused, exit 1, where it was written before: `stale pin … kept: no safe place for comment; write one tag per image in the
  comment` (`# 1.2.3` → `# 1.2.3, 1.2.3`; D625, D636).
- A first pin beside an image whose tag comes from another project's file is `skipped (no safe place for comment)` when the line has no
  comment (D637).
- A comment naming another version than a tag from another project's file is corrected only with `followed-definition` on (D620, D637).
- No comment is written on a line that ends inside a multi-line key or tagged string (before: into it; D639).
- A pin in a context file with a followed variable and a right comment now also asks for the own registry path (one
  projects-API read per run at most, a warning where it is unknown; review 3 L3).
- An older pin-toolkit does not read a list and reports a bump there as a moved tag.
- Less memory for large projects; the limits are the same, and each image and include entry counts 80 units, 10 (20 before the merge with V1e-2a) more for each part of
  its value past the eighth (D638).

### §E Scenario coverage

| Scenario (new ones go to V at T32) | Check (task) | Planted violation → red | Seen |
|---|---|---|---|
| S71 current digest, comment names another version (row 93) | `s71_stale_label_corrected` (T27), T2 units | the `Current` arm unchanged | [x] |
| S71 retag, then bump under `block` | `s71_retag_then_bump_is_no_moved_tag` (T27) | same | [x] |
| S71 words kept | `current_pin_with_word_comment_is_ok` (T2), `s71_words_kept` (T27), `t26h_…` (existing) | no version-word test | [x] |
| S71 moved re-pin corrects its comment (H5) | `moved_repin_corrects_the_comment` (T2), `runs_settle` (T26) | the `Repin` arm unchanged | [x] |
| S71 context file, escaped token | `context_relabel_has_no_row` (T3), `s71_context_file_silent` (T28) | revert T3 | [x] |
| S72 two tags, first pin (row 94; amends S55) | `s72_two_tags_first_pin` (T24), `s55_variants` (T12) | refuse unequal tags | [x] |
| S73 one of two tags bumped (row 95; amends S62, D439) | `s73_one_tag_bumped` (T24), `t45a_…lists_both_tags` (T10) | items swapped; the bumped tag alone | [x] |
| S73 blocked neighbour | `s73_blocked_neighbour` (T24), `repin_keeps_the_blocked_slots_tag` (T10) | a non-writer's item replaced | [x] |
| S74 count mismatch, notes | `recorded_none_on_count_mismatch` (T6), `repin_never_replaces_a_note` (T10), `s74_removed_image_never_misreads`, `s74_notes_survive` (T25) | the first item on mismatch; a mismatched list as a record | [x] |
| One word over several images | `after_table` (T8), `repin_beside_a_word_is_refused` (T10) | the `single` test dropped | [x] |
| S75 a third image joins | `site_pin_joins_a_record` (T12), `s75_third_service_joins` (T25) | list without the new slot | [x] |
| S55 one tag, one comment | `s55_row76_flow_line_one_comment` (existing) | `body` never collapses | [x] |
| Unknown neighbour | `site_pin_beside_unknown_slot_refused`, `site_pin_beside_a_note_refused` (T12) | the unknown rule dropped; `composed` tested only when known | [x] |
| Unit | `unit_covers_repins`, `routing_refusal_stops_no_repin`, `updated_drop_takes_the_line` (T13) | no call in `drop_pins`; units from every group | [x] |
| Runs settle | `runs_settle` (T26) | `after` keeps a writer's old item | [x] |
| Model unchanged | `model_parity` (T1), `spend_table` | a loader without `image_paths` (T14) | [x] |
| Memory | `pass_peak_memory_follow_heavy` (T18 ≤ 15.5 ×, T21 ≤ 14 ×), `refalias` (T17) | `docs` kept | [x] |

### §F Snippets

**F.1 `oci/decide.rs`**

```rust
let differs = recorded.filter(|w| *w != tag && tag_ok(tag));          // `recorded` is already a tag token
// …the bump branch as today…
/// D620: the record names another version than the pin; any other word may be a note.
let wrong = async || match differs.filter(|w| version_word(w)) {
    Some(w) => digest_at(ctx, r, w).await.map(|_| w),
    None => None,
};
Ok(ImageDecision::Current) => match (wrong().await, r.digest.as_deref()) {
    (Some(w), Some(held)) => relabelled(composed, w, tag, held),
    _ => Plan::new(Status::Ok),
},
// Repin: comment: (accepted || wrong().await.is_some()).then(|| tag.to_string()), the rest as today

fn version_word(w: &str) -> bool { w.strip_prefix('v').unwrap_or(w).starts_with(|c: char| c.is_ascii_digit()) }

/// The digest `r`'s repository serves at tag `w` today; an error is none.
async fn digest_at(ctx: &Ctx, r: &ImageRef, w: &str) -> Option<String>;   // `taken_for` = `== Some(held)`

fn relabelled(composed: &str, old: &str, tag: &str, held: &str) -> Plan {
    let Some(at) = composed.rfind('@') else { return internal(NO_SEPARATOR) };
    let text = format!("tag comment {old} corrected to {tag}, same digest");
    Plan {
        comment: Some(tag.to_string()),
        reason: Some(Skip::new(ReasonClass::Policy, text)),
        ..edited(Status::Pinned, at + 1..composed.len(), held.to_string())
    }
}
```

The digest edit stays in the plan (old = new): `route::recorded` recognises a digest re-pin by it. `stale::replaced_pin` (T3):
`.filter(|e| text.get(e.range.clone()) != Some(e.with.as_str()))` before the search.

**F.2 `edit.rs`**

```rust
/// The tags a trailing comment records (D624); ranges relative to `seg`, the bytes after a token up to its line end.
pub struct Record { pub body: Range<usize>, pub items: Vec<Range<usize>> }
/// One version item (`version_in`), or ≥ 2 tag tokens separated by `,` and blanks; anything else is user text.
pub fn record_in(seg: &str) -> Option<Record>;
```

**F.3 `Plugin::record_slot`** (GitLab)

```rust
fn record_slot(&self, token: &str) -> bool {
    let t = unquoted(token);
    t.rsplit_once("@sha256:").is_some_and(|(name, hex)| {
        is_hex64(hex) && tag_range(name).is_none_or(|r| name[r].contains('$'))
    })
}
```

**F.4 `run/pass/line_record.rs`**

```rust
pub(super) struct Lines<'f> { lines: BTreeMap<(FileId, usize), Line<'f>>, index: BTreeMap<FileId, LineIndex> }
pub(super) struct Line<'f> {
    slots: Vec<usize>,                               // token starts, ascending, distinct
    said: Said<'f>,
}
/// The comment ending a line, against its slots before the run (D624).
pub(super) enum Said<'f> {
    Nothing,
    Record { body: Range<usize>, items: Vec<&'f str> },   // slots ≠ ∅ ∧ |items| ∈ {1, |slots|}
    Note,                                                 // everything else: not read, never replaced
}
impl<'f> Lines<'f> {
    pub(super) fn new<P: Plugin>(p: &P, project: &Project<P::Target>, files: &'f dyn ProjectFiles) -> Self;
    /// items = [t] ⇒ t;  |items| = |slots| ⇒ items[rank(at.span.start)];  else None
    pub(super) fn recorded(&self, at: &Site) -> Option<&'f str>;
}
```

The line of a token is `LineIndex::line_of(span.end)`, O(log n); never `line_end`, which scans the line per use.

**F.5 The comment after the run**

```rust
pub(super) struct Slot<'a> {
    pub old: bool,                  // held a digest before this run
    pub write: Option<&'a str>,     // the tag of a plan that still writes (not refused in routing)
    pub item: Option<&'a str>,      // its record before the run
    pub composed: Option<&'a str>,  // the tag its value composes, whatever was decided; None when it failed
    pub current: bool,              // after this run its digest is `composed`'s (plan ok, or re-pinned)
}
/// `single`: one item stands for every slot.
pub(super) fn after(slots: &[Slot<'_>], single: bool) -> Option<String> {
    let strict = single || slots.iter().any(|s| s.write.is_some() && !s.old);
    let tag = |s: &Slot<'_>| match (s.write, s.item) {
        (Some(w), _) => Some(w),
        (None, Some(i)) if strict && s.composed != Some(i) => None,   // may be a note (D625, D626)
        (None, Some(i)) => Some(i),
        (None, None) => s.composed.filter(|_| s.current),
    };
    Some(body(&slots.iter().map(tag).collect::<Option<Vec<_>>>()?))
}
```

The slots after the run = the tokens for which `record_slot` holds once this run's value splices are applied (so an
own-site pin `$T-slim@…` counts).

| slots (write / item / composed) | item stands for | result |
|---|---|---|
| 2.4.1 / – ; 2.5.0 / – (both new) | – | `2.4.1, 2.5.0` |
| 2.4.1 / – ; 2.4.1 / – (both new) | – | `2.4.1` |
| – / 3.12 / 3.12 ; 3.13 / 3.12 | all | `3.12, 3.13` |
| – / 3.12 / 3.12 (blocked: moved) ; 3.14 / 3.12 | all | `3.12, 3.14` |
| – / 3.12 / 3.15 (blocked) ; 3.14 / 3.13 | its slot | `3.12, 3.14` |
| 3.13 / 3.12 ; – / 3.13 / 3.13 | its slot | `3.13` |
| – / 3.12 / 3.12 ; – / 3.13 / 3.13 ; 7 / – (new) | its slot | `3.12, 3.13, 7` |
| – / latest / 3 (ok) ; 3.13 / latest | all | `None` (H2) |
| – / 3.12 / 3.15 (blocked) ; 3.14 / 3.12 | all | `None` |
| – / – / none ; 3.13 / – (new) | – | `None` |
| – / cache / 3.12 ; 3.13 / – (new) | all | `None` |
| – / cache / none (failed) ; 3.13 / – (new) | all | `None` (H3) |

**F.6 `route.rs`**

```rust
/// What a group writes at the end of its line: its own comment (a component, an include), or its tag in the line's record.
enum Comment { Own(Splice), Tag(String) }
// per_line, ∀ line with a Tag writer, the first rule that matches:
//   1 an Own comment on the line   ⇒ refuse the Tag writers (as today)
//   2 no slot before the run       ⇒ site_edit::comment(site, text, after): its rules for `#` unchanged, a note refuses
//   3 Said::Record                 ⇒ after = None ⇒ refuse the writers;  body = after ⇒ no splice;
//                                    else Splice::replace(body, after), the first writer holds it
//   4 Said::Nothing                ⇒ first pins: after = None ⇒ refuse, else insert at the line's end;  re-pins alone: as today
//   5 Said::Note                   ⇒ first pins refused;  re-pins: as today, never a replace
```

"As today" for a re-pin without a readable record = `route::comment`: other slots on the line → no comment (T26c), else
`comment_insert`, which appends after a note (`# reviewed, ok  # 3.13`; the last comment is the record of the next run).

**F.7 `load.rs`**

```rust
/// What later steps read from a file's YAML tree, taken while it is alive (D629).
#[derive(Debug, Default)]
pub(crate) struct Facts {
    pub targets: Vec<(&'static str, bool, Rc<Scalar>)>,
    pub declared: Vec<usize>,
    pub others: Vec<(usize, Vec<EntryUse>)>,        // (document, its include entries), the configuration excluded
    pub alias_reads: Vec<(usize, usize)>,            // (scalar start, 1-based line of its first alias)
    pub tags: Vec<RefTag>,                           // also where an alias copies a tag to
    pub own_tags: Vec<Rc<[String]>>,                 // each tag once, at its own place
}
pub(crate) struct RefTag { pub at: usize, pub path: Vec<Seg<'static>>, pub args: Rc<[String]> }
```

**F.8 `value.rs`**

```rust
pub(crate) struct Map { entries: Vec<(Rc<str>, Value)>, index: Option<HashMap<Rc<str>, u32>> }
const SMALL: usize = 8;   // no index up to here
// get:    index ? entries[index[k]] : entries.iter().find(k)
// insert: past SMALL ⇒ build the index once;  remove: shift positions > i, as today
```

### §G Test data

**G.1 Parity shapes** (one text, `crates/pin-gitlab-ci/tests/common/shapes.rs`, since T1b; `model_parity.rs` and `spend_table` include it): two documents with `spec:` first; two pipelines including
one two-document file; an unread document with `component: $X/…`; an `image-paths` file; `alias_dag(12)` read by a script;
an anchored include entry with an alias and `<<:`; `!reference` at a script, an image, below an alias and in a conditional
file; three run files including two shared ones; one followed file (`Followed`); a map of 9 and of 8 keys with `<<:`. `refalias` (T1)
is a `budget_memory` shape, not a parity shape.

**G.2 Security checklist**

| Invariant | Check | Plant | Seen |
|---|---|---|---|
| R1 a record never quiets a moved tag unless `repo:<record>` serves the held digest (D427, per slot) | T25 mismatch, `recorded_tag_unverified_keeps_moved_verdict` (existing) | bump without `taken_for` | [x] |
| R2 a wrong count or order never re-pins quietly | T6, T25 | the first item on mismatch | [x] |
| R3 bytes written into a comment are tag tokens or were already there; never a line break | T11, `after_round_trips` (T8) | drop the token test in `own_splice` | [x] |
| R4 only the record's bytes and the digests change | T24, T26 | replace from the first `#` | [ ] |
| R5 requests: at most one more per differing record; none for `off`, for context files with an equal record, or behind the leak guard | T28, `t45e_…` (existing), `off_decision_never_relabels` (T2) | look up before the decision | [x] |
| R6 one line costs linear work | `lines_index_linear` (T6) | `line_end` per use | [x] |
| R7 followed text: a followed file is never written; the comment holds the composed tag only (as V1e-1c) | T28 case D | — (existing `assert_no_marker` rule) | n/a |
| R8 a note never changes: only an item verified as a tag of its image, or equal to the composed tag, is replaced | `s74_notes_survive` (T25), `s71_words_kept` (T27), `repin_never_replaces_a_note` (T10) | no version-word test; a mismatched list as a record | [x] |

### §H Type checking and testing strategy

- rustc and clippy `-D warnings` per task (TC, TG, TT). They are expected to reject: a reader of `FileModel.docs` left at T18, a
  `Map` caller that copies a `String` key, an unhandled `Comment` variant.
- Principles gate: N/A, the repository has no principles document; the invariants above stand in. No violation to track.
- Unit (pin-core): grammar, index, settlement (pure, table and property tests), guard, decision with wiremock. Unit
  (pin-gitlab-ci): slot rule, facts, `Map`. Snapshot: `model_parity`. End to end (toolkit, wiremock): S71–S75, both modes.
- Properties: `record_in_single_is_version_in`, `every_reader_with_a_digest_is_a_slot`, `after_changes_only_written_slots`,
  `after_round_trips`, `map_equals_model`, `runs_settle`. Literals only for texts a user reads.
- Performance: MEM (release, ignored tests, by hand at T0, T1, T17, T18, T21, T30). Live: nothing new.

### §J Coverage gap (by hand, T29)

- The memory tests are ignored in GATE (except `hostile_shapes_…`); T17, T18, T21 and T30 run them on an idle machine.
- One real project with a pinned flow line of two tags against a real registry: run, bump, `--check`.
- A GitLab job with such a line starts both services (the comment is YAML, so this checks the pins, not the comment).

### §K Risks and residuals

- R-a D620 turns `--check` red once for repositories whose comment names a wrong version, and overwrites a hand-written one.
  README and overview say so; owner question Q1.
- R-b After a hand edit that changes the number of images, the comment is a note until it is corrected; the next bump is
  reported as a moved tag (safe side). `--accept-moved` appends its tag only on a line with one slot (T26c).
- R-c An own-site pin of `$T-slim` on a line that already has a one-tag comment writes no comment itself, so the following run
  corrects the line. Rare; not covered.
- R-d The recorded tag was deleted from the registry: the comment stays (`ok`), as for a foreign word.
- R-e Lane M's facts are taken for every loaded file, also for files only the include graph loads; `timing_at_cap` (T21) shows
  whether that costs time.
- R-f T18 misses 15.5 × or T21 misses 14 ×: stop, report the massif split; main decides, and the owner hears the new number.
- R-h A word comment (`# latest`, written by the tool when `TAG` was `latest`) stays after the variable changes to a tag with the
  same digest; the false alarm at a later bump remains for words. The price of never touching notes.
- R-i One item over several images, all bumped, one of them blocked: the others are refused until the blocked one is settled.
  Same for a moved re-pin under `warn` whose shared version comment is wrong for an `ok` neighbour (D625, H5): kept until a hand edit. The same case: a wrong single comment that is no longer corrected (D637) blocks a neighbour's
  bump until the comment lists one tag per image (`# 0.9, 0.9`; review 3 L2).
- R-j A bump still replaces a word that is a tag serving the held digest (`# latest` → `# 3.13`), as since V1e-1c (S62, T26g).
- R-k Follow-up (memory accounting): the 500 MB of D387 does not hold for uses with values (D638). Two models at the default cap: names of
  up to eight parts 521-738 MB (tested ≤ 750 MB; whole pass up to 949 MB VmHWM, target 700). Long texts cost one unit per 64 bytes, as
  before this milestone: an 8 KB literal beside `$A` 3.2 GB, `$A` of 60 KB 2.3 GB (one model 59.6 B/unit, limit 55), `$A` of 8 KB 1.7 GB,
  a job name of 1 000 bytes 839 MB. No test holds a bound for these.
  Merged with V1e-2a (D706, D707): names of any number of parts ≤ 478 MB (tested ≤ 500 MB), the whole pass up to 569 MB of heap and
  708 MB VmHWM (eight parts; D408's targets are 500 and 700, no test); the long texts, in this order, 858, 905,
  798 and 509 MB. For two models of long texts there is still no test.
- R-l A bump of a pin whose tag is followed writes that tag into the comment without case D, and `--accept-moved` adds it to a line
  without a comment, both as before this milestone (D637 stops the correction and the first pin beside it).
- R-m Three YAML shapes hide a record behind a string (`{? "y # z" : 1}`, `{x: !t,"y # z": 1}`, a plain value starting
  `:"`): a first pin beside them is `unresolved (internal: …)`; nothing wrong is written (review 3 L1).
- R-g V1e-2a merges first: only `plugin.rs`, README, `readme_keys.rs` and the specs can conflict; T0 is repeated.

### §L Open for the owner (through main; recommended defaults)

- Q1 (D620) A comment that names another existing *version* of the image is corrected, also a hand-written one, and fails
  `--check` once. **Default: yes.** Alternative: keep it; then the false alarm after a retag stays, and `# 3.19.1` beside
  `TAG: "3"` lets a moved `3` pass as a bump. (Words such as `# latest` stay either way: main's rule.)
- Q2 (D623) The list names only the images whose tag comes from a variable, in line order; equal tags stay one tag.
  **Default: yes.** Alternative: list every image of the line; changes today's one-tag lines.
- Q3 (D626) A new image added to a pinned line joins the list by itself when the comment is right for every other image.
  **Default: yes.** Alternative: leave such an image
  unpinned until the user edits the comment.
- Q4 (D633) The project size limit stays although the model gets lighter. **Default: yes, raise it later with numbers.**
- For main: D635–D639 used by T22a/T23a; new V scenario numbers S71–S75 and rows 93–95 (free at planning, also in V1e-2a's plan).

### §M Suggested batches

| Batch | Tasks | Agent |
|---|---|---|
| 0 | T0, T1 | one implementer (serial) |
| R ∥ M | T2–T7, T8–T13 ∥ T14–T18, T19–T21 | two implementers, two legs each |
| Reviews | T22 ∥ T23 | review card ∥ Opus |
| A1 ∥ A2 | T24–T26 ∥ T27–T28 | test-only |
| Close | T29–T33 | orchestrator, Opus for T30 and T33 |

### §O Decisions taken alone (planner; main may overrule by number)

- O1 One milestone, two independent lanes; either lane can merge without the other if the other stalls.
- O2 D620 narrows the carry-over's literal fix to versions that exist, because the literal fix would overwrite notes (D427).
- O3 T26c (D429) stays: an accepted move on a shared line without a comment still writes none.
- O4 The scan of the per-file path (`discover`, `yaml::scan`) and `dense_services` memory are out of scope (D408 residual).

### §P Plan-review resolution (`$RD/plan-review.md`; each finding checked against the code at `d204f365`)

| Finding | Verified | Change |
|---|---|---|
| H1 `TT variables_anyway` runs 0 tests | yes: no test name holds it; T32's `TT readme_keys` had the same fault | command TA (T2, T7, T9, T10, T12); `--test readme_keys` (T32); 0 tests = failure (Invariants) |
| H2 one word split into a list | yes: `(None, Some(i)) => Some(i)` | D625, F.5 `single`: keep the item only if it equals the composed tag, else refuse. **Differs** from the review's first branch (take the neighbour's composed tag): that would overwrite the note |
| H3 first pin extends an unverified word | yes: no test when `composed` is `None` | D626, F.5 `composed != Some(i)`; the tag is known also for blocked and off slots, so these still join when the item is right |
| H4 list grammar overwrites notes | yes: F.6 had no order, a mismatched list was a record | D624 `Said::Note`, F.6 rules 1–5; T6, T10, T12, T25 tests |
| H5 a moved re-pin does not settle | yes: `Repin` writes a comment only when `accepted` | D620, F.1, T2 (two permitted test changes), T26 with a rebuilt tag |
| H6 14 × at T18 is out of reach | yes: 145.3 MB / 9.76 MB = 14.9 × | T18 ≤ 15.5 ×, T21 ≤ 14 × with the stop; arithmetic §B.2; told in the overview |
| M1 units drop too much | yes: `line_units` counts routing refusals | D627, T13: units of the planned splice, taken after routing; §D line |
| M2 T18's tests need the tree | yes | the tests parse `m.text` again (T14); files added to T18 |
| M3 `Facts.tags` not measured | yes: `tags` is per pipeline today | shape `refalias` (T1), gates in T17, D634 as the fallback; `TARGET_*` stay (T21) |
| M4 overview understates D620 | yes | overview rewritten; D620 itself narrowed to versions (main's rule: `# latest` survives), so T26h stays unchanged |
| L1 T10 routes site groups | yes | they keep today's rule until T12 |
| L2 ≤ 40 stub runs | yes | `line_tags_settle.rs` (T26) |
| L3 spec rows | yes | T32 adds D418, D419, D420, D496 |
| L4 untagged image listed as `latest` | yes | documented (§D), not excluded: today's first pin already writes `# latest` for it (`pin_tag`) |
