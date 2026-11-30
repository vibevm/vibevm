# POLY-COEXIST-NEIGHBOUR-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe check` reports one Warning from the cell `redirect_block` for every known neighbour marker pair (`<!-- SPECKIT START -->` with `<!-- SPECKIT END -->`, `<!-- OPENSPEC:START -->` with `<!-- OPENSPEC:END -->`) that is unpaired in an existing `CLAUDE.md`, `AGENTS.md` or `GEMINI.md` at the project root, naming the marker and the number of its first marker line, with or without a compiled lane and whatever the state of the `<vibevm>` block.

**Write.** `crates/vibe-check/src/checks/redirect_block.rs`, `crates/vibe-check/src/checks/redirect_block/neighbours.rs` (new), `vibevm/vibespecs/common/PROP-085-guest-coexistence.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-check --lib redirect_block::neighbours::`

**Depends on.** none

**Read first.**
- `crates/vibe-check/src/checks/redirect_block.rs`: `RedirectBlockCheck::run` (the statement `let content = match fs::read_to_string(&path) { … };`, then `malformed_vibevm_block` whose finding is followed by `continue`), `INSTRUCTION_FILES`, and the child-module declaration `#[path = "redirect_block/discoverable.rs"] mod discoverable;`.
- `crates/vibe-check/src/checks/redirect_block/discoverable.rs`: the pattern of a child module of this cell (`specmark::scope!` first, `use crate::…`, its own `#[cfg(test)] mod tests` using `crate::test_support`).
- `crates/vibe-check/src/checks/boot_directory/tracked_prompt.rs`: `report.push(crate::Finding { … fix: Some(…) })`. The helpers `report.err` and `report.warn` always set `fix: None`, so a finding with a fix is pushed whole.
- `crates/vibe-check/src/lib.rs`: `Finding` (fields `check`, `severity`, `path`, `line`, `column`, `field`, `package`, `message`, `why`, `fix`), `Severity`, `check_project`.
- `crates/vibe-check/src/test_support.rs`: `opts()`, `write_minimal_project(root)`.
- `vibevm/vibespecs/common/PROP-085-guest-coexistence.xml`: the section `<neighbours>` (the four facts this entry turns to `impl/done`).

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-085#KNOWN-NEIGHBOUR-MARKERS`, `spec://org.vibevm.core/vibevm/common/PROP-085#NEIGHBOUR-MATCHING-RULE`, `spec://org.vibevm.core/vibevm/common/PROP-085#NEIGHBOUR-UNPAIRED-CONDITION`, `spec://org.vibevm.core/vibevm/common/PROP-085#NEIGHBOUR-UNPAIRED-FINDING`. Status: KNOWN-NEIGHBOUR-MARKERS, NEIGHBOUR-MATCHING-RULE, NEIGHBOUR-UNPAIRED-CONDITION and NEIGHBOUR-UNPAIRED-FINDING become impl/done in this entry (step 4). NEIGHBOUR-MARKERS-ARE-NEVER-EDITED is about the block writer in `vibe-workspace` and keeps its status.

