# POLY-COEXIST-VIBEDIR-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe init` writes a new project's root `.gitignore` with the lines `/.vibe/*` and `!/.vibe/skills/` in place of `/.vibe/`, writes `.vibe/.gitignore` as the three lines `*`, `!skills/`, `!skills/**`, and leaves an existing `.gitignore` in either place untouched apart from the existing PROP-040 append of the two `*.local.toml` lines.

**Write.** `crates/vibe-cli/templates/root-gitignore`, `crates/vibe-cli/src/commands/init/helpers.rs`, `crates/vibe-cli/src/commands/init/mod.rs`, `crates/vibe-cli/tests/cli_init.rs`, `crates/vibe-cli/tests/cli_init/init_gitignore.rs` (new), `crates/vibe-cli/tests/cli_registry_types.rs`, `vibevm/vibespecs/common/PROP-085-guest-coexistence.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_init init_gitignore::`

**Depends on.** none

**Read first.**
- `crates/vibe-cli/templates/root-gitignore`: the whole file (22 lines); line 2 is `/.vibe/`, line 10 is the comment `# These are redundant while /.vibe/ stands above, but they survive a future edit`.
- `crates/vibe-cli/src/commands/init/mod.rs`: `create_project`, its steps "4. `.vibe/`" (the `ensure_file` call with the literal `"*\n"`) and "5. .gitignore at project root"; the function starts with `use helpers::*;`.
- `crates/vibe-cli/src/commands/init/helpers.rs`: `ROOT_GITIGNORE_TEMPLATE` (an `include_str!` of the template), `ensure_file` (writes only when the file is absent), `ensure_local_settings_gitignored` (the PROP-040 append).
- `crates/vibe-cli/tests/cli_init.rs`: the child-module declarations at the top (`#[path = "cli_init/init_root_roles.rs"] mod init_root_roles;`) and `mod common;`.
- `crates/vibe-cli/tests/cli_init/init_root_roles.rs`: the style of a child test module (`specmark::scope!` first, `use super::common::…`, `#[specmark::verifies(…)]` on tests).
- `crates/vibe-cli/tests/cli_registry_types.rs`: `fn install_resolves_through_the_project_local_override`, its last lines reading `.vibe/.gitignore`.
- `crates/vibe-test-support/src/lib.rs`: `UserScratch::new`, `UserScratch::init_project(dir)` (runs `vibe init --path <dir>` and asserts success).
- `vibevm/vibespecs/common/PROP-085-guest-coexistence.xml`: the section `<vibe-directory>` (the two facts this entry turns to `impl/done`, and INIT-NEVER-REWRITES-AN-EXISTING-GITIGNORE, which its third test verifies).

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-085#INIT-GITIGNORE-ROOT`, `spec://org.vibevm.core/vibevm/common/PROP-085#INIT-GITIGNORE-INNER`, `spec://org.vibevm.core/vibevm/common/PROP-085#INIT-NEVER-REWRITES-AN-EXISTING-GITIGNORE`. Status: INIT-GITIGNORE-ROOT and INIT-GITIGNORE-INNER become impl/done in this entry (step 5). INIT-NEVER-REWRITES-AN-EXISTING-GITIGNORE keeps `spec/done` here: its last sentence ("A project created before this document learns about its patterns from `vibe check`") becomes true only with the cell of POLY-COEXIST-VIBEDIR-2, which flips it. The third test of this entry verifies its other sentences.

