# POLY-COEXIST-VIBEDIR-2

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe check` has a new cell `vibe_directory` that, when `.vibe/skills/` is a directory with at least one entry, reports a Warning at the first root `.gitignore` line whose trimmed text is `/.vibe/` and, independently, a Warning at the first line of `.vibe/.gitignore` whose trimmed text is `*` when no line of that file is `!skills/`, each with the exact PROP-085 message.

**Write.** `crates/vibe-check/src/checks/vibe_directory.rs` (new), `crates/vibe-check/src/checks/mod.rs`, `crates/vibe-check/src/lib.rs`, `crates/vibe-check/src/lib_tests.rs`, `crates/vibe-check/tests/check_cells_oracle.rs`, `crates/vibe-check/tests/vibe_directory_cell.rs` (new), `vibevm/vibespecs/common/PROP-085-guest-coexistence.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-check --test vibe_directory_cell`

**Depends on.** none

**Read first.**
- `crates/vibe-check/src/checks/doc_media.rs`: a small cell to copy the shape from (`specmark::scope!`, `#[cell(seam = "Check", variant = …)] pub struct …Check;`, `impl Check` with `id` and `run`).
- `crates/vibe-check/src/checks/mod.rs`: the alphabetical `pub mod …;` and `pub use …::…Check;` lists.
- `crates/vibe-check/src/lib.rs`: `pub use checks::{…}`, `enum CheckId` (its last variant `SystemPrompt`), `CheckId::as_str`, `CheckId::all`, `all_checks` and its doctest line `/// assert_eq!(checks.len(), N);` (N is 24 at the planning commit and higher once another milestone has added a cell).
- `crates/vibe-check/src/report.rs`: `CheckReport::warn(check, path, line, msg)` (sets `fix: None`).
- `crates/vibe-check/src/lib_tests.rs`: `registration_matches_the_historical_dispatch_order`.
- `crates/vibe-check/tests/check_cells_oracle.rs`: the `use vibe_check::{…}` list, `each_cell_reports_its_own_check_id`, `all_checks_registers_every_cell_in_dispatch_order`.
- `vibevm/vibespecs/common/PROP-085-guest-coexistence.xml`: the section `<vibe-directory>` (the three facts this entry turns to `impl/done`).

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-085#EXISTING-PROJECT-IGNORED-SKILLS-FINDING`, `spec://org.vibevm.core/vibevm/common/PROP-085#EXISTING-PROJECT-INNER-GITIGNORE-FINDING`, `spec://org.vibevm.core/vibevm/common/PROP-085#INIT-NEVER-REWRITES-AN-EXISTING-GITIGNORE`. Status: EXISTING-PROJECT-IGNORED-SKILLS-FINDING, EXISTING-PROJECT-INNER-GITIGNORE-FINDING and INIT-NEVER-REWRITES-AN-EXISTING-GITIGNORE become impl/done in this entry (step 5). The first three sentences of INIT-NEVER-REWRITES-AN-EXISTING-GITIGNORE are true before this entry (`ensure_file` in `crates/vibe-cli/src/commands/init/helpers.rs` never overwrites a file, and the PROP-040 append is the only edit `vibe init` makes to an existing `.gitignore`); its last sentence, "A project created before this document learns about its patterns from `vibe check`", becomes true with this cell. The test of those first sentences belongs to POLY-COEXIST-VIBEDIR-1; this entry adds no test for them.

