# POLY-COEXIST-LOST-BLOCK-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe check` reports one Error from the cell `redirect_block` for every existing `CLAUDE.md`, `AGENTS.md` or `GEMINI.md` at the project root that has no `<vibevm>` marker line while the boot directory holds exactly one of `STATIC.md` and `STATIC.xml`; the finding's message is "`CLAUDE.md` has no <vibevm> block although this project has a compiled boot lane; run `vibe reinstall`" (with the file's own name) and its fix is "run vibe reinstall".

**Write.** `crates/vibe-check/src/checks/redirect_block.rs`, `crates/vibe-check/src/checks/redirect_block/lost_block.rs` (new), `vibevm/vibespecs/common/PROP-085-guest-coexistence.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-check --lib redirect_block::lost_block::`

**Depends on.** none

**Read first.**
- `crates/vibe-check/src/checks/redirect_block.rs`: `RedirectBlockCheck::run` (the loop over `INSTRUCTION_FILES`, the `continue` on an absent file, `malformed_vibevm_block`, the call `report_codex_budget(name, &content, limit, report);`), and the child-module declaration `#[path = "redirect_block/discoverable.rs"] mod discoverable;`.
- `crates/vibe-check/src/checks/redirect_block/discoverable.rs`: the pattern of a child module of this cell (`specmark::scope!` first, `use crate::{CheckId, CheckReport};`, its own `#[cfg(test)] mod tests` using `crate::test_support`).
- `crates/vibe-check/src/checks/boot_directory/tracked_prompt.rs`: `report.push(crate::Finding { … fix: Some(…) })`. The helpers `report.err` and `report.warn` always set `fix: None`, so a finding with a fix is pushed whole.
- `crates/vibe-check/src/lib.rs`: `Finding` (fields `check`, `severity`, `path`, `line`, `column`, `field`, `package`, `message`, `why`, `fix`), `Severity`, `check_project`.
- `crates/vibe-check/src/test_support.rs`: `opts()`, `write_minimal_project(root)`.
- `crates/vibe-workspace/src/boot_artifacts/format.rs`: `resolve_static_path(root: &Path) -> Result<Option<PathBuf>, WorkspaceError>`, `STATIC_FILE` (`"STATIC.md"`), `STATIC_XML_FILE` (`"STATIC.xml"`); all three are re-exported as `vibe_workspace::boot_artifacts::…`.
- `vibevm/vibespecs/common/PROP-085-guest-coexistence.xml`: the section `<lost-block>` (the four facts this entry turns to `impl/done`).

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-085#LOST-BLOCK-CONDITION`, `spec://org.vibevm.core/vibevm/common/PROP-085#COMPILED-LANE-TEST`, `spec://org.vibevm.core/vibevm/common/PROP-085#LOST-BLOCK-FINDING`, `spec://org.vibevm.core/vibevm/common/PROP-085#LOST-BLOCK-NOT-REPORTED-WITHOUT-A-LANE`. Status: LOST-BLOCK-CONDITION, COMPILED-LANE-TEST, LOST-BLOCK-FINDING and LOST-BLOCK-NOT-REPORTED-WITHOUT-A-LANE become impl/done in this entry (step 4).

