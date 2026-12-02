# VSDD-DOCS-EVALS-LESSON-1

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** An example fixture can name exact checkout package versions to copy into its private offline registry without embedding a second copy of the methodology.

**Write.** `crates/vibe-doc/src/examples/fixture.rs`, `crates/vibe-doc/src/examples/sandbox.rs`, `crates/vibe-doc/src/examples/sandbox/registry_packages.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-doc --lib named_registry_packages_are_private_pinned_inputs`

**Depends on.** none

**Read first.**
- `crates/vibe-doc/src/examples/fixture.rs`: FixtureFile, FixtureDecl, REGISTRY_DIR, read_fixture.
- `crates/vibe-doc/src/examples/sandbox.rs`: RunnerEnv.repo_root, materialise, clone_for_example, copy_tree, create_dir.
- `crates/vibe-doc/src/examples/tests.rs`: env and package; local tempdir, no real home.
- `crates/vibe-doc/src/error.rs`: DocError::Fixture.
- `crates/vibe-cli/src/commands/doc.rs`: RunnerEnv constructed with env.cwd as repo_root.
- `vibevm/vibespecs/common/PROP-092-vibesdd-lessons-evals-and-trials.xml`: FIRST-HOUR-FIXTURES.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-092#FIRST-HOUR-FIXTURES`.

**Decisions already made.**
- FixtureFile has `deny_unknown_fields`; FixtureDecl is default-derived and has no external struct literals at the planning revision. Add only `#[serde(default)] pub registry_packages: Vec<String>` on FixtureDecl. Existing recipes do nothing new. No generic host path, environment expansion, dependency solving, network or symlink copying. Run a checkout-dependent recipe with the checkout root as doc check's current directory. Missing input is red, not skipped. Step/overlay copies currently accept only sandbox state; existing `none` contains git-practices 1.0.0, not the required release.
- Input is a list of literal `group/name@version` selections. Registry root is exclusively `RunnerEnv.repo_root/vibevm/vibepacks`, output is `root/registry/group/name/vVERSION`. Accept dot-separated lower-case ASCII alphanumeric/hyphen group labels, lower-case ASCII alphanumeric/hyphen name (each label/name starts with a letter, ends alphanumeric), three decimal version components without leading zero except zero itself. Reject every other character, extra separator or unversioned coordinate. No path supplied by a page or fixture is passed directly to a filesystem join. Reject symlinks/reparse points in either chain or subtree, duplicate destinations and pre-existing targets including dangling links; fail before running commands. Copy ordinary bytes and directory structure, not hardlinks; do not mutate sources. The resulting copy is reachable as the normal fixture registry even after cloning.
- Baseline lines: fixture.rs 343, sandbox.rs 474, registry_packages.rs new (0); cap patch at 230 lines, keep src files under 600. First Rust module item `specmark::scope!` for FIRST-HOUR-FIXTURES; annotate helper with `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-092#FIRST-HOUR-FIXTURES")]` and test with corresponding verifies. No new public functions/traits in lib.rs or doctest surface; no production unwrap/expect; cargo fmt and clippy -D warnings. Lead regenerates specmap.json.

**Tests and steps.**
1. Declare `mod registry_packages;` in sandbox.rs. Immediately after the fixture overlay/substitute_tree and before running steps, call `registry_packages::stage(name, &decl.fixture.registry_packages, env.repo_root.as_deref(), &root)?;`. Add `pub(super) fn stage(fixture: &str, selections: &[String], repo: Option<&Path>, root: &Path) -> crate::error::Result<()>`. Empty selection succeeds without consulting repo. Validation/missing/collision error: `DocError::Fixture { fixture: fixture.to_owned(), message: format!("invalid or unavailable registry package: {selection}") }`. Preflight all selections, collecting pairs before copying. Walk only fixed, checked real directories, refuse non-regular entries, then use sandbox's copy_tree. Carry the exact selected package-root paths as relative metadata through Materialised, cached ancestors and clones. In copy_state/retarget_tree and descendant overlay/substitute_tree prune those subtrees before visiting files; reject overlays that enter protected destinations (including ancestor collisions) before copying. Ordinary overlay tokens and retargeting outside the protected roots keep working. No call to install/publish here.
2. Test `named_registry_packages_are_private_pinned_inputs` with two temp roots, fake checkout containing `vibevm/vibepacks/org.demo/guide/v1.0.14/note` with literal bytes `${REGISTRY} ${SANDBOX}\n` and a second file containing the parent fixture root in native path spelling (a retarget trap), and this literal recipe:
```toml
schema = 1
[fixture]
registry_packages = ["org.demo/guide@1.0.14"]
```
   Build the parent then a child `from` it with a real overlay `tree/work/note` containing `${REGISTRY}`. Clone that child twice. Compare deterministic path-and-byte digests of the source release, parent copy, inherited release and both cloned releases; verify the child work note resolves to its registry and retargets in the clones, while both trap files retain their literal bytes. Mutate the first cloned package and prove no other digest changes; reject a child overlay attempting to replace its inherited note. Check missing version `1.0.13`, `org.demo/../guide@1.0.14`, duplicates, pre-existing destination and (on Unix) a symlinked source directory all refuse without exposing its contents. With absent repo and an empty selection existing fixture semantics stay unchanged.

**Not in this entry.** A new CLI flag, runtime version changes, publishing, staged output in the source checkout or promotion of a lesson fact before there is a lesson.

Entries that write crates/vibe-doc/src/examples/fixture.rs run one after another. Entries that write crates/vibe-doc/src/examples/sandbox.rs run one after another.
