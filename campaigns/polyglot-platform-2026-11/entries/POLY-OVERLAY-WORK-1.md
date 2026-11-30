# POLY-OVERLAY-WORK-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** A `change-work` item accepts `group`, `parallel` and `serves`, `WorkGraph` exposes them, bad values refuse with `ChangeErrorKind::Work`, and the work and contribution identities do not change when the three keys are added.

**Write.** `crates/vibe-core/src/manifest/change/work.rs`, `crates/vibe-core/src/manifest/change/work_cases.rs`, `crates/vibe-core/src/manifest/change/mod.rs`, `formats/corpora/change-work/e1/valid/extensions.toml`, `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-core --lib manifest::change::work_cases`

**Depends on.** none

**Read first.**
- `crates/vibe-core/src/manifest/change/work.rs` (`WorkItem`, `WorkGraph::parse_documents`, `refusal`, `canonical_unique`)
- `crates/vibe-core/src/manifest/change/identity.rs` (fn `items`: the work recipe frames only id, predecessors, needs and touches)
- `crates/vibe-core/src/manifest/change/m_02_b_2_cases.rs` (fns `change` and `graph`; test `registered_work_corpus_uses_the_actual_structural_reader`)
- `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml` (section 8, fact WORK-ITEM-EXTENSIONS)

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-080#WORK-ITEM-EXTENSIONS. Status: WORK-ITEM-EXTENSIONS becomes impl/done in this entry.

**Decisions already made.**
- `WorkItem` gains three fields after `touches`, in this order: `#[serde(default)] pub group: Option<String>`, `#[serde(default)] pub parallel: bool`, `#[serde(default)] pub serves: Vec<String>`. `deny_unknown_fields` stays, so `done`, `owner`, `current` and every other unknown key still refuse. There is no struct literal of `WorkItem` in the workspace today (`grep -rn "WorkItem {" crates` shows only the definition); if one appears, give it `group: None, parallel: false, serves: Vec::new()`.
- The identity decision: the work recipe `sha256:vibe-change-work-v1` and the contribution recipe do not frame the three keys (PROP-080 WORK-ITEM-EXTENSIONS says so, and PROP-071 CHANGE-INDEPENDENT-IDENTITIES frames only ids, predecessors, needs and touches). `identity.rs` is not edited; the test below proves the digests stay equal.
- Validation, added in `parse_documents` inside the item loop after the touches check and before the item is inserted:
  - `group` present and empty, or holding a character for which `char::is_control` is true: `refusal("work.items.group", "group must be non-empty text without control characters")`.
  - each `serves` value must start with `spec://`, contain no whitespace, contain exactly one `#`, have a non-empty part between `spec://` and `#` that contains `/`, and have after `#` an id matching `[A-Za-z][A-Za-z0-9_-]*`; otherwise `refusal("work.items.serves", "serves must list spec:// addresses with an id")`. A value that repeats in one item: `refusal("work.items.serves", "duplicate authored declaration")`. The authored order of `serves` is kept (it is not sorted).
  - `parallel` of a non-boolean type fails the serde shape and refuses as today (`ChangeErrorKind::Work`, field `work`).
- `format.change-work` stays at epoch 1; `formats/REGISTRY.toml` is not edited. The new corpus file holds exactly the work document of PROP-080 section 8.
- No `unwrap`/`expect` in production code. `work.rs` is 211 lines today and stays under 600; `mod.rs` grows by 2 lines. clippy `-D warnings` applies.

**Tests and steps.**
1. Edit `WorkItem` and `parse_documents` as decided. Keep the existing `WorkItem` doctest compiling.
2. Create `formats/corpora/change-work/e1/valid/extensions.toml` with exactly these bytes (final newline included):
```
schema = 1

[[items]]
id = 'work-t012'
predecessors = ['work-t011']
needs = [{kind='implementation',target='src/session/timeout.rs'}]
touches = ['src/session/timeout.rs']
group = 'Phase 3: User Story 1'
parallel = true
serves = ['spec://org.acme/auth/speckit/007-remember-me/spec#US1']

[[items]]
id = 'work-t011'
needs = [{kind='verification',target='tests/session_timeout.rs'}]
```
3. In `mod.rs` add `#[cfg(test)]` and `mod work_cases;` after the existing `mod m_02_b_2_cases;` line. Create `work_cases.rs` with `use super::*;`, `use std::path::Path;`, the `ID` and `TEXT` constants and the `change` fn of `m_02_b_2_cases.rs`, and `const EXTENSIONS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../formats/corpora/change-work/e1/valid/extensions.toml"));`.
4. Test `work_items_accept_group_parallel_and_serves` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#WORK-ITEM-EXTENSIONS")]`: `WorkGraph::parse_documents(&[EXTENSIONS])` gives item `work-t012` with `group == Some("Phase 3: User Story 1".into())`, `parallel == true`, `serves == ["spec://org.acme/auth/speckit/007-remember-me/spec#US1"]`, and item `work-t011` with `group == None`, `parallel == false`, `serves.is_empty()`.
5. Test `work_extensions_do_not_enter_the_work_identity` (same edge): let `plain` be `EXTENSIONS` with the three lines `group = 'Phase 3: User Story 1'\n`, `parallel = true\n` and `serves = ['spec://org.acme/auth/speckit/007-remember-me/spec#US1']\n` removed (`str::replace` with `""`). With `let c = change(TEXT);` assert `WorkGraph::parse_documents(&[EXTENSIONS]).unwrap().identity(&c).unwrap() == WorkGraph::parse_documents(&[&plain]).unwrap().identity(&c).unwrap()` and the same equality for `contribution_identity(&c, &["work-t012"])`.
6. Test `work_extensions_refuse_bad_values` (same edge): with `let base = "schema=1\n[[items]]\nid='work-a'\n";` assert `WorkGraph::parse_documents(&[&format!("{base}{extra}")]).unwrap_err().field` equals `work.items.group` for the Rust literals `"group=''\n"` and `"group=\"a\\u0007b\"\n"` (a TOML basic string whose `\u0007` escape is the BEL control character); equals `work.items.serves` for `serves=['spec://org.acme/auth/x']\n`, for `serves=['spec://org.acme/auth/x#A','spec://org.acme/auth/x#A']\n` and for `serves=['https://example.org/x#A']\n`; and the `kind` is `ChangeErrorKind::Work` for `parallel='yes'\n` and for `done=true\n`. Then in `PROP-080-overlay-operations-and-fold.xml` replace `<WORK-ITEM-EXTENSIONS fact="true" status="spec/done">` with `<WORK-ITEM-EXTENSIONS fact="true" status="impl/done">`, run the check, `cargo test -p vibe-core --lib manifest::change::m_02_b_2_cases` (existing work tests stay green), `cargo fmt -p vibe-core` and `cargo clippy -p vibe-core --all-targets -- -D warnings`.

**Not in this entry.** Reading `tasks.md` of a dialect (POLY-SPECKIT-TASKS), resolving `serves` addresses against units, any completion or scheduling field, and `vibe change show` output of the new fields.

Entries that write `crates/vibe-core/src/manifest/change/mod.rs` or `PROP-080-overlay-operations-and-fold.xml` run one after another.
