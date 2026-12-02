# VSDD-PACKAGE-SKILLS-6

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The installed boot router leads to exactly five independently usable skills without requiring private files or adding a package-owned command or verdict.

**Write.** `crates/vibe-cli/tests/vibesdd_package_surface.rs`, `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test vibesdd_package_surface installed_router_is_closed -- --exact`

**Depends on.** `VSDD-PACKAGE-SKILLS-5`

**Read first.**
- `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml`: boot, five skills, scope limitations.
- `crates/vibe-cli/tests/vibesdd_package/support.rs`: `exercise_package`.
- `crates/vibe-cli/tests/vibesdd_package/projection.rs`: `project_skill`.
- `crates/vibe-agent-projection/src/pkgskill/projection/closure.rs`: `scan_unresolved` resolves file-relative or project-root candidates and ignores fences.
- `crates/vibe-cli/tests/cli_skill.rs`: `install_warns_once_about_an_unshipped_script_reference_and_reports_it_in_json`.
- `crates/vibe-core/src/manifest/document.rs`: `Manifest::read`, `Manifest.skills`.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILLS`, `spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-BOOT-SNIPPET`, `spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-NO-DUPLICATION`, `spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-NO-VERDICT`, `spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-BOOTSTRAP`. Status: these five facts become impl/done in this entry, after all five skills, both docs and the bootstrap are present.

**Decisions already made.**
- Test file 0 lines at planning commit, PROP-091 33 lines unchanged in length. Target 170 changed lines. No src, Cargo, prod unwrap/expect, new public library API or error code. First item `specmark::scope!` bound to VIBESDD-SKILLS, test carries all five `#[specmark::spec(verifies = URI)]` edges. Cargo fmt, clippy -D warnings, 600-line src limit and public doctests unchanged; lead regenerates specmap.json.
- Test exact counts only for this flow, not all packages/skills in the workspace. Physical files and an actual projection must both exist: empty selection and an unshipped referenced file cannot satisfy closure. No test reruns an old filtered test.

**Tests and steps.**
1. Create `installed_router_is_closed` in the named integration test target. Import both prerequisite helpers with `#[path = "vibesdd_package/support.rs"] mod support;` and `#[path = "vibesdd_package/projection.rs"] mod projection;`. Call `exercise_package()` retaining tempdir, scratch user and project: validated manifest, raw boot size, `spec fmt --check`, pinned add preview/fold and `vibe check` all pass on the delivered flow. Read actual installed manifest and the source it names. Check all five axis sentences, zero-bypass and the exact MCP names `change_review`, `coverage_query`, `process_status`, `where_context` appear in the router. Assert the real snippet appears in the consumer's generated boot (search the installed lane/index resolution for its distinctive text `Pin ops; never fold stale.` rather than requiring identical XML formatting). Extract the literal guide path from the installed router; require it equals `vibevm/vibespecs/flows/vibesdd/AUTHORING-GUIDE.xml`, resolve it beneath that installed slot (no root fallback), parse it and require title `VibeSDD authoring guide`. Require the actual guide teaches creating a separate domain document via `vibe spec new`; the projected change/adopt recipes teach pinned operations and separate-domain creation. Resolve all five router skill names against the manifest and step 2 projections; require no guidance/comments in the title-only bootstrap. CORE-5 and CORE-6 separately exercise scanner isolation and collisions.
2. Assert manifest `skills` names in the exact order below; their paths equal `vibevm/vibespecs/skills/` plus name and each description is nonempty. For each pair, call `project_skill(&root,&user,name,reference)`. Assert parsed frontmatter name matches the row, the body links its listed reference, and all actual relative Markdown links in the projected tree normalize inside that same skill's `references/`. Verify source and projected bytes match, including nonempty recipe files. Negative control in an independent scratch package: copy the complete canonical flow package tree under a fresh directory with no consumer fallback files; remove `vibevm/vibespecs/skills/vibesdd-build/references/evidence.md` there. Run the package-role CLI `--json skill install --agent claude --scope project --dry-run --skill vibesdd-build --path COPY` without patching the manifest. Expect an unresolved row `{ "skill":"vibesdd-build", "file":"SKILL.md", "reference":"references/evidence.md" }`, not an empty success report. No installed slot or tracked source is mutated.
```text
vibesdd-change start.md
vibesdd-build evidence.md
vibesdd-review-fold reconcile.md
vibesdd-inspect report.md
vibesdd-adopt track-l.md
```
3. Enumerate the authored package by relative regular-file path and require equality to the manifest, boot source, bootstrap source, process file, PROTOCOL.xml, AUTHORING-GUIDE.xml, package-root examples/sample.xml, and the five SKILL.md/reference pairs from step 2; reject package Rust, scripts, checks or other product artifacts. Assert exact manifest top-level table set `package,compatibility,requires,recommends,boot_snippet,bootstrap,process,skill`. Confirm projected skill bodies and their recipes preserve the stage-specific report boundaries of PROP-091; reject affirmative phrases `ready to merge`, `change verified` and `change accepted` in affirmative instructions, without banning kernel state names or negative guidance. A text filter alone is not semantic proof: review the small enumerated authored surface against the two scope facts before changing their status.
4. Change only `status="spec/done"` to `status="impl/done"` on the five fact opening tags listed above in `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml`. Leave all normative text intact. After these promotions verify the 15 named PROP-091 facts each have `impl/done` and the non-fact introduction retains `Each fact carries its own implementation status.` rather than the obsolete all-unimplemented sentence.

**Not in this entry.** No new projection behavior, workflow interpreter, tracker of acceptance, duplicated starter, additional skills, or host boot edits.

Entries that write `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml` run one after another.
