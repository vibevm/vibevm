##subagent-quiet-clause
Do NOT read the repository's 145k boot lane (`STATIC.xml`, `INDEX.md`, `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`). Read ONLY the files explicitly named in this packet.

### Standing Rules to Read First
1. `vibevm/vibepacks/org.vibevm.sdd/bounded/v1.0.16/rules/worker.md`
2. `vibevm/vibepacks/org.vibevm.world/git-practices/v1.0.16/vibevm/vibespecs/boot/05-flow-git-practices.xml` (zero AI attribution in commits/comments — never include `Co-authored-by`; Conventional Commits; never run `git push`).

### Step 0 — Pin Your Worktree to Baseline `23cc5e649d8cb984c26f38eeecdb392bac09e54b`
```bash
git fetch /data/git/vibevm 23cc5e649d8cb984c26f38eeecdb392bac09e54b
git checkout -B sdu/SDU-04 23cc5e649d8cb984c26f38eeecdb392bac09e54b
git status --short
```

### Task `SDU-04` — `vibeopenspec@1.0.16` (`vos-do*`), `vibespeckit@1.0.16` (`vsk-do*`), & `quickplan@1.0.16` (`steward-campaign` + `steward_home.py` Hardening)

#### Allowed Read Paths
- `/data/git/vibevm/campaigns/sdd-vibe-do-2026-12/CONTRACT.md` (§2.3 and §2.4)
- `/data/git/vibevm/campaigns/sdd-vibe-do-2026-12/CLEAN-DO-GROUP-REFERENCE.md`
- `vibevm/vibepacks/org.vibevm.sdd/vibeopenspec/v1.0.16/**`
- `vibevm/vibepacks/org.vibevm.sdd/vibespeckit/v1.0.16/**`
- `vibevm/vibepacks/org.vibevm.sdd/quickplan/v1.0.16/{vibe.toml, README.md, vibevm/vibespecs/skills/steward-common/**, vibevm/vibespecs/skills/steward-status/SKILL.md, vibevm/vibespecs/skills/steward-goal/SKILL.md, vibevm/vibespecs/skills/steward-tree/SKILL.md, vibevm/vibespecs/flows/quickplan/user-local-state.xml}`
- `crates/vibe-cli/tests/trinity_w2_openspec.rs` (lines 2490–2545, 3700–3775)
- `crates/vibe-cli/tests/trinity_w3_speckit.rs` (lines 2530–2648, 4230–4350)
- `crates/vibe-agent-projection/src/pkgskill/projection/closure.rs` (lines 40–165)

#### Strictly Scoped Write Perimeter (DO NOT touch any file outside these 3 `v1.0.16` directories! NEVER create `vibevm/vibespecs/boot/INDEX.md` inside `vibepacks`!)
- `vibevm/vibepacks/org.vibevm.sdd/vibeopenspec/v1.0.16/**`
- `vibevm/vibepacks/org.vibevm.sdd/vibespeckit/v1.0.16/**`
- `vibevm/vibepacks/org.vibevm.sdd/quickplan/v1.0.16/{vibe.toml, skills/steward-campaign/SKILL.md, vibevm/vibespecs/skills/steward-common/scripts/steward_home.py, vibevm/vibespecs/skills/steward-common/scripts/test_steward_home.py}`