**Decisions already made.**
- The check before and after the work: Today no test path contains `redirect_block::neighbours::`, so the wrapper reports "no test ran" and exits 1. After the work six tests run and pass.
- The rule, restated from PROP-085 so nothing else needs to be read. The known neighbours are a closed list of two pairs, kept as data in the cell: Spec Kit, opening `<!-- SPECKIT START -->`, closing `<!-- SPECKIT END -->`; OpenSpec, opening `<!-- OPENSPEC:START -->`, closing `<!-- OPENSPEC:END -->`. They are checked in that order, so for one file the Spec Kit warning comes before the OpenSpec warning.
- A marker line is a line of `content.lines()` whose `trim()`med text equals the marker text exactly. The comparison is case-sensitive. A marker inside a longer line is not a marker line. A fenced code block is not treated specially. Lines are numbered from 1.
- For one pair and one file: count the opening and the closing marker lines. The pair is in order when both counts are 0, or when both are 1 and the opening line number is smaller than the closing one. Every other case is unpaired and gives one finding.
- The finding: `check: CheckId::RedirectBlock`, `severity: Severity::Warning`, `path: Some(PathBuf::from(name))`, `line`: the number of the first marker line of `{marker}`, `column: None`, `field: None`, `package: None`, `why: None`, `fix: Some("restore the missing marker or remove the remaining one".to_owned())`. `{marker}` is the closing marker when the file has more closing lines than opening lines, and the opening marker in every other case. The message, with `{name}` the file name and `{marker}` the marker text:
  ```
  `{name}` holds an unpaired `{marker}` of another tool; that tool may overwrite text outside its block on its next update
  ```
  For the PROP's own example (`AGENTS.md`, `<!-- SPECKIT END -->` on line 40, no start marker) the message is:
  ```
  `AGENTS.md` holds an unpaired `<!-- SPECKIT END -->` of another tool; that tool may overwrite text outside its block on its next update
  ```
- The finding depends neither on a compiled lane nor on vibe's own block. So the neighbour findings of a file are pushed right after the file is read, before the `<vibevm>` check, whose malformed branch `continue`s the loop. An absent or unreadable file gives nothing (the existing `continue` before it).
- vibe only reads a neighbour's markers; this entry writes no file of the project.
- New code lives in the new child module `crates/vibe-check/src/checks/redirect_block/neighbours.rs`, declared from `redirect_block.rs` with `#[path = …]` exactly like `discoverable`. File budget (`max_file_lines = 600`, counted on every file under `src/`): `redirect_block.rs` has 444 lines at the planning commit and grows by about 6; `neighbours.rs` ends near 220 lines.
- Both insertion points in `redirect_block.rs` are anchored on lines POLY-COEXIST-LOST-BLOCK-1 does not change, so this entry applies the same way before or after that entry.
- Gates the focused check does not run. `vibe-check` is in `gated` of `conform.toml`: no `unwrap` or `expect` in production code (the test module may unwrap); the new file's first item is `specmark::scope!`; the functions carry `#[spec(implements = …)]`. They are `pub(super)` or private and not in `src/lib.rs`, so no doctest is required. The message is a check finding, not a thiserror message, so the `violates REQ` form does not apply. Clippy runs with `-D warnings` on all targets; `cargo fmt --all --check` runs in self-check. Self-check also runs `vibe check --path .` on this repository; its harness files hold no neighbour marker. `specmap.json` is regenerated by the lead on the main tree, never by the executor.
- No existing test changes: no fixture of the crate writes a neighbour marker.

**Tests and steps.**
1. Create `crates/vibe-check/src/checks/redirect_block/neighbours.rs` beginning with exactly this text:
```rust
//! Another tool's block markers in a harness file (PROP-085 §3).
//!
//! Out of line from [`super`] along its own seam: the parent cell judges
//! vibe's own `<vibevm>` markers, while this half reads the markers of a
//! neighbour tool, which vibe never writes, and warns before that tool acts
//! on a broken pair.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-085#NEIGHBOUR-UNPAIRED-FINDING");

use std::path::PathBuf;

use specmark::spec;

use crate::{CheckId, CheckReport, Finding, Severity};

/// The known neighbours, opening marker first: Spec Kit, then OpenSpec. The
/// list is closed; a pair joins it only by an amendment of PROP-085
/// `#KNOWN-NEIGHBOUR-MARKERS`.
const NEIGHBOUR_MARKERS: [(&str, &str); 2] = [
    ("<!-- SPECKIT START -->", "<!-- SPECKIT END -->"),
    ("<!-- OPENSPEC:START -->", "<!-- OPENSPEC:END -->"),
];