**Decisions already made.**
- The check before and after the work: Today the test target `cli_init` has no module `init_gitignore`, so the filter matches nothing and the wrapper exits 1. After the work three tests run and pass.
- Why, from PROP-085: `.vibe/skills/` belongs to another coding agent (Spec Kit and OpenSpec install that agent's skills there); its content is authored project content and vibe must not hide it from version control. git lets a lower `.gitignore` override a higher one, and the `*` in `.vibe/.gitignore` matches at every depth, so both files need the exception.
- The template changes in exactly two lines. Line 2, which is exactly `/.vibe/`, becomes the two lines `/.vibe/*` and `!/.vibe/skills/`, in that order. The comment line `# These are redundant while /.vibe/ stands above, but they survive a future edit` becomes `# These are redundant while /.vibe/* stands above, but they survive a future edit`. No other line changes; the lines `/.vibe/settings.local.toml` and `/.vibe/*.local.toml` stay. The whole new file is in step 1.
- The `.vibe/.gitignore` body is the constant `VIBE_DIR_GITIGNORE` in `helpers.rs` beside `ROOT_GITIGNORE_TEMPLATE`, with exactly the bytes `"*\n!skills/\n!skills/**\n"`. `create_project` passes it to `ensure_file` in place of `"*\n"`.
- An existing file is never rewritten: `ensure_file` already skips a file that exists, and that stays. The only edit `vibe init` makes to an existing root `.gitignore` stays the PROP-040 append in `ensure_local_settings_gitignored` (when no line contains `settings.local.toml`). A project created earlier learns about its patterns from `vibe check` (POLY-COEXIST-VIBEDIR-2), not from `vibe init`.
- Spec edges sit on the data: `#[specmark::spec(implements = …INIT-GITIGNORE-ROOT)]` on `ROOT_GITIGNORE_TEMPLATE`, `#[specmark::spec(implements = …INIT-GITIGNORE-INNER)]` on `VIBE_DIR_GITIGNORE`. The attribute only prepends a doc line, so it works on a `const`. `create_project` gets no attribute (an own tag would replace its inherited module edge).
- One existing test asserts the old bytes and is updated, not weakened: `install_resolves_through_the_project_local_override` in `crates/vibe-cli/tests/cli_registry_types.rs` ends with `assert_eq!(ignore.trim(), "*");`, which becomes an exact comparison with the new three lines. Searched at the planning commit: no other test reads `.vibe/.gitignore` after `vibe init` or asserts the line `/.vibe/`; `cli_init.rs` and the golden `init-wizard.txt` only name the two files, and the `created` count (11) does not change.
- The tests run the real `vibe init` through `vibe_test_support::UserScratch`, never a bare command.
- Gates the focused check does not run. `vibe-cli` is in `gated` of `conform.toml` (no `unwrap` or `expect` in production code; this entry adds none); it is a bin crate, so it has no doctest gate. The file budget counts files under `src/`: `helpers.rs` has 449 lines and grows by 6, `mod.rs` has 398 and grows by 3. Clippy runs with `-D warnings` on all targets; `cargo fmt --all --check` runs in self-check. `specmap.json` is regenerated by the lead on the main tree, never by the executor.

**Tests and steps.**
1. Replace the whole content of `crates/vibe-cli/templates/root-gitignore` with exactly this text (it ends with one line feed after `.vscode/`):
```
# vibevm cache (per-project, should never be committed)
/.vibe/*
!/.vibe/skills/

# vibevm boot-artifact control files — the persistent `.vibe-boot-artifacts.lock`
# plus crash-retained journal/stage names, in the node root or boot directory.
# Generated engine state, never authored; STATIC/INDEX/redirects stay tracked.
**/.vibe-boot-*

# vibevm personal settings (L3 — never committed; PROP-040 §9 #gitignore-autogen).
# These are redundant while /.vibe/* stands above, but they survive a future edit
# that un-ignores .vibe/ so the shared L2 settings.toml can be committed — the
# IntelliJ workspace.xml "keeps popping up" pain, avoided by default rather
# than by operator discipline.
/.vibe/settings.local.toml
/.vibe/*.local.toml

# OS / editor noise
.DS_Store
Thumbs.db
desktop.ini
.idea/
.vscode/
```
2. In `crates/vibe-cli/src/commands/init/helpers.rs` replace the line
```rust
pub(super) const ROOT_GITIGNORE_TEMPLATE: &str = include_str!("../../../templates/root-gitignore");
```
   with
```rust
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-085#INIT-GITIGNORE-ROOT")]
pub(super) const ROOT_GITIGNORE_TEMPLATE: &str = include_str!("../../../templates/root-gitignore");

/// The whole `.vibe/.gitignore` of a new project: everything below `.vibe/`
/// stays out of git except `skills/`, which holds another coding agent's
/// skills, authored project content (PROP-085 `#SKILLS-DIRECTORY-IS-FOREIGN`).
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-085#INIT-GITIGNORE-INNER")]
pub(super) const VIBE_DIR_GITIGNORE: &str = "*\n!skills/\n!skills/**\n";
```
3. In `crates/vibe-cli/src/commands/init/mod.rs`, inside `create_project`: (a) directly after the comment line `    //    state out of the repository the same way it kept the cache.` insert the three lines
```rust
    //    `skills/` is the exception: it belongs to another coding agent,
    //    and its skills are authored project content (PROP-085
    //    `#INIT-GITIGNORE-INNER`).
```
   (b) the argument line `        "*\n",` (directly after `        &path.join(".vibe/.gitignore"),`) becomes `        VIBE_DIR_GITIGNORE,`.
4. Tests. (a) In `crates/vibe-cli/tests/cli_init.rs`, directly after the line `mod init_root_roles;` insert the two lines `#[path = "cli_init/init_gitignore.rs"]` and `mod init_gitignore;`. (b) Create `crates/vibe-cli/tests/cli_init/init_gitignore.rs` with exactly:
```rust
//! The two ignore files `vibe init` writes keep another agent's skills
//! visible to git, and an existing ignore file is never rewritten
//! (PROP-085 §4).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-085#INIT-GITIGNORE-ROOT");

use std::fs;

use super::common::UserScratch;

/// The root `.gitignore` of a new project is the template, byte for byte.
const ROOT_GITIGNORE: &str = include_str!("../../templates/root-gitignore");

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-085#INIT-GITIGNORE-ROOT")]
fn init_writes_a_root_gitignore_that_keeps_vibe_skills_visible() {
    let user = UserScratch::new();
    let dir = tempfile::tempdir().unwrap();
    user.init_project(dir.path());

    let written = fs::read_to_string(dir.path().join(".gitignore")).unwrap();
    assert_eq!(written, ROOT_GITIGNORE);
    let lines: Vec<&str> = written.lines().collect();
    assert_eq!(lines[1], "/.vibe/*", "{written}");
    assert_eq!(lines[2], "!/.vibe/skills/", "{written}");
    assert!(!lines.contains(&"/.vibe/"), "{written}");
    assert!(
        lines.contains(
            &"# These are redundant while /.vibe/* stands above, but they survive a future edit"
        ),
        "{written}"
    );
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-085#INIT-GITIGNORE-INNER")]
fn init_writes_the_vibe_gitignore_with_the_skills_exception() {
    let user = UserScratch::new();
    let dir = tempfile::tempdir().unwrap();
    user.init_project(dir.path());

    assert_eq!(
        fs::read(dir.path().join(".vibe/.gitignore")).unwrap(),
        b"*\n!skills/\n!skills/**\n"
    );
}

#[test]
#[specmark::verifies(
    "spec://org.vibevm.core/vibevm/common/PROP-085#INIT-NEVER-REWRITES-AN-EXISTING-GITIGNORE"
)]
fn init_keeps_existing_ignore_files_except_the_local_settings_append() {
    let user = UserScratch::new();

    // Both files exist and the root one already names the local settings.
    let kept = tempfile::tempdir().unwrap();
    let root_before = "/.vibe/\n/.vibe/settings.local.toml\n";
    fs::write(kept.path().join(".gitignore"), root_before).unwrap();
    fs::create_dir_all(kept.path().join(".vibe")).unwrap();
    fs::write(kept.path().join(".vibe/.gitignore"), "*\n").unwrap();
    user.init_project(kept.path());
    assert_eq!(
        fs::read_to_string(kept.path().join(".gitignore")).unwrap(),
        root_before
    );
    assert_eq!(fs::read(kept.path().join(".vibe/.gitignore")).unwrap(), b"*\n");

    // A root file without them gets the PROP-040 append and nothing else.
    let appended = tempfile::tempdir().unwrap();
    fs::write(appended.path().join(".gitignore"), "/.vibe/\n").unwrap();
    user.init_project(appended.path());
    assert_eq!(
        fs::read_to_string(appended.path().join(".gitignore")).unwrap(),
        concat!(
            "/.vibe/\n",
            "\n# vibevm personal settings (L3 — never committed; PROP-040 §9 #gitignore-autogen)\n",
            "/.vibe/settings.local.toml\n",
            "/.vibe/*.local.toml\n",
        )
    );
}
```
   (c) In `crates/vibe-cli/tests/cli_registry_types.rs`, in `install_resolves_through_the_project_local_override`, the line `    assert_eq!(ignore.trim(), "*");` becomes `    assert_eq!(ignore, "*\n!skills/\n!skills/**\n");`.
5. In `vibevm/vibespecs/common/PROP-085-guest-coexistence.xml` make two replacements, each string occurs once: `<INIT-GITIGNORE-ROOT fact="true" status="spec/done">` becomes `<INIT-GITIGNORE-ROOT fact="true" status="impl/done">`; `<INIT-GITIGNORE-INNER fact="true" status="spec/done">` becomes `<INIT-GITIGNORE-INNER fact="true" status="impl/done">`. Change no other byte of the file; in particular `INIT-NEVER-REWRITES-AN-EXISTING-GITIGNORE` keeps `spec/done`.
6. Run the check `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_init init_gitignore::` (3 passed), then `cargo test -p vibe-cli --test cli_init`, `cargo test -p vibe-cli --test cli_registry_types install_resolves_through_the_project_local_override`, `cargo fmt -p vibe-cli` and `cargo clippy -p vibe-cli --all-targets -- -D warnings`. Commit everything in the Write list together.

**Not in this entry.** The `vibe check` cell `vibe_directory` that warns an older project (POLY-COEXIST-VIBEDIR-2); rewriting or migrating the `.gitignore` of an existing project; any other line of the template, including its first comment line; anything that writes into `.vibe/skills/`.

Entries that write `vibevm/vibespecs/common/PROP-085-guest-coexistence.xml` run one after another.
