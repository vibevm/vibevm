# Entry WDP-02 — Zero-Fork In-Process Git Blob Verification, `O(E+F+D)` Parent Index, Redundant `revision()` Removal & Fast `xml_facts()`

- **Planning baseline SHA:** `399df2babfabc586bfb1070aa972a7d6d78b81a6`
- **Prerequisites:** `WDP-01`
- **Write area:**
  - `crates/vibe-workflow/src/diagnose/evidence.rs`
  - `crates/vibe-workflow/tests/evidence_blob_verification.rs` (new)
- **Read files:**
  - `crates/vibe-workflow/src/diagnose/evidence.rs`
  - `crates/vibe-workflow/Cargo.toml`
  - `crates/vibe-workflow/tests/diagnose_distinguishes_consumer_domains.rs`
- **Check:** `bash tools/cargo-test-ran.sh -p vibe-workflow --test evidence_blob_verification`
- **Lead post-step:** Also verify `bash tools/cargo-test-ran.sh -p vibe-workflow --lib matches_git_blob_oid` and `cargo test -p vibe-workflow`.

## Pre-Made Decisions

1. **Conform rules (`no-unwrap-in-domain`, 600-line `src/` cap):**
   - ZERO `.unwrap()` or `.expect()` in production code inside `evidence.rs`.
   - `evidence.rs` is currently 530 lines — keep it strictly ≤585 lines (keep any inline `#[cfg(test)] mod tests` concise ≤25 lines).
2. **In-process Git blob verification (`matches_git_blob_oid`):**
   - Use existing direct dependencies `ring::digest::{Context, SHA1_FOR_LEGACY_USE_ONLY}` and `sha2::{Digest, Sha256}` from `crates/vibe-workflow/Cargo.toml` (zero new crates).
   - When parsing `git ls-tree -r -t -z rev -- .` in `health()`, store `(mode: u32, kind: &str, oid: &str)` in `entries` (mode = `f.next()`, kind = `f.next()`, oid = `f.next()`), and update the `entries.get(s)` mode check from `|(mode, _)|` to `|(mode, _, _)|`.
   - Implement `fn matches_git_blob_oid(kind: &str, mode: u32, oid: &str, bytes: &[u8]) -> bool`:
     - Require `kind == "blob"` AND `matches!(mode, 0o100644 | 0o100755)`.
     - Header: `format!("blob {}\0", bytes.len())`.
     - If `oid.len() == 40`: hash `header.as_bytes()` then `bytes` with `ring::digest::Context::new(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY)`, format lowercase hex via `digest.as_ref().iter().map(|b| format!("{b:02x}")).collect::<String>()` (note: `ring::digest::Digest` does NOT implement `LowerHex`), compare `== oid`.
     - If `oid.len() == 64`: hash `header.as_bytes()` then `bytes` with `sha2::Sha256`, compare `format!("{:x}", hasher.finalize()) == oid`.
     - Any other `oid.len()`: return `false`.
   - Replace `matches_blob` (`git cat-file blob`) with `entries.get(p).is_some_and(|&(mode, kind, oid)| matches_git_blob_oid(kind, mode, oid, bytes))` — zero `git cat-file` subprocesses!
3. **Deduplicate `w.blobs` with full security key:**
   - Maintain `let mut verified_blobs = std::collections::HashSet::<(&str, &str, Option<u32>)>::new();` inside the `for b in &w.blobs` loop in `health()`.
   - Key strictly on `(p, b.sha256.as_str(), b.mode)` and insert ONLY after the entry passes verification (so a duplicate path with a conflicting `sha256` or `mode` is NEVER skipped).
4. **Pre-index `entries` and `derived` by parent directory (`O(E + F + D)`):**
   - Build `expected_by_parent: HashMap<&Path, BTreeSet<&Path>>` once from `entries.keys().map(Path::new).chain(derived.keys().map(Path::new))` grouped by `p.parent()`.
   - Inside `for dir in &w.directories`, compare `expected_by_parent.get(dir.as_path())` (default empty set) against `recorded`.
5. **Remove strictly redundant inner `revision(root)` and skip unnecessary `revision()`:**
   - Delete the inner `if revision(root)?.as_str() != rev { return None; }` inside `health()` (`native()` immediately runs `rev == revision(root)` and resets `h = Health::default()` on mismatch).
   - In `native()`, check `let has_specmap = d.tree.files.contains(&join(d.root, "specmap.toml"));`. When `requirements.is_empty() && !has_specmap`, skip calling `revision(root)` (before and after) since neither `health()` nor the `requirements` match arm consumes `rev` or `stable`. Keep the full outer `snapshot()` + `revision()` TOCTOU bracket whenever `!requirements.is_empty() || has_specmap`.
6. **Fast-path attribute-less opening tags in `xml_facts()`:**
   - In `xml_facts()`, before allocating a `<status...` tag string for `progress_core::element::lex_element`, check `let tail = &text[end..];`:
     - If `name != "fact"` and `let Some(after) = tail.strip_prefix('>')`, set `text = after; stack.push(name); continue;`
     - If `name != "fact"` and `let Some(after) = tail.strip_prefix("/>")`, set `text = after; continue;`
   - Reuse a single `String` scratch buffer (`scratch.clear(); scratch.push_str("<status"); scratch.push_str(slice);`) for attributed tags.

## Required Tests

1. In `crates/vibe-workflow/tests/evidence_blob_verification.rs` (with `specmark::scope!` and `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE")]`):
   - `health_verifies_committed_blobs_and_rejects_dirty_working_tree`: real `git init` repo with `vibe.toml`, `specmap.toml`, spec & source files committed; verify `diagnose` computes `unresolved-host-edges` (`count = Some(0)`), then mutate a tracked file and verify health becomes `None`.
   - `xml_facts_fast_path_preserves_counts_on_attributeless_and_attributed_tags`: consumer with XML spec containing bare `<p>`, `<li>`, self-closing `<br/>` alongside `<F1 fact="true" status="impl/done">`, `<fact id="F2" status="spec/done"/>`, and `<F3 fact="true" status="spec/void" requires="implementation"/>`; verify exact `classified`, `void`, `invalid-requires-on-void` measurements.
   - `health_verifies_sha256_git_repo_when_git_supports_it`: attempt `git init --object-format=sha256`; if supported by host git, commit `vibe.toml` + `specmap.toml` + spec/source and verify `unresolved-host-edges` resolves (`count = Some(0)`).
2. In `crates/vibe-workflow/src/diagnose/evidence.rs` (`#[cfg(test)] mod tests`, ≤20 lines):
   - `matches_git_blob_oid_checks_sha1_sha256_and_rejects_non_blobs`: verify valid 40-hex SHA-1 and 64-hex SHA-256 blobs match, while `kind != "blob"`, modes `0o120000` / `0o040000` / `0o160000`, wrong digest, and invalid OID lengths return `false`.

## Tempting Overreach (Not in this entry)

- Do NOT modify `crates/vibe-trace`, vendored `specmap-core`, `diagnose.rs`, or `slop/`.
- Do NOT remove the outer TOCTOU `revision()` / `snapshot()` bracket when `!requirements.is_empty() || has_specmap`.