#### Exact Requirements
1. **`org.vibevm.sdd/vibeopenspec@1.0.16` (100% vanilla OpenSpec 2.2 preservation; EVERY `SKILL.md <= 28` lines; exact 1:1 `transitive_markdown_links(SKILL.md) == include` closure; zero `opsx`/`ops-*`/`vos-neon`):**
   - In `vibe.toml`: add `[recommends]` `packages = ["org.vibevm.sdd/quickplan@1.0.16"]`; replace `[[skill]] name = "vos-neon"` with `vos-do` (`path = "skills/vos-do"`, `include = ["SKILL.md", "references/openspec-artifacts.md"]`) and add `vos-do-group` (`path = "skills/vos-do-group"`, `include = ["SKILL.md"]`). Delete `skills/vos-neon/`.
   - **`skills/vos-do/SKILL.md` (`<= 28` lines) + `references/openspec-artifacts.md`:**
     - Link `[OpenSpec artifact map](references/openspec-artifacts.md)` in `SKILL.md` so transitive link closure equals `include`!
     - Lock-verify `flow:org.vibevm.sdd/bounded` (`org.vibevm.sdd/bounded@1.0.16`, optional `org.vibevm.sdd/quickplan@1.0.16`); fall back cleanly to `vos-propose` + `vos-apply` if absent.
     - Define **Entry Point A** (new feature/idea -> Mode 1 `neon-audit.md` -> Owner Gate 1 `CONTRACT.md` -> Mode 2 `openspec/changes/<id>/{proposal,specs/**,design,tasks}` with English `SHALL`/`MUST` modals & `#### Scenario:` headers + `vibe dialect check` + immediate `vibe change pin <mount>:<id>` + Gate F `neon-decompose.md` -> Mode 3 bounded workers + behavioral witness + optional `vibe specmap --check --with-change <mount>:<id>` when `specmap.toml` exists -> Owner Gate 2 `vos-verify` -> 1-step `vos-archive` via `vibe change fold <mount>:<id>`, **never** followed by `vibe change close`!) and **Entry Point B** (existing pinned OpenSpec change, auto-selected when single open change exists -> skip Mode 1 -> verify `vibe dialect check` & `vibe-change.toml` pins + Gate F -> Mode 3 -> Owner Gate 2 -> `vos-archive`), plus fast-lane downshift (`<= 2` files, `0` API/wire/schema/fork changes), upshift suggestion to `vos-do-group`, Overlay Stealth out-of-tree scratch rule, and strict worker isolation (`worker.md` + packet only, zero private `.vibe/steward` discovery).
   - **`skills/vos-do-group/SKILL.md` (`<= 28` lines):**
     - Lock-verify `flow:org.vibevm.sdd/bounded@1.0.16` -> open `flow:org.vibevm.sdd/bounded#rules/do-group.md` and pluggable routing driver `routing=<driver-id>` (`flow:org.vibevm.sdd/bounded#rules/routing/DRIVER-CONTRACT.md`; NOTE: never start an unfenced inline backtick with bare `rules/...` so `scan_unresolved` stays `0`!). Support Entry Point A & Entry Point B (`GROUP-STATE.toml`), binding local `openspec/changes/<id>/*` via `vibe change pin <mount>:<id>` at Mode 2 and 1-step `vibe change fold <mount>:<id>` at Unified Owner Closure Gate.
   - Update `skills/vos/SKILL.md` (`<= 28` lines: 3-gear map `vos-propose -> vos-apply -> vos-archive` vs `vos-do` vs `vos-do-group`, plus routing campaign requests to `steward-campaign`), `README.md`, and update `vibe change apply` -> `vibe change fold` in `skills/{vos-propose, vos-archive, vos-bulk-archive, vos-onboard, vos-sync, vos-update}/SKILL.md` (`GF-08`; in `vos-archive`, note post-rebase check runs `vibe dialect check` + `vibe change fold ID --plan-only`, never `review --against`).

2. **`org.vibevm.sdd/vibespeckit@1.0.16` (100% vanilla SpecKit 1.4 preservation; `vsk`, `vsk-do`, `vsk-do-group` `SKILL.md <= 28` lines; ZERO `vsk-neon`, `change pin`, `change fold`, `change apply`, `change close`, `coverage --change`, `vibe-change.toml`, `closure.toml` per `GF-08`!):**
   - In `vibe.toml`: add `[recommends]` `packages = ["org.vibevm.sdd/quickplan@1.0.16"]`; replace `vsk-neon` with `vsk-do` (`path = "skills/vsk-do"`, `include = ["SKILL.md", "references/speckit-artifacts.md"]`) and add `vsk-do-group` (`path = "skills/vsk-do-group"`, `include = ["SKILL.md"]`). Delete `skills/vsk-neon/`.
   - **`skills/vsk-do/SKILL.md` (`<= 28` lines) + `references/speckit-artifacts.md`:**
     - Link `[Spec Kit artifact & parallel map](references/speckit-artifacts.md)` in `SKILL.md`.
     - Lock-verify `flow:org.vibevm.sdd/bounded@1.0.16` (and optional `flow:org.vibevm.sdd/quickplan@1.0.16` for read-only `steward-parallel` frontier assessment).
     - Support **Entry Point A** (new feature -> Mode 1 `neon-audit.md`, zero `specs/` files written on `kill` -> Gate 1 freeze -> Mode 2 `specs/<feature>/{spec,plan,tasks}.md` + `vibe dialect check --json` + `vibe units --space change` + Gate F `neon-decompose.md` -> Mode 3 bounded workers + `verify-capability.toml` witness + optional `vibe specmap --check --with-change <mount>:<feature>` when `specmap.toml` exists -> Gate 2 `vsk-analyze` + optional authorized `vsk-sync`) and **Entry Point B** (existing `<mount>:<feature>`, auto-selected ONLY when `vibe change list` has 1 unambiguous feature; never trust `.specify/feature.json` across multiple features -> skip Mode 1 -> `vibe dialect check --json` + Gate F -> Mode 3 -> Gate 2 `vsk-analyze`), Overlay Stealth out-of-tree scratch rule, and strict worker isolation.
   - **`skills/vsk-do-group/SKILL.md` (`<= 28` lines):**
     - Lock-verify `flow:org.vibevm.sdd/bounded@1.0.16` -> `flow:org.vibevm.sdd/bounded#rules/do-group.md` + pluggable `routing=<driver-id>`, binding `specs/<feature>/{spec,plan,tasks}.md` & `vsk-analyze` with zero fold/pin/sidecar calls.
   - Update `skills/vsk/SKILL.md` (`<= 28` lines: replace `vsk-neon` with `vsk-do` / `vsk-do-group` 3-gear summary + `steward-campaign` pointer) and `README.md`. Leave `vsk-analyze/SKILL.md` (52 lines, 6 `"vibe "` lines) and all other `vsk-*` cards untouched!

