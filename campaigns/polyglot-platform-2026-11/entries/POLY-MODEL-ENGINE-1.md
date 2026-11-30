# POLY-MODEL-ENGINE-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `cargo xtask sync-engines --check` exits 0: the root `sync-engines.toml` mirrors the authored crates into the six v1.0.13 packages the workspace builds and records the six v1.0.12 `crates/vendor` dirs as frozen slots.

**Write.** `sync-engines.toml`, `vibevm/vibepacks/org.vibevm.ai-native/*/v1.0.13/crates/vendor/core-ai-native-specmap/src/generated/mod.rs` (the six vendored copies of one file, rewritten by `cargo xtask sync-engines`, never by hand)

**Check.** `cargo xtask sync-engines --check`

**Depends on.** none

**Read first.**
- `sync-engines.toml` (repository root): lines 4 to 6 (`frozen_targets = []`) and the 20 `v1.0.12` values of its nine `[[sync]]` sets
- `xtask/src/sync_engines.rs`: `SyncManifest::frozen_targets` (superseded slots no set writes), `uncovered_vendor_dirs`, `mirror_crate`, `run_sync_engines` (the `--check` refusal and summary lines)
- `Cargo.toml` (repository root): the engine paths under `vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-lang/v1.0.13/crates/vendor/`

**Spec.** None: this entry repairs the repository's vendor-sync tooling, which POLY-MODEL-ENGINE-2 needs; no PROP fact changes.

**Decisions already made.**
- Why the check fails today: the root `Cargo.toml` builds the vendored engine copies under `rust-ai-native-lang/v1.0.13/crates/vendor/` (since commit `0f21b5526`), but `sync-engines.toml` still names v1.0.12 in all 20 `source_root` and `targets` values. The six v1.0.13 `crates/vendor` dirs are the target of no set, so `--check` refuses before it compares a file: it names those six dirs on stderr and fails with `sync-engines --check: 6 of 12 vendored engine dir(s) under vibevm/vibepacks/org.vibevm.ai-native/ are the target of no [[sync]] set (named above). …`. `tools/self-check.sh` stopped running this gate in `558982a4a`, which is how the gap went unseen.
- Every set moves to v1.0.13, and the six v1.0.12 vendor dirs go to `frozen_targets`, the list the tool keeps for superseded slots that no set writes (the 1.0.12 slots stay immutable inputs beside the 1.0.13 ones, commit `706bb9186`).
- With the manifest at v1.0.13, the only drift across its 51 pairs at `3bf4a7285` is one comment line of `core-ai-native-specmap/src/generated/mod.rs` in each of the six vendored copies (`v1.0.12/schemas/` where the authored copy says `v1.0.13/schemas/`, commit `b7558171e`). So the check passes only after `cargo xtask sync-engines` has mirrored the authored file over the six vendored ones; that run belongs to this entry and writes nothing else (6 file operations on a first run). The comment change alters no build.
- A vendored file is never edited or copied by hand. No v1.0.12 directory, nothing under `vibevm/vibedeps/` and not `xtask/src/sync_engines.rs` is changed.
- The check is a cargo command, not a test run, so it does not go through `tools/cargo-test-ran.sh`: its exit code is the verdict. `cargo xtask` is the alias `run --quiet --package xtask --` of `.cargo/config.toml`; building xtask needs no gitignored binary.

**Tests and steps.**
1. Run the check before changing anything: `cargo xtask sync-engines --check` exits non-zero and names the six v1.0.13 `crates/vendor` dirs as the target of no `[[sync]]` set. If it exits 0, the entry is already true.
2. Edit the root `sync-engines.toml` in this order. (a) Replace every `v1.0.12` with `v1.0.13`: `sed -i 's/v1\.0\.12/v1.0.13/g' sync-engines.toml`; afterwards `grep -c 'v1\.0\.13' sync-engines.toml` prints `20` and `grep -c 'v1\.0\.12' sync-engines.toml` prints `0`. (b) Replace lines 4 to 6, which read
   ```toml
   # Every surviving package slot is live at 1.0.0. No superseded vendor tree is
   # retained outside the sync sets below.
   frozen_targets = []
   ```
   with
   ```toml
   # The 1.0.12 slots are immutable inputs beside the live 1.0.13 slots: their
   # vendored engines stay as released, and no sync set below writes them.
   frozen_targets = [
       "vibevm/vibepacks/org.vibevm.ai-native/go-ai-native-lang/v1.0.12/crates/vendor",
       "vibevm/vibepacks/org.vibevm.ai-native/go-ai-native-mcp/v1.0.12/crates/vendor",
       "vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-lang/v1.0.12/crates/vendor",
       "vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-mcp/v1.0.12/crates/vendor",
       "vibevm/vibepacks/org.vibevm.ai-native/typescript-ai-native-lang/v1.0.12/crates/vendor",
       "vibevm/vibepacks/org.vibevm.ai-native/typescript-ai-native-mcp/v1.0.12/crates/vendor",
   ]
   ```
3. Run `cargo xtask sync-engines` from the repository root. It rewrites the comment line of `src/generated/mod.rs` in each of the six vendored copies of `core-ai-native-specmap` and nothing else; `git status --short` then lists `sync-engines.toml` and those six files only.
4. Run the check: `cargo xtask sync-engines --check` exits 0 and its last line is exactly:
   ```
   sync-engines --check: every vendored crate matches its authored source (51 pair(s) across 9 sync set(s)); 12 vendored engine dir(s) under vibevm/vibepacks/org.vibevm.ai-native/ accounted for (6 sync targets, 6 recorded frozen slots).
   ```

**Not in this entry.** Any engine code (POLY-MODEL-ENGINE-2), a new test for the xtask, putting the gate back into `tools/self-check.sh`, changing `xtask/src/sync_engines.rs`, editing a v1.0.12 directory or `vibevm/vibedeps/`, and running `vibe reinstall`.

Entries that write `sync-engines.toml` or a vendored copy under `vibevm/vibepacks/org.vibevm.ai-native/*/v1.0.13/crates/vendor/` run one after another.