/// Report every known pair that is unpaired in the instruction file `name`.
/// A pair is in order when both counts are 0, or both are 1 and the opening
/// line comes first; every other case is one Warning at the first line of
/// the marker it names.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-085#KNOWN-NEIGHBOUR-MARKERS")]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-085#NEIGHBOUR-UNPAIRED-CONDITION")]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-085#NEIGHBOUR-UNPAIRED-FINDING")]
pub(super) fn report_unpaired_neighbours(name: &str, content: &str, report: &mut CheckReport) {
    for (opening, closing) in NEIGHBOUR_MARKERS {
        let opens = marker_lines(content, opening);
        let closes = marker_lines(content, closing);
        let in_order = match (opens.as_slice(), closes.as_slice()) {
            ([], []) => true,
            ([open], [close]) => open < close,
            _ => false,
        };
        if in_order {
            continue;
        }
        let (marker, lines) = if closes.len() > opens.len() {
            (closing, &closes)
        } else {
            (opening, &opens)
        };
        report.push(Finding {
            check: CheckId::RedirectBlock,
            severity: Severity::Warning,
            path: Some(PathBuf::from(name)),
            line: lines.first().copied(),
            column: None,
            field: None,
            package: None,
            message: format!(
                "`{name}` holds an unpaired `{marker}` of another tool; that tool may \
                 overwrite text outside its block on its next update"
            ),
            why: None,
            fix: Some("restore the missing marker or remove the remaining one".to_owned()),
        });
    }
}

/// The 1-based numbers of the lines of `content` whose trimmed text equals
/// `marker` exactly. A marker inside a longer line is not a marker line, and
/// a fenced code block is not treated specially: the line rule `locate_block`
/// applies to vibe's own markers.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-085#NEIGHBOUR-MATCHING-RULE")]
fn marker_lines(content: &str, marker: &str) -> Vec<usize> {
    content
        .lines()
        .enumerate()
        .filter(|(_, line)| line.trim() == marker)
        .map(|(index, _)| index + 1)
        .collect()
}
```
2. Edit `crates/vibe-check/src/checks/redirect_block.rs` in two places. (a) Directly after the line `use discoverable::report_discoverable_blocks;` insert:
```rust

/// Another tool's block markers, read and never written (PROP-085 §3).
#[path = "redirect_block/neighbours.rs"]
mod neighbours;
```
   (b) In `RedirectBlockCheck::run`, the statement `let content = match fs::read_to_string(&path) {` ends with the line `            };` right after the line `                Err(_) => continue, // an absent file is fine — `vibe` creates it`. Directly after that `            };` line insert the line `            neighbours::report_unpaired_neighbours(name, &content, report);`. It stands before the `if let Some(reason) = malformed_vibevm_block(&content) {` line.