**Decisions already made.**
- The check before and after the work: Today `vibe-check` has no test target `vibe_directory_cell`, so cargo fails and the wrapper exits non-zero. After the work five tests run and pass.
- Why, from PROP-085: `.vibe/skills/` belongs to another coding agent, and Spec Kit and OpenSpec install that agent's skills there. A project made by an older `vibe init` ignores `/.vibe/` in the root `.gitignore` and `*` in `.vibe/.gitignore`, so git never sees those skills. `vibe init` never rewrites an existing ignore file, so this cell is how such a project learns it.
- Cell: file `crates/vibe-check/src/checks/vibe_directory.rs`, type `VibeDirectoryCheck` with `#[cell(seam = "Check", variant = "vibe-directory")]` (conform's `cell-name-is-computed` gives `VibeDirectoryCheck` from that variant), new variant `CheckId::VibeDirectory` with wire name `vibe_directory`.
- Both findings need `.vibe/skills/` to be a directory with at least one entry (`fs::read_dir` succeeds and yields one item). Absent or empty: the cell adds nothing.
- Finding one: the root `.gitignore` has a line whose `trim()`med text equals `/.vibe/`. Severity Warning, `path` `.gitignore`, `line` the number of the first such line counted from 1, message:
  ```
  `.vibe/skills/` holds another agent's skills but the root .gitignore ignores all of .vibe/; replace the line `/.vibe/` by `/.vibe/*` and `!/.vibe/skills/`
  ```
- Finding two: `.vibe/.gitignore` has a line whose trimmed text equals `*`, and no line whose trimmed text equals `!skills/`. Severity Warning, `path` `.vibe/.gitignore`, `line` the number of the first `*` line counted from 1, message:
  ```
  `.vibe/.gitignore` ignores `skills/`, which holds another agent's skills; add the lines `!skills/` and `!skills/**`
  ```
- The two findings are independent, finding one is pushed first, and neither has a `fix` (both go through `report.warn`). An absent or unreadable ignore file has no matching line. The cell reads files only; it never runs git and never writes.
- Registration is appended at the tail everywhere, never inserted: the new variant is the last variant of `CheckId`, its arm is the last arm of `as_str`, and it is the last element of `CheckId::all()`, of `all_checks()`, of the vector in `registration_matches_the_historical_dispatch_order`, and of both lists in `check_cells_oracle.rs` (finding order is observable output). At the planning commit the last element of each is `SystemPrompt`; another milestone's cell may have been appended since, and the new one still goes after whatever is last. The doctest line of `all_checks` holding `assert_eq!(checks.len(), N);` has its number raised by one, whatever it is when this entry starts (24 at the planning commit; POLY-MODEL, POLY-DIALECT and POLY-LINK raise it too). No step and no test of this entry writes a total number of cells; the new test asserts that the cell is present instead. Alphabetical lists (`checks/mod.rs`, the `pub use` lists) take the name in its sorted place.
- Hidden prerequisites the focused check does not run: the `all_checks` doctest (run by `cargo test -p vibe-check --doc`), `lib_tests.rs` and the oracle in `check_cells_oracle.rs` (conform's `cell-has-oracle` also wants the new cell referenced from an integration test of the crate; both test files do that). Nothing outside `vibe-check` matches exhaustively on `CheckId`; `crates/vibe-cli/src/commands/check.rs` only calls `check_project`.
- Self-check runs `vibe check --path .` on this repository; it has no `.vibe/skills/`, so the new cell stays silent there.
- Gates. `vibe-check` is in `gated` of `conform.toml`: no `unwrap` or `expect` in production code (the tests may unwrap); the new file starts with `specmark::scope!`; `run` carries `#[spec(implements = …)]`. The new public item `VibeDirectoryCheck` is declared outside `src/lib.rs` and is a struct, not a trait, so no doctest is required for it. File budget (`max_file_lines = 600`, files under `src/`): `lib.rs` has 522 lines and grows by about 8; `vibe_directory.rs` ends near 80 lines. Clippy runs with `-D warnings` on all targets; `cargo fmt --all --check` runs in self-check. `specmap.json` is regenerated by the lead on the main tree, never by the executor.

**Tests and steps.**
1. Create `crates/vibe-check/src/checks/vibe_directory.rs` with exactly this text:
```rust
//! The `.vibe/` directory and another agent's skills (PROP-085 §4).
//!
//! `.vibe/skills/` belongs to another coding agent, and Spec Kit and OpenSpec
//! install that agent's skills there. A project created before `vibe init`
//! stopped ignoring it still hides those skills from git, and nothing else
//! would tell its owner. This cell reads the two ignore files and the
//! directory; it never runs git and never writes.

specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-085#EXISTING-PROJECT-IGNORED-SKILLS-FINDING"
);

use std::fs;
use std::path::{Path, PathBuf};

use specmark::{cell, spec};

use crate::{Check, CheckId, CheckOptions, CheckReport};

/// The [`CheckId::VibeDirectory`] cell.
#[cell(seam = "Check", variant = "vibe-directory")]
pub struct VibeDirectoryCheck;

impl Check for VibeDirectoryCheck {
    fn id(&self) -> CheckId {
        CheckId::VibeDirectory
    }

    /// PROP-085 §4 — two independent warnings, both only when `.vibe/skills/`
    /// is a directory with at least one entry: the root `.gitignore` still has
    /// the line `/.vibe/`, and `.vibe/.gitignore` has `*` without `!skills/`.
    #[spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-085#EXISTING-PROJECT-IGNORED-SKILLS-FINDING"
    )]
    #[spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-085#EXISTING-PROJECT-INNER-GITIGNORE-FINDING"
    )]
    fn run(&self, project_root: &Path, _opts: &CheckOptions, report: &mut CheckReport) {
        if !has_entries(&project_root.join(".vibe").join("skills")) {
            return;
        }
        if let Some(line) = first_line_equal(&project_root.join(".gitignore"), "/.vibe/") {
            report.warn(
                CheckId::VibeDirectory,
                Some(PathBuf::from(".gitignore")),
                Some(line),
                "`.vibe/skills/` holds another agent's skills but the root .gitignore ignores \
                 all of .vibe/; replace the line `/.vibe/` by `/.vibe/*` and `!/.vibe/skills/`",
            );
        }
        let inner = project_root.join(".vibe").join(".gitignore");
        if let Some(line) = first_line_equal(&inner, "*")
            && first_line_equal(&inner, "!skills/").is_none()
        {
            report.warn(
                CheckId::VibeDirectory,
                Some(PathBuf::from(".vibe/.gitignore")),
                Some(line),
                "`.vibe/.gitignore` ignores `skills/`, which holds another agent's skills; add \
                 the lines `!skills/` and `!skills/**`",
            );
        }
    }
}

/// Whether `directory` is a directory with at least one entry.
fn has_entries(directory: &Path) -> bool {
    fs::read_dir(directory).is_ok_and(|mut entries| entries.next().is_some())
}

/// The 1-based number of the first line of the file at `path` whose trimmed
/// text equals `text`; `None` when the file is absent, unreadable or has no
/// such line.
fn first_line_equal(path: &Path, text: &str) -> Option<usize> {
    let content = fs::read_to_string(path).ok()?;
    content
        .lines()
        .position(|line| line.trim() == text)
        .map(|index| index + 1)
}
```
2. Register the cell. In `crates/vibe-check/src/checks/mod.rs` insert `pub mod vibe_directory;` between `pub mod template_render;` and `pub mod visibility_hygiene;`, and `pub use vibe_directory::VibeDirectoryCheck;` between `pub use template_render::TemplateRenderCheck;` and `pub use visibility_hygiene::VisibilityHygieneCheck;`. In `crates/vibe-check/src/lib.rs`: add `VibeDirectoryCheck` to the `pub use checks::{…}` list between `TemplateRenderCheck` and `VisibilityHygieneCheck`; append this last variant to `enum CheckId`:
```rust
    /// PROP-085 §4 — `.vibe/skills/` holds another coding agent's skills,
    /// and the root `.gitignore` or `.vibe/.gitignore` of an older project
    /// still hides it from git. Warning; reads files only, never runs git.
    VibeDirectory,
```
   append the last arm `CheckId::VibeDirectory => "vibe_directory",` to the `match` of `as_str`; append `CheckId::VibeDirectory,` as the last element of the slice in `CheckId::all`; append `Box::new(VibeDirectoryCheck),` as the last element of the `vec!` in `all_checks`; and in the `all_checks` doctest, in the line `/// assert_eq!(checks.len(), N);`, replace the number N that stands there by N + 1. Change no other line of that doctest.
3. Existing tests. In `crates/vibe-check/src/lib_tests.rs`, append `CheckId::VibeDirectory,` as the last element of the vector in `registration_matches_the_historical_dispatch_order`. In `crates/vibe-check/tests/check_cells_oracle.rs`: add `VibeDirectoryCheck` to the `use vibe_check::{…}` list between `TemplateRenderCheck` and `VisibilityHygieneCheck`; append `(Box::new(VibeDirectoryCheck), CheckId::VibeDirectory),` as the last element of `cells` in `each_cell_reports_its_own_check_id`; append `CheckId::VibeDirectory,` as the last element of the expected vector in `all_checks_registers_every_cell_in_dispatch_order`.
4. Create `crates/vibe-check/tests/vibe_directory_cell.rs` with exactly:
```rust
//! The `vibe_directory` cell (PROP-085 §4), driven through the `Check` seam
//! and through `check_project` against on-disk fixture trees.

specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-085#EXISTING-PROJECT-IGNORED-SKILLS-FINDING"
);

use std::fs;
use std::path::{Path, PathBuf};

use tempfile::{TempDir, tempdir};
use vibe_check::{
    Check, CheckId, CheckOptions, CheckReport, Finding, Severity, VibeDirectoryCheck,
    all_checks, check_project,
};

const ROOT_MESSAGE: &str = "`.vibe/skills/` holds another agent's skills but the root .gitignore ignores all of .vibe/; replace the line `/.vibe/` by `/.vibe/*` and `!/.vibe/skills/`";
const INNER_MESSAGE: &str = "`.vibe/.gitignore` ignores `skills/`, which holds another agent's skills; add the lines `!skills/` and `!skills/**`";

/// Write `text` to `relative` below `root`, creating parent directories.
fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// The findings of the cell alone, through the seam.
fn run(root: &Path) -> Vec<Finding> {
    let mut report = CheckReport::default();
    VibeDirectoryCheck.run(root, &CheckOptions::default(), &mut report);
    report.findings
}

/// A project as an older `vibe init` wrote it, plus one foreign skill.
fn old_project_with_a_skill() -> TempDir {
    let project = tempdir().unwrap();
    write(
        project.path(),
        ".gitignore",
        "# vibevm cache (per-project, should never be committed)\n/.vibe/\n",
    );
    write(project.path(), ".vibe/.gitignore", "*\n");
    write(project.path(), ".vibe/skills/speckit-plan/SKILL.md", "# plan\n");
    project
}

#[test]
#[specmark::verifies(
    "spec://org.vibevm.core/vibevm/common/PROP-085#EXISTING-PROJECT-IGNORED-SKILLS-FINDING"
)]
fn an_old_project_with_foreign_skills_gets_both_warnings() {
    let project = old_project_with_a_skill();
    let found = run(project.path());
    assert_eq!(found.len(), 2, "got: {found:?}");
    assert_eq!(found[0].check, CheckId::VibeDirectory);
    assert_eq!(found[0].severity, Severity::Warning);
    assert_eq!(found[0].path, Some(PathBuf::from(".gitignore")));
    assert_eq!(found[0].line, Some(2));
    assert_eq!(found[0].message, ROOT_MESSAGE);
    assert_eq!(found[1].check, CheckId::VibeDirectory);
    assert_eq!(found[1].severity, Severity::Warning);
    assert_eq!(found[1].path, Some(PathBuf::from(".vibe/.gitignore")));
    assert_eq!(found[1].line, Some(1));
    assert_eq!(found[1].message, INNER_MESSAGE);
}

#[test]
#[specmark::verifies(
    "spec://org.vibevm.core/vibevm/common/PROP-085#EXISTING-PROJECT-INNER-GITIGNORE-FINDING"
)]
fn the_two_warnings_are_independent() {
    // The root file is already fixed, the inner one is not.
    let project = old_project_with_a_skill();
    write(project.path(), ".gitignore", "/.vibe/*\n!/.vibe/skills/\n");
    let found = run(project.path());
    assert_eq!(found.len(), 1, "got: {found:?}");
    assert_eq!(found[0].path, Some(PathBuf::from(".vibe/.gitignore")));
    assert_eq!(found[0].message, INNER_MESSAGE);

    // The inner file is fixed; the root one still ignores .vibe/ on line 3.
    let project = old_project_with_a_skill();
    write(project.path(), ".gitignore", "# a\n# b\n  /.vibe/  \n");
    write(project.path(), ".vibe/.gitignore", "*\n!skills/\n!skills/**\n");
    let found = run(project.path());
    assert_eq!(found.len(), 1, "got: {found:?}");
    assert_eq!(found[0].path, Some(PathBuf::from(".gitignore")));
    assert_eq!(found[0].line, Some(3));
    assert_eq!(found[0].message, ROOT_MESSAGE);
}

#[test]
#[specmark::verifies(
    "spec://org.vibevm.core/vibevm/common/PROP-085#EXISTING-PROJECT-IGNORED-SKILLS-FINDING"
)]
fn new_patterns_or_no_skills_are_silent() {
    // The patterns vibe init writes since PROP-085.
    let project = old_project_with_a_skill();
    write(project.path(), ".gitignore", "/.vibe/*\n!/.vibe/skills/\n");
    write(project.path(), ".vibe/.gitignore", "*\n!skills/\n!skills/**\n");
    assert!(run(project.path()).is_empty());

    // The old patterns, but `.vibe/skills/` absent, then present and empty.
    let project = tempdir().unwrap();
    write(project.path(), ".gitignore", "/.vibe/\n");
    write(project.path(), ".vibe/.gitignore", "*\n");
    assert!(run(project.path()).is_empty());
    fs::create_dir_all(project.path().join(".vibe/skills")).unwrap();
    assert!(run(project.path()).is_empty());
}

#[test]
fn check_project_runs_the_cell() {
    let project = old_project_with_a_skill();
    let report = check_project(project.path(), &CheckOptions::default());
    let ours = report
        .findings
        .iter()
        .filter(|finding| finding.check == CheckId::VibeDirectory)
        .count();
    assert_eq!(ours, 2, "got: {:?}", report.findings);
}

/// The cell is present in both registries under its wire name. Other
/// milestones add cells too, so this asserts presence, never a total.
#[test]
#[specmark::verifies(
    "spec://org.vibevm.core/vibevm/common/PROP-085#EXISTING-PROJECT-IGNORED-SKILLS-FINDING"
)]
fn the_cell_is_registered_under_its_wire_name() {
    assert_eq!(CheckId::VibeDirectory.as_str(), "vibe_directory");
    assert_eq!(VibeDirectoryCheck.id(), CheckId::VibeDirectory);
    assert!(CheckId::all().contains(&CheckId::VibeDirectory));
    assert!(
        all_checks()
            .iter()
            .any(|check| check.id() == CheckId::VibeDirectory)
    );
}
```
5. In `vibevm/vibespecs/common/PROP-085-guest-coexistence.xml` make three replacements, each string occurs once: `<EXISTING-PROJECT-IGNORED-SKILLS-FINDING fact="true" status="spec/done">` becomes `<EXISTING-PROJECT-IGNORED-SKILLS-FINDING fact="true" status="impl/done">`; `<EXISTING-PROJECT-INNER-GITIGNORE-FINDING fact="true" status="spec/done">` becomes `<EXISTING-PROJECT-INNER-GITIGNORE-FINDING fact="true" status="impl/done">`; `<INIT-NEVER-REWRITES-AN-EXISTING-GITIGNORE fact="true" status="spec/done">` becomes `<INIT-NEVER-REWRITES-AN-EXISTING-GITIGNORE fact="true" status="impl/done">`. Change no other byte of the file.
6. Run the check `bash tools/cargo-test-ran.sh -p vibe-check --test vibe_directory_cell` (5 passed), then `cargo test -p vibe-check` (unit tests, `check_cells_oracle`, and the doctests including the raised `all_checks` count), `cargo fmt -p vibe-check` and `cargo clippy -p vibe-check --all-targets -- -D warnings`. Commit everything in the Write list together.

**Not in this entry.** Editing or migrating a project's `.gitignore` (the cell only reports); running git or asking git what it ignores; writing into `.vibe/skills/`; the `vibe init` templates (POLY-COEXIST-VIBEDIR-1); reordering any existing cell.

Entries that write `crates/vibe-check/src/lib.rs`, `crates/vibe-check/src/lib_tests.rs`, `crates/vibe-check/src/checks/mod.rs`, `crates/vibe-check/tests/check_cells_oracle.rs` or `vibevm/vibespecs/common/PROP-085-guest-coexistence.xml` run one after another, including the entries of POLY-MODEL, POLY-DIALECT and POLY-LINK that add a `vibe check` cell.
