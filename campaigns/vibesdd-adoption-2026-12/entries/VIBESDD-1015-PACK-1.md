# VIBESDD-1015-PACK-1

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The legacy trial and first-hour lesson resolve the five-skill flow at exactly 1.0.14.

**Write.** `crates/vibe-cli/tests/trial_vibesdd/support.rs`, `crates/vibe-cli/tests/trial_vibesdd/first.rs`, `crates/vibe-cli/tests/vibesdd_lesson.rs`, `crates/vibe-cli/tests/vibesdd_support/lesson.rs`, `crates/vibe-cli/tests/vibesdd_package/support.rs`, `crates/vibe-cli/tests/vibesdd_bootstrap_collision.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test trial_vibesdd first::legacy_flow_lock_1014_trial -- --exact && TERM=xterm-256color bash tools/cargo-test-ran.sh -p vibe-cli --test vibesdd_lesson legacy_flow_lock_1014_lesson -- --exact`

**Depends on.** none

**Read first.**
- `crates/vibe-cli/tests/trial_vibesdd/support.rs` — init_flow, isolated, verify_binary
- `crates/vibe-cli/tests/trial_vibesdd/first.rs` — toml_at and trial_01_offline_first_pin
- `crates/vibe-cli/tests/vibesdd_lesson.rs` — first_hour_matches_only_its_documented_examples
- `crates/vibe-cli/tests/vibesdd_support/lesson.rs` — check_first_hour
- `vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13/examples/hour-init/example.toml` — registry_packages release allowlist
- `vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13/examples/hour-domain/example.toml` — work/myproj in the inherited registry
- `crates/vibe-doc/src/examples/sandbox.rs` — build_fixture; FIXTURES is f
- `crates/vibe-cli/src/commands/init/from_flow.rs` — prepare parses PackageRef

**Spec.** <spec://org.vibevm.core/vibevm/common/PROP-094#VIBESDD-1015-SURFACE>. Status unchanged.

**Decisions already made.**
- F0-005 precedes any new canonical vibesdd slot. Baseline lengths: support 159, first 383, lesson target 12, lesson helper 137. Retain verify_binary. The lesson fixture already copies an exact release; do not rewrite its unversioned documented command or captures.
- At most 500 changed authored lines; unmodified release copies are not new prose. Rust files stay within 600 lines; `specmark::scope!`, verifying test edges, `#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-094#VIBESDD-1015-SURFACE")]` for gated domain code, no unwrap/expect in domain code, doctests on public lib items, `cargo fmt`, Clippy `-D warnings`. The lead regenerates specmap.json.

**Tests and steps.**
1. In `init_flow` replace only the from-flow argument by `org.vibevm.world/vibesdd@=1.0.14`. Pin the identical full-catalogue arguments in `vibesdd_package/support.rs::init_package` and `vibesdd_bootstrap_collision.rs` to `@=1.0.14`; bare versions are caret requirements (`vibe-core/src/package_ref.rs::VersionSpec::parse`). Leave reduced-registry recordings alone. Extract `init_flow_from(user: &UserScratch, parent: &Path, registry: &Path) -> PathBuf`; keep `init_flow` as the real local-catalogue wrapper.
2. Add `first::legacy_flow_lock_1014_trial`. Build a temp registry from the seven exact slots in hour-init; copy the old flow there a second time as v1.0.15, changing only that temporary manifest version to 1.0.15. Call the extracted fixture helper. Before the pin this selects the wrong lock.
3. In `check_first_hour` after the nine-example check parse `temp.path().join("examples/f/hour-domain/work/myproj/vibe.lock")`; verify the installed manifest and the isolated registry. Define `legacy_flow_lock_1014_lesson` in vibesdd_lesson.rs calling the checked helper. Set `.env("TERM", "xterm-256color")` on the actual `doc check --examples` Command before spawning it. Run the two separately filtered wrappers above; neither test can mask a zero-match result in the other.
4. In both tests require exactly one matching `[[package]]` by group/name, not the first row; compare version and read its installed `vibe.toml`, compare ordered names, not directory counts. In the lesson also assert the registry has no other vibesdd release.
```text
org.vibevm.world/vibesdd@1.0.14
vibesdd-change vibesdd-build vibesdd-review-fold vibesdd-inspect vibesdd-adopt
```

**Not in this entry.** No edits to either legacy package, PROP-091, PROP-092, the twelve eval recordings, or lesson examples.
