# Mode 2 Cold Gate F Review Packet — `repo-packages-and-providers-2026-12`

`##subagent-quiet-clause` — Do NOT run the full 145k session boot lane. Read ONLY this packet, the Mode 2 campaign documents named below, and perform scoped read-only source verification (`Grep` / `Glob` / `Read`, plus `wc -l`) in `/data/orca/workspaces/vibevm/vibevm-builder-9`.

## Hard Rules
- **STRICTLY READ-ONLY** on all repository tracked files: do NOT edit source files, do NOT run `cargo build` or `cargo test`, do NOT run `git commit`.
- Write your cold review report ONLY to:
  `/data/git/vibevm/campaigns/repo-packages-and-providers-2026-12/audit/raw/gate-f-review.md`

## Documents Under Review
1. `campaigns/repo-packages-and-providers-2026-12/VISION.md`
2. `campaigns/repo-packages-and-providers-2026-12/CONTRACT.md`
3. `campaigns/repo-packages-and-providers-2026-12/PLAN.md`
4. `campaigns/repo-packages-and-providers-2026-12/entries/RPP-01.md`
5. `campaigns/repo-packages-and-providers-2026-12/entries/RPP-02.md`
6. `campaigns/repo-packages-and-providers-2026-12/entries/RPP-03.md`
7. `campaigns/repo-packages-and-providers-2026-12/entries/RPP-04.md`
8. `campaigns/repo-packages-and-providers-2026-12/entries/RPP-05.md`
9. `campaigns/repo-packages-and-providers-2026-12/audit/raw/scout-1-package-kinds-registries-and-spot.md`
10. `campaigns/repo-packages-and-providers-2026-12/audit/raw/scout-2-app-lifecycle-and-provider-seam.md`
11. `campaigns/repo-packages-and-providers-2026-12/audit/raw/cold-skeptic.md`
12. `vibevm/vibespecs/common/PROP-097-repo-packages-and-ecosystem-providers.xml`

## Five Gate F Verification Checks
1. **Wave Write-Set Disjointness & Dependency Completeness:**
   - Verify Wave 2a (`RPP-02`), Wave 2b (`RPP-03`), and Wave 2c (`RPP-04`) have 100% disjoint write areas AND that every crate dependency edge they need (`vibe-registry` vs `vibe-app` vs `vibe-core`) already exists in `Cargo.toml` without circular dependencies or `fence_tests.rs` violations!
2. **Exact API & Signature Compatibility Across Waves:**
   - Check that every public type/function `RPP-02` and `RPP-03` export (`PackedVibepkg`, `VerifiedArchiveStage`, `enroll_repo_package`, `uninstall_repo_package`, `export_spot_repo_package`, `list_installed_repo_packages`, `ProviderTransport`, `synthesize`, `sync_installed_provider_registries`, `unregister_provider_registries`) matches what `RPP-05` (`vibe-cli`) calls, and check whether `vibe-app` depends on `vibe-registry` or only `vibe-core` (`Cargo.toml` check!).
3. **Exhaustive `PackageKind` & `RegistryType` Coverage:**
   - Cross-check `RPP-01` against `crates/vibe-wire/tests/vocabulary_parity.rs` and all `RegistryType` consumers so Wave 1 compiles `--workspace --all-targets` cleanly on its own before Wave 2 branches from it!
4. **Security & Conformance Completeness:**
   - Verify Cold Skeptic `H1..H6` and `M1..M6` are concretely enforced (secret-free cache for `access_file`, alias collision preflight, `namespace_group` confinement, `$app_root` path confinement, `env_clear` + bounded pipes/deadlines, `--offline` zero-spawn, reverse-dependency check on provider uninstall, `< 600` line budget on 580+ line files).
5. **Verdict (`APPROVE` or `REVISE`):**
   - Emit an explicit `APPROVE` or `REVISE` verdict with numbered, surgical fixes for any blocker found.

When finished writing `/data/git/vibevm/campaigns/repo-packages-and-providers-2026-12/audit/raw/gate-f-review.md`, call `orca orchestration worker_done`.
