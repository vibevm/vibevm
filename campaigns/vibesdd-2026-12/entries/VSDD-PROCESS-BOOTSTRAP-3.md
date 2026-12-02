# VSDD-PROCESS-BOOTSTRAP-3

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Bootstrap preview verifies all source bytes and target parents and reports collisions without creating anything.

**Write.** `crates/vibe-workspace/src/bootstrap.rs`, `crates/vibe-workspace/src/bootstrap/preflight.rs`, `crates/vibe-workspace/src/lib.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workspace --lib bootstrap_preflight_lists_all_rows_without_writes`

**Depends on.** `VSDD-PROCESS-BOOTSTRAP-2`, `VSDD-PROCESS-AUTHORED-5`

**Read first.**
- `crates/vibe-workspace/src/installed_flows.rs`: InstalledFlow and held root
- `crates/vibe-safefs/src/project.rs`: dir_if_present, root_dir
- `crates/vibe-safefs/src/project/enumerate.rs`: child_names
- `crates/vibe-safefs/src/project/pinned.rs`: open_child_checked
- `crates/vibe-safefs/src/file/source_read.rs`: read_source_bytes_in
- `crates/vibe-safefs/src/component.rs`: identity_key, split_relative
- `crates/vibe-core/src/manifest/package/bootstrap.rs`: BootstrapDecl and BootstrapFile
- `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`: FLOW-BOOTSTRAP-COMMAND and REPORT

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-088#BOOTSTRAP-MANIFEST`, `spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND`, `spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-REPORT`.

**Decisions already made.**
- BootstrapReport fields in order protocol:&'static str,package:String,outcome:&'static str,files:Vec<BootstrapRow>,code:Option<&'static str> skipped when None; BootstrapRow {source:String,target:String,state:&'static str}. Protocol `vibe-flow-bootstrap/1`. Public `preview(selected:&SelectedWorkspace,package:&str)->anyhow::Result<BootstrapReport>`. Private `prepare(selected:&SelectedWorkspace,package:&str,apply:bool)->anyhow::Result<Prepared>` owns project handle, row list and retained source bytes. Success plan: planned; safe existing files: exists. Not a registered format.
- Baseline wc -l (0 = new): bootstrap.rs=0, preflight.rs=0, lib.rs=405. Keep every src file <600 lines and this patch ≤500 changed lines. New Rust files: first item `specmark::scope!` for the first URI above; public functions `#[specmark::spec(implements = URI)]`; tests `#[specmark::verifies(URI)]`, using literal URIs. Compiled docs for public lib.rs items/public traits, no production unwrap/expect, cargo fmt, clippy -D warnings. Lead regenerates specmap.json.

**Tests and steps.**
1. Require exactly one installed flow with matching group/name and a bootstrap table. Nonexistence/nonflow/no table: `flow bootstrap unavailable: {package}`. Hold selected project root separately from workspace root/slot. Preflight every source with read_source_bytes_in from held slot; source absent is error naming source. Never reopen ambient paths.
2. Walk targets under held root with child_names and identity_key for each component. Reject alias spelling and non-directory or unsafe parent, including dangling links. Map each admitted directory identity to its logical prefix and refuse a different prefix sharing the identity; identical shared prefixes are fine. Track each existing regular leaf’s physical FileIdentity from the held observation (`read_source_observation_in(...).identity()`), not merely its parent and normalized name; refuse repeated identities even at distinct paths. Never open a link to identify its referent. Leaf absent => create; safe regular existing => exists. Plan refuses unsafe leaf. Apply records ANY existing exact leaf including dangling link as exists without following it. Iterate full declaration order; preflight must not mkdir or publish anything. Return prepared bytes and verified parent/absent-suffix information for next entry.
3. Add `bootstrap_preflight_lists_all_rows_without_writes` with the following fixture and assertions:
```toml
[bootstrap]
files=[{source="s",target="new/a"},{source="s",target="keep"},{source="t",target="other"}]
```
Use actual installed starter manifest fixture from installed_flows.rs, s=one, t=two, prewrite keep=old and other=older. Preview rows [create,exists,exists], outcome planned, no code, no new directory. Replace other with a hard link to keep: two names, one file, both preview/apply preflight must refuse with the tree unchanged. Exercise two different parent prefixes with one physical identity in the parent map independently of filesystem support (inject the same held directory identity into the map); reject before any file creation. Remove t or replace a target parent with a link/non-directory; refuse without any write. Replace keep with a dangling link: apply preflight returns exists and plan refuses.

**Not in this entry.** Publishing or editing the project manifest.

Entries that write crates/vibe-workspace/src/bootstrap.rs run one after another. Entries that write crates/vibe-workspace/src/bootstrap/preflight.rs run one after another. Entries that write crates/vibe-workspace/src/lib.rs run one after another.