3. Append this test module to the end of `neighbours.rs` (the tilde lines in the fourth test are a fenced block of the fixture, on purpose):
```rust

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use tempfile::{TempDir, tempdir};

    use crate::test_support::{opts, write_minimal_project};
    use crate::{CheckId, Finding, Severity, check_project};

    /// Every finding of the `redirect_block` cell for the project at `root`.
    fn redirect_findings(root: &Path) -> Vec<Finding> {
        check_project(root, &opts())
            .findings
            .into_iter()
            .filter(|finding| finding.check == CheckId::RedirectBlock)
            .collect()
    }

    /// The Warnings among [`redirect_findings`].
    fn neighbour_warnings(root: &Path) -> Vec<Finding> {
        redirect_findings(root)
            .into_iter()
            .filter(|finding| finding.severity == Severity::Warning)
            .collect()
    }

    /// A minimal clean project whose instruction file `name` holds `content`.
    fn project_with(name: &str, content: &str) -> TempDir {
        let project = tempdir().unwrap();
        write_minimal_project(project.path());
        fs::write(project.path().join(name), content).unwrap();
        project
    }

    #[test]
    #[specmark::verifies(
        "spec://org.vibevm.core/vibevm/common/PROP-085#NEIGHBOUR-UNPAIRED-FINDING"
    )]
    fn an_end_marker_without_its_start_is_a_warning_at_its_line() {
        // The example of PROP-085 §3: the end marker on line 40, no start marker.
        let mut content = "Hand-written line.\n".repeat(39);
        content.push_str("<!-- SPECKIT END -->\n");
        let project = project_with("AGENTS.md", &content);

        let found = neighbour_warnings(project.path());
        assert_eq!(found.len(), 1, "got: {found:?}");
        assert_eq!(found[0].path, Some(PathBuf::from("AGENTS.md")));
        assert_eq!(found[0].line, Some(40));
        assert_eq!(
            found[0].message,
            "`AGENTS.md` holds an unpaired `<!-- SPECKIT END -->` of another tool; that tool may overwrite text outside its block on its next update"
        );
        assert_eq!(
            found[0].fix.as_deref(),
            Some("restore the missing marker or remove the remaining one")
        );
    }

    #[test]
    #[specmark::verifies(
        "spec://org.vibevm.core/vibevm/common/PROP-085#NEIGHBOUR-UNPAIRED-FINDING"
    )]
    fn a_start_marker_without_its_end_names_the_start() {
        let project = project_with(
            "CLAUDE.md",
            "# Mine\n\n<vibevm>\nrouter\n</vibevm>\n\n<!-- OPENSPEC:START -->\nold instructions\n",
        );

        let found = neighbour_warnings(project.path());
        assert_eq!(found.len(), 1, "got: {found:?}");
        assert_eq!(found[0].path, Some(PathBuf::from("CLAUDE.md")));
        assert_eq!(found[0].line, Some(7));
        assert_eq!(
            found[0].message,
            "`CLAUDE.md` holds an unpaired `<!-- OPENSPEC:START -->` of another tool; that tool may overwrite text outside its block on its next update"
        );
    }

    #[test]
    #[specmark::verifies(
        "spec://org.vibevm.core/vibevm/common/PROP-085#NEIGHBOUR-UNPAIRED-CONDITION"
    )]
    fn a_pair_in_order_is_silent_and_a_reversed_pair_is_not() {
        let project = project_with(
            "GEMINI.md",
            "<!-- SPECKIT START -->\nplan\n<!-- SPECKIT END -->\n",
        );
        assert!(neighbour_warnings(project.path()).is_empty());

        fs::write(
            project.path().join("GEMINI.md"),
            "<!-- SPECKIT END -->\nplan\n<!-- SPECKIT START -->\n",
        )
        .unwrap();
        let found = neighbour_warnings(project.path());
        assert_eq!(found.len(), 1, "got: {found:?}");
        assert_eq!(found[0].line, Some(3));
        assert!(
            found[0].message.contains("unpaired `<!-- SPECKIT START -->`"),
            "{}",
            found[0].message
        );
    }

    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-085#NEIGHBOUR-MATCHING-RULE")]
    fn only_whole_trimmed_case_sensitive_lines_are_markers() {
        let project = project_with(
            "CLAUDE.md",
            "see <!-- SPECKIT END --> here\n<!-- speckit end -->\n",
        );
        assert!(neighbour_warnings(project.path()).is_empty());

        fs::write(
            project.path().join("CLAUDE.md"),
            "   <!-- SPECKIT END -->   \n~~~\n<!-- OPENSPEC:END -->\n~~~\n",
        )
        .unwrap();
        let found = neighbour_warnings(project.path());
        let lines: Vec<Option<usize>> = found.iter().map(|f| f.line).collect();
        assert_eq!(lines, vec![Some(1), Some(3)], "got: {found:?}");
        assert!(found[0].message.contains("`<!-- SPECKIT END -->`"));
        assert!(found[1].message.contains("`<!-- OPENSPEC:END -->`"));
    }

    #[test]
    #[specmark::verifies(
        "spec://org.vibevm.core/vibevm/common/PROP-085#NEIGHBOUR-UNPAIRED-CONDITION"
    )]
    fn extra_markers_name_the_side_that_has_more() {
        let project = project_with(
            "AGENTS.md",
            "<!-- SPECKIT START -->\nx\n<!-- SPECKIT START -->\n<!-- SPECKIT END -->\n",
        );
        fs::write(
            project.path().join("GEMINI.md"),
            "<!-- OPENSPEC:START -->\n<!-- OPENSPEC:END -->\n<!-- OPENSPEC:END -->\n",
        )
        .unwrap();

        let found = neighbour_warnings(project.path());
        assert_eq!(found.len(), 2, "got: {found:?}");
        assert_eq!(found[0].path, Some(PathBuf::from("AGENTS.md")));
        assert_eq!(found[0].line, Some(1));
        assert!(found[0].message.contains("`<!-- SPECKIT START -->`"));
        assert_eq!(found[1].path, Some(PathBuf::from("GEMINI.md")));
        assert_eq!(found[1].line, Some(2));
        assert!(found[1].message.contains("`<!-- OPENSPEC:END -->`"));
    }

    #[test]
    #[specmark::verifies(
        "spec://org.vibevm.core/vibevm/common/PROP-085#NEIGHBOUR-UNPAIRED-FINDING"
    )]
    fn a_malformed_vibevm_block_does_not_hide_a_neighbour_warning() {
        let project = project_with(
            "CLAUDE.md",
            "<vibevm>\na\n</vibevm>\n<vibevm>\nb\n</vibevm>\n<!-- SPECKIT START -->\n",
        );

        let found = redirect_findings(project.path());
        assert_eq!(found.len(), 2, "got: {found:?}");
        assert_eq!(found[0].severity, Severity::Warning);
        assert_eq!(found[0].line, Some(7));
        assert_eq!(found[1].severity, Severity::Error);
        assert!(
            found[1].message.contains("has a malformed <vibevm> block"),
            "{}",
            found[1].message
        );
    }
}
```
4. In `vibevm/vibespecs/common/PROP-085-guest-coexistence.xml` make four replacements, each string occurs once: `<KNOWN-NEIGHBOUR-MARKERS fact="true" status="spec/done">` becomes `<KNOWN-NEIGHBOUR-MARKERS fact="true" status="impl/done">`; `<NEIGHBOUR-MATCHING-RULE fact="true" status="spec/done">` becomes `<NEIGHBOUR-MATCHING-RULE fact="true" status="impl/done">`; `<NEIGHBOUR-UNPAIRED-CONDITION fact="true" status="spec/done">` becomes `<NEIGHBOUR-UNPAIRED-CONDITION fact="true" status="impl/done">`; `<NEIGHBOUR-UNPAIRED-FINDING fact="true" status="spec/done">` becomes `<NEIGHBOUR-UNPAIRED-FINDING fact="true" status="impl/done">`. Change no other byte of the file.
5. Run the check `bash tools/cargo-test-ran.sh -p vibe-check --lib redirect_block::neighbours::`; it must report 6 passed tests.
6. Run `cargo test -p vibe-check` (every existing test of the crate, the oracle `check_cells_oracle` and the doctests stay green), `cargo fmt -p vibe-check` and `cargo clippy -p vibe-check --all-targets -- -D warnings`. Commit the two code files and the PROP together.

**Not in this entry.** Adding, moving, repairing or removing a neighbour's marker (vibe never does); a third neighbour pair; the lost `<vibevm>` block (POLY-COEXIST-LOST-BLOCK-1); any change to `locate_block` or the block writer in `vibe-workspace`; nested files or dependency copies (`discoverable.rs` stays as it is).

Entries that write `crates/vibe-check/src/checks/redirect_block.rs` or `vibevm/vibespecs/common/PROP-085-guest-coexistence.xml` run one after another.
