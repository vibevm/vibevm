# VSDD-PROCESS-BOOTSTRAP-7

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Init from an installed flow plan declares the package and its validated default before installing and copying its starter files.

**Write.** `crates/vibe-cli/src/cli/init.rs`, `crates/vibe-cli/src/commands/init/mod.rs`, `crates/vibe-cli/src/commands/init/from_flow.rs`, `crates/vibe-cli/src/main.rs`, `crates/vibe-cli/tests/cli_init_from_flow.rs`, `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`, `crates/vibe-cli/src/commands/init/root_role.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_init_from_flow init_from_flow_installs_default_and_preserves_scaffold_on_refusal`

**Depends on.** `VSDD-PROCESS-BOOTSTRAP-6`, `VSDD-PROCESS-AUTHORED-4`, `VSDD-FOUNDATION-PREP`, `VSDD-FOUNDATION-INIT`

**Read first.**
- `crates/vibe-cli/src/cli/init.rs`: InitArgs
- `crates/vibe-cli/src/commands/init/mod.rs`: run, create_project uses root_role::plan before writing
- `crates/vibe-cli/src/commands/init/root_role.rs`: RootPlan.manifest, inherited group precedence
- `crates/vibe-cli/src/commands/install/resolver.rs`: build_install_resolver, project registry and offline inputs
- `crates/vibe-cli/src/commands/install/direct.rs`: run (exported as install::run_direct)
- `crates/vibe-cli/src/cli/pkg.rs`: InstallArgs.path, registry, offline
- `crates/vibe-workspace/src/bootstrap.rs`: apply
- `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`: INIT-FROM-FLOW

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-088#INIT-FROM-FLOW`, `spec://org.vibevm.core/vibevm/common/PROP-088#BOOTSTRAP-MANIFEST`. Status: `PROP-088#INIT-FROM-FLOW`, `PROP-088#BOOTSTRAP-MANIFEST` become impl/done in this entry.

**Decisions already made.**
- `InitArgs` gains #[arg(long)] from_flow:Option<String> plus #[arg(long,requires="from_flow")] registry:Option<PathBuf>. Keep global --offline; do not shadow it on InitArgs. Change init runner to accept embedded_root:Option<PathBuf> and root_offline:bool from main. The three product InitArgs literals use ..args.clone(); no field-by-field reconstruction elsewhere is necessary. Reject from_flow on legacy package/group, --type package, --detect-stack or already existing vibe.toml before mutation. Ordinary init untouched.
- Baseline wc -l (0 = new): init.rs=192, mod.rs=425, from_flow.rs=0, main.rs=542, cli_init_from_flow.rs=0, root_role.rs=563, PROP-088-authored-processes-gates-and-bootstrap.xml=40. Keep every src file <600 lines and this patch ≤500 changed lines. New Rust files: first item `specmark::scope!` for the first URI above; public functions `#[specmark::spec(implements = URI)]`; tests `#[specmark::verifies(URI)]`, using literal URIs. Compiled docs for public lib.rs items/public traits, no production unwrap/expect, cargo fmt, clippy -D warnings. Lead regenerates specmap.json.

**Tests and steps.**
1. In from_flow.rs prepare the requested package via the same install resolver/registry options used by ordinary project install. Resolve once and retain exact coordinate/version, validate selected manifest. Before resolving the package or writing anything, require the role actually returned by interactive collect_identity (as well as the noninteractive role) to be Project when from_flow is present. In root_role.rs use one pure role guard, with error `--from-flow requires a project`; call it immediately after interactive role selection before package prompts, and for explicit package flags. Add the unit test `from_flow_refuses_interactive_package` using the existing FakeIdentity dialogue selecting Package with init_type absent; invoke the production guard, assert the refusal and empty destination. Project selection still honors ordinary group precedence. Use its as_package_ref exact pin in plan.manifest.requires.packages; set plan.manifest.project.process from bootstrap.default_process only when present. Do this before create_project writes its planned manifest. No missing-bootstrap rejection until after install. Do not seed or hardcode any methodology bytes.
2. Preserve Foundation group implementation: explicit flag, interactive prompt, user default, local slug. Construct ordinary InstallArgs by parsing the real `Cli::try_parse_from` with `install --path <root> --assume-yes` plus supplied registry, match Command::Install; pass original offline and embedded root into run_direct. Install the already-declared exact package, revalidate installed manifest matches selected version/default, then call workspace bootstrap::apply. On collision return a single target-exists error listing paths. Preflight refusal retains scaffold, installed package and declaration/default without creating starter files. Propagate late errors from apply with their actual residual paths; no init cleanup by pathname. For raced collisions with residuals report both collision and residual paths, no duplicate diagnostic. Do not report init success before bootstrap succeeds.
3. Add `init_from_flow_installs_default_and_preserves_scaffold_on_refusal` with the following fixture and assertions:
```toml
[package]
group="org.demo"
name="starter"
kind="flow"
version="1.0.0"
[[process]]
name="desk"
path="desk.toml"
[bootstrap]
default_process="desk"
files=[{source="template",target="starter.txt"}]
```
Using UserScratch create registry/org.demo/starter/v1.0.0/{vibe.toml,template,desk.toml}, template bytes `starter` and schema-one desk with one literal artifact. Run `init demo --from-flow org.demo/starter --group org.app --offline --registry REG` with real binary. Assert manifest group org.app, exact package dependency, project.process desk, installed slot and starter bytes. Repeat without default -> no process. No bootstrap or target `vibe.toml` -> exit 1 with scaffold and installed slot intact, no other bootstrap files. In a separate project, run the ordinary install command with the same declared flow and no selector; assert registrations exist but project.process is absent. Repeat with an existing selector and assert it remains unchanged. Rerun the standalone plan/apply/refusal manifest-byte oracle from BOOTSTRAP-6; both real entrypoints must pass before MANIFEST promotion. Run the fake-dialogue guard unit test and `init_from_flow_preserves_late_residuals`, a cfg(test) init-adapter test injecting apply’s late residual error: exit failure, paths intact in diagnostic, scaffold/lock/default and residuals not removed. Require the uncontended init/ordinary-install oracle on Linux, macOS and Windows. Bind the ordinary install verification to BOOTSTRAP-MANIFEST.
4. On exactly these opening fact tags change `status="spec/done"` to `status="impl/done"`: `PROP-088#INIT-FROM-FLOW`, `PROP-088#BOOTSTRAP-MANIFEST`. Do not edit their prose.

**Not in this entry.** A new installer, Rust-embedded starter templates, or automatic changes to preexisting projects.

Entries that write crates/vibe-cli/src/cli/init.rs run one after another. Entries that write crates/vibe-cli/src/commands/init/mod.rs run one after another. Entries that write crates/vibe-cli/src/commands/init/from_flow.rs run one after another. Entries that write crates/vibe-cli/src/main.rs run one after another. Entries that write crates/vibe-cli/tests/cli_init_from_flow.rs run one after another. Entries that write vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml run one after another. Entries that write crates/vibe-cli/src/commands/init/root_role.rs run one after another.