3. **`org.vibevm.sdd/quickplan@1.0.16` (`steward-campaign` at package-root `skills/` + `steward_home.py` hardening, `GF-01`, `GF-10`):**
   - **CRITICAL `GF-01` PLACEMENT:** Declare `[[skill]] name = "steward-campaign"` in `quickplan/v1.0.16/vibe.toml` with **`path = "skills/steward-campaign"`** (at package root, **OUTSIDE `vibevm/vibespecs/`**, with `include = ["SKILL.md"]` and standard YAML frontmatter `---\nname: steward-campaign\ndescription: ...\n---`) so consumer `spec_format = "xml"` copies `SKILL.md` verbatim (`SlotFileDisposition::Copied`) without converting it to `SKILL.xml`! (Avoid bare unfenced `<dir>/<file>.<ext>` tokens at the start of inline backticks — prefix commands with `python -B ...` or put paths in fenced ` ``` ` blocks so `scan_unresolved` is `0`!)
   - **`skills/steward-campaign/SKILL.md` procedure (`M1-D1`, `SK-05`, `SK-06`, `SK-08`):**
     1. **Primary `vibe wt` worktree-per-campaign (`start` / `new`):** run `vibe --json wt switch --create campaign/<slug> --base main` (or trunk branch) to create a CoW/CAS-hydrated sibling worktree and capture `$WT_PATH`. **Explicitly require the agent session to switch its active working target to `$WT_PATH` immediately** (`cd "$WT_PATH"` in persistent-shell harnesses; `cd "$WT_PATH" && ...` / `--path "$WT_PATH"` and absolute file paths `$WT_PATH/...` in stateless-shell harnesses; fall back to in-place `git switch -c campaign/<slug>` on a verified clean tree *only* if a non-YOLO sandbox returns `PermissionDenied` outside the root checkout).
     2. **Trunk + Per-Branch Steward Context Isolation:** Before binding the first branch campaign context for a repository, check `python -B ../steward-common/scripts/resolve_context.py` on `main`: if no default trunk context exists yet, create & bind a trunk default context (`python -B ../steward-common/scripts/bind_context.py --context <steward-home>/contexts/<trunk-uuid> --repo <main-root> --revision main --default`) so `main` never hits single-context leak or `ambiguous` `exit 2`! Then create & bind a dedicated UUID context for the campaign branch (`--context <steward-home>/contexts/<campaign-uuid> --repo "$WT_PATH" --revision campaign/<slug>` **without** `--default`), write `settings.toml` (`goal_node = "<CAMPAIGN-ID>"`) and `plan.toml` (`campaign` root + slice `atom`s), and run `render_goal.py --resolve` + `render_tree.py --resolve` inside `$WT_PATH`.
     3. **`switch` / `pause`:** switch active agent target `$WT_PATH` to another existing campaign worktree (or start a second campaign worktree from clean `main`, completely isolated from Campaign 1) and run `steward-status`.
     4. **`add`:** append a new `[[mandate]]` and `[[node]]` (`kind = "atom"`) to the active campaign's `plan.toml` and refresh `render_goal.py` + `render_tree.py`.
     5. **`record-fold`:** after a change's finalizer (`vibe change fold` + `close` in VibeSDD, `vibe change fold` in OpenSpec, or verified `tasks.md` in SpecKit) **and `git commit`** inside `$WT_PATH`, write `evidence = ["<commit-sha>"]` and `state = "accepted"` into that slice's `[[node]]` (keeping Mode 3 worker sub-cards change-local, never mutating an `atom` into a `group`!) and refresh `render_goal.py` + `render_tree.py`.
     6. **`close`:** verify `0` open unarchived changes in `$WT_PATH`, all required child nodes `accepted` with commit evidence, and project gates green; mark the `campaign` node `accepted`, refresh goal/tree, and merge `campaign/<slug>` into `main` only on explicit owner instruction.
   - **Harden `vibevm/vibespecs/skills/steward-common/scripts/steward_home.py` + `test_steward_home.py` (`GF-10`):**
     1. In `repository_id(repo)`: let `git(repo, "rev-parse", "--is-shallow-repository")` run **first** (so non-Git directories still raise `StewardError("NOT_A_REPOSITORY", ...)` as existing tests require!). Right after `--is-shallow-repository` succeeds (and is `"false"`), check whether `HEAD` has at least one commit (e.g. `subprocess.run(["git", "-C", str(repo), "rev-parse", "--verify", "-q", "HEAD"], ...)`): if non-zero, raise `StewardError("UNBORN_HEAD", "repository has no commits yet; create an initial commit before binding a steward context")`.
     2. In `Repository.__init__(self, repo)` (`steward_home.py:107-113`): when `symbolic-ref -q HEAD` fails (detached `HEAD`), probe `git(repo, "rev-parse", "--path-format=absolute", "--git-path", "rebase-merge/head-name")` and then `"rebase-apply/head-name"`; if either file exists on disk and contains a non-empty ref line (e.g. `refs/heads/campaign/sbp-payments`), use that stripped ref as `self.revision` before falling back to `rev-parse HEAD`!
     3. Add unit tests in `test_steward_home.py` covering: (a) unborn `HEAD` raises `UNBORN_HEAD` while non-Git dir still raises `NOT_A_REPOSITORY`, (b) detached-HEAD simulated rebase (`rebase-merge/head-name` from a different `cwd`) resolves the branch-bound campaign context via `rule == "revision"`, and (c) trunk `default = true` (`main`) + two branch-bound `default = false` campaign contexts resolve deterministically on `main`, `campaign/a`, and `campaign/b`!

#### Mandatory Verification Before Committing
1. Run all Python test suites in `quickplan/v1.0.16`:
   - `python3 -B -m unittest discover -s vibevm/vibepacks/org.vibevm.sdd/quickplan/v1.0.16/vibevm/vibespecs/skills/steward-common/scripts -p "test_*.py"`
   - `python3 -B -m unittest discover -s vibevm/vibepacks/org.vibevm.sdd/quickplan/v1.0.16/vibevm/vibespecs/skills/steward-goal/scripts -p "test_*.py"`
   - `python3 -B -m unittest discover -s vibevm/vibepacks/org.vibevm.sdd/quickplan/v1.0.16/vibevm/vibespecs/skills/steward-parallel/scripts -p "test_*.py"`
   - `python3 -B -m unittest discover -s vibevm/vibepacks/org.vibevm.sdd/quickplan/v1.0.16/vibevm/vibespecs/skills/steward-tree/scripts -p "test_*.py"`
2. Run `/data/git/vibevm/target/debug/vibe --json check --path` on `vibeopenspec/v1.0.16`, `vibespeckit/v1.0.16`, and `quickplan/v1.0.16` and confirm zero findings other than `boot_index_missing_entry`.
3. Verify line caps, clean-room bans (`0` `vcode`, `codkit`, `lingam`, `astra`, `fable`, `opus`, `--lang ru`, `/home/`, `/tmp/`, `/ops\b`, `m1..m10`, `opsx`, `vos-neon`, `vsk-neon`), `vibespeckit` forbidden substrings (`0` `change pin`, `change fold`, `change apply`, `change close`, `coverage --change`, `vibe-change.toml`, `closure.toml`), and `vibeopenspec` `SKILL.md <= 28` lines + 1:1 `transitive_markdown_links == include`.
4. Scratch consumer test under `$TMPDIR` with `spec_format = "xml"` installing `vibeopenspec@=1.0.16`, `vibespeckit@=1.0.16`, `quickplan@=1.0.16`, and `bounded@=1.0.16` offline (`--offline --no-default-registry --registry "$PWD/vibevm/vibepacks"`):
   - `vibe check --path "$SCRATCH"` passes with **0 errors and 0 warnings**;
   - `$SCRATCH/vibevm/vibedeps/org.vibevm.sdd.quickplan/1.0.16/skills/steward-campaign/SKILL.md` exists as raw `.md` with YAML frontmatter;
   - `vibe --json skill install --path "$SCRATCH" --agent codex` projects all skills with `0` collisions and **`0` `unresolved_references`** on `vos-do`, `vos-do-group`, `vsk-do`, `vsk-do-group`, and `steward-campaign`; clean up `$SCRATCH`.

Commit cleanly on `sdu/SDU-04` (no AI attribution, no push) and report commit SHA, file line counts, and test counts.
Placement: this machine (local), the user named it.