**Decisions already made.**
- The check before and after the work: Today no test path contains `redirect_block::lost_block::`, so the wrapper reports "no test ran" and exits 1. After the work four tests run and pass.
- The rule, restated from PROP-085 so nothing else needs to be read. A harness file is one of `CLAUDE.md`, `AGENTS.md`, `GEMINI.md` in the project root (the cell's existing `INSTRUCTION_FILES`). Its managed block is lost when all three hold: the file exists and `fs::read_to_string` succeeds (the existing `match` in `run`); no line of the file, after `trim()`, equals `<vibevm>` or `</vibevm>`; the project has a compiled static lane. A file with at least one marker line is never lost: it is well formed, or it is malformed and the existing code already reports it and `continue`s.
- Compiled static lane: `vibe_workspace::boot_artifacts::resolve_static_path(project_root)` returns `Ok(Some(_))` (exactly one of `STATIC.md`, `STATIC.xml` in the boot directory). `Ok(None)` means no lane. `Err(_)` means both files exist; the cell `boot_directory` already reports that, so this entry reports nothing then. The resolver is called once per run, before the loop over the files, never once per file.
- An absent harness file produces no finding (the existing `continue` stays). Without a compiled lane a file without markers produces no finding, exactly as today.
- The finding: `check: CheckId::RedirectBlock`, `severity: Severity::Error`, `path: Some(PathBuf::from(name))`, `line: None`, `column: None`, `field: None`, `package: None`, `why: None`, `fix: Some("run vibe reinstall".to_owned())`, and the message, with `CLAUDE.md` replaced by the file's name:
  ```
  `CLAUDE.md` has no <vibevm> block although this project has a compiled boot lane; run `vibe reinstall`
  ```
- Placement: the new finding is pushed directly before the existing `report_codex_budget` call for the same file, so every other finding of the cell for that file is unchanged and keeps its order.
- `vibe-check` already depends on `vibe-workspace` (`Cargo.toml` comment "The slot record's one reader"), and `redirect_block.rs` already calls `vibe_workspace::boot_artifacts::CodexBudget`; `Cargo.toml` does not change.
- New code lives in the new child module `crates/vibe-check/src/checks/redirect_block/lost_block.rs`, declared from `redirect_block.rs` with `#[path = …]` exactly like `discoverable`. File budget (`max_file_lines = 600`, counted on every file under `src/`): `redirect_block.rs` has 444 lines at the planning commit and grows by about 8; `lost_block.rs` ends near 160 lines.
- Gates the focused check does not run. `vibe-check` is in `gated` of `conform.toml`: no `unwrap` or `expect` in production code (the test module may unwrap); the new file's first item is `specmark::scope!`; the two new functions carry `#[spec(implements = …)]`. The functions are `pub(super)`, not `pub`, and not in `src/lib.rs`, so no doctest is required. The message is a check finding, not a thiserror message, so the `violates REQ` form does not apply. Clippy runs with `-D warnings` on all targets; `cargo fmt --all --check` runs in self-check. Self-check also runs `vibe check --path .` on this repository; its three harness files each hold one `<vibevm>` pair, so the new Error does not fire there. `specmap.json` is regenerated by the lead on the main tree, never by the executor.
- No existing test changes. The tests of `redirect_block.rs`, `discoverable.rs` and `crates/vibe-check/tests/check_cells_oracle.rs` write no static lane, or write harness files that hold a block, so none of them sees the new Error.

**Tests and steps.**
1. Create `crates/vibe-check/src/checks/redirect_block/lost_block.rs` beginning with exactly this text:
```rust
//! A managed block that should be there and is gone (PROP-085 §2).
//!
//! Out of line from [`super`] along its own seam: the parent cell judges the
//! marker lines a file holds, while this half asks whether the project owes
//! the file a block at all. That is a question about the boot directory, and
//! it is answered by the generator's own resolver rather than by a second
//! copy of its rule.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-085#LOST-BLOCK-FINDING");

use std::path::{Path, PathBuf};

use specmark::spec;

use crate::{CheckId, CheckReport, Finding, Severity};

/// Whether the project has a compiled static lane: exactly one of
/// `STATIC.md` and `STATIC.xml` in the boot directory. Both present is the
/// `boot_directory` cell's finding, so it counts as no lane here.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-085#COMPILED-LANE-TEST")]
pub(super) fn has_compiled_lane(project_root: &Path) -> bool {
    matches!(
        vibe_workspace::boot_artifacts::resolve_static_path(project_root),
        Ok(Some(_))
    )
}

/// Report the instruction file `name` when it has no `<vibevm>` marker line
/// although the project has a compiled lane. A file with any marker line is
/// well formed or malformed, never lost; without a lane nothing is reported.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-085#LOST-BLOCK-CONDITION")]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-085#LOST-BLOCK-FINDING")]
#[spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-085#LOST-BLOCK-NOT-REPORTED-WITHOUT-A-LANE"
)]
pub(super) fn report_lost_block(
    name: &str,
    content: &str,
    compiled_lane: bool,
    report: &mut CheckReport,
) {
    if !compiled_lane || has_marker_line(content) {
        return;
    }
    report.push(Finding {
        check: CheckId::RedirectBlock,
        severity: Severity::Error,
        path: Some(PathBuf::from(name)),
        line: None,
        column: None,
        field: None,
        package: None,
        message: format!(
            "`{name}` has no <vibevm> block although this project has a compiled boot \
             lane; run `vibe reinstall`"
        ),
        why: None,
        fix: Some("run vibe reinstall".to_owned()),
    });
}

/// Whether any line of `content`, trimmed, is a `<vibevm>` or `</vibevm>`
/// marker: the line rule of `locate_block` (PROP-012 §2.2).
fn has_marker_line(content: &str) -> bool {
    content
        .lines()
        .any(|line| matches!(line.trim(), "<vibevm>" | "</vibevm>"))
}
```
2. Edit `crates/vibe-check/src/checks/redirect_block.rs` in three places. (a) Directly after the line `use discoverable::report_discoverable_blocks;` insert:
```rust

/// The block that should be there and is gone (PROP-085 §2): out of line
/// because it asks the boot directory, not the file, whether a block is owed.
#[path = "redirect_block/lost_block.rs"]
mod lost_block;
```
   (b) In `RedirectBlockCheck::run`, directly after the line `        report_raised_limit(limit, report);` insert the line `        let compiled_lane = lost_block::has_compiled_lane(project_root);`. (c) Directly before the line `            report_codex_budget(name, &content, limit, report);` insert the line `            lost_block::report_lost_block(name, &content, compiled_lane, report);`.
3. Append this test module to the end of `lost_block.rs`:
```rust

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use tempfile::tempdir;
    use vibe_workspace::boot_artifacts::{STATIC_FILE, STATIC_XML_FILE};

    use crate::test_support::{opts, write_minimal_project};
    use crate::{CheckId, Finding, Severity, check_project};

    const HAND_WRITTEN: &str = "# My notes\n\nOnly hand-written text.\n";

    /// Every finding of the `redirect_block` cell for the project at `root`.
    fn redirect_findings(root: &Path) -> Vec<Finding> {
        check_project(root, &opts())
            .findings
            .into_iter()
            .filter(|finding| finding.check == CheckId::RedirectBlock)
            .collect()
    }

    /// Write the generated static-lane file `name` into the boot directory.
    fn write_static(root: &Path, name: &str) {
        let boot = root.join(vibe_core::layout::current_boot_dir());
        fs::create_dir_all(&boot).unwrap();
        fs::write(boot.join(name), "# compiled lane\n").unwrap();
    }

    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-085#LOST-BLOCK-FINDING")]
    fn a_file_without_markers_under_a_compiled_lane_is_an_error() {
        let project = tempdir().unwrap();
        write_minimal_project(project.path());
        write_static(project.path(), STATIC_FILE);
        fs::write(project.path().join("CLAUDE.md"), HAND_WRITTEN).unwrap();

        let found = redirect_findings(project.path());
        assert_eq!(found.len(), 1, "got: {found:?}");
        assert_eq!(found[0].severity, Severity::Error);
        assert_eq!(found[0].path, Some(PathBuf::from("CLAUDE.md")));
        assert_eq!(found[0].line, None);
        assert_eq!(
            found[0].message,
            "`CLAUDE.md` has no <vibevm> block although this project has a compiled boot lane; run `vibe reinstall`"
        );
        assert_eq!(found[0].fix.as_deref(), Some("run vibe reinstall"));
    }

    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-085#LOST-BLOCK-CONDITION")]
    fn every_lost_file_is_reported_and_an_absent_file_is_not() {
        let project = tempdir().unwrap();
        write_minimal_project(project.path());
        write_static(project.path(), STATIC_XML_FILE);
        fs::write(project.path().join("AGENTS.md"), HAND_WRITTEN).unwrap();
        fs::write(project.path().join("GEMINI.md"), HAND_WRITTEN).unwrap();

        let found = redirect_findings(project.path());
        let paths: Vec<Option<PathBuf>> = found.iter().map(|f| f.path.clone()).collect();
        assert_eq!(
            paths,
            vec![
                Some(PathBuf::from("AGENTS.md")),
                Some(PathBuf::from("GEMINI.md"))
            ],
            "got: {found:?}"
        );
        assert!(found.iter().all(|f| f.severity == Severity::Error));
    }

    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-085#LOST-BLOCK-CONDITION")]
    fn a_file_with_a_marker_line_is_never_lost() {
        let project = tempdir().unwrap();
        write_minimal_project(project.path());
        write_static(project.path(), STATIC_FILE);
        fs::write(
            project.path().join("CLAUDE.md"),
            "# Mine\n\n<vibevm>\nrouter\n</vibevm>\n",
        )
        .unwrap();
        fs::write(project.path().join("AGENTS.md"), "<vibevm>\nno closer\n").unwrap();

        let found = redirect_findings(project.path());
        assert_eq!(found.len(), 1, "got: {found:?}");
        assert_eq!(found[0].path, Some(PathBuf::from("AGENTS.md")));
        assert!(
            found[0].message.contains("has a malformed <vibevm> block"),
            "{}",
            found[0].message
        );
    }

    #[test]
    #[specmark::verifies(
        "spec://org.vibevm.core/vibevm/common/PROP-085#LOST-BLOCK-NOT-REPORTED-WITHOUT-A-LANE"
    )]
    fn no_compiled_lane_means_no_lost_block_finding() {
        let project = tempdir().unwrap();
        write_minimal_project(project.path());
        fs::write(project.path().join("CLAUDE.md"), HAND_WRITTEN).unwrap();
        assert!(redirect_findings(project.path()).is_empty());

        // Both lane files is the boot_directory cell's finding, not this one.
        write_static(project.path(), STATIC_FILE);
        write_static(project.path(), STATIC_XML_FILE);
        assert!(redirect_findings(project.path()).is_empty());
    }
}
```
4. In `vibevm/vibespecs/common/PROP-085-guest-coexistence.xml` make four replacements, each string occurs once: `<LOST-BLOCK-CONDITION fact="true" status="spec/done">` becomes `<LOST-BLOCK-CONDITION fact="true" status="impl/done">`; `<COMPILED-LANE-TEST fact="true" status="spec/done">` becomes `<COMPILED-LANE-TEST fact="true" status="impl/done">`; `<LOST-BLOCK-FINDING fact="true" status="spec/done">` becomes `<LOST-BLOCK-FINDING fact="true" status="impl/done">`; `<LOST-BLOCK-NOT-REPORTED-WITHOUT-A-LANE fact="true" status="spec/done">` becomes `<LOST-BLOCK-NOT-REPORTED-WITHOUT-A-LANE fact="true" status="impl/done">`. Change no other byte of the file.
5. Run the check `bash tools/cargo-test-ran.sh -p vibe-check --lib redirect_block::lost_block::`; it must report 4 passed tests.
6. Run `cargo test -p vibe-check` (every existing test of the crate, the oracle `check_cells_oracle` and the doctests stay green), `cargo fmt -p vibe-check` and `cargo clippy -p vibe-check --all-targets -- -D warnings`. Commit the two code files and the PROP together.

**Not in this entry.** The neighbour markers of Spec Kit and OpenSpec (POLY-COEXIST-NEIGHBOUR-1); any change to `vibe reinstall`, `locate_block` or the block writer in `vibe-workspace`; lost blocks in nested files or dependency copies (`discoverable.rs` stays as it is); a second finding for the both-static-files state.

Entries that write `crates/vibe-check/src/checks/redirect_block.rs` or `vibevm/vibespecs/common/PROP-085-guest-coexistence.xml` run one after another.
