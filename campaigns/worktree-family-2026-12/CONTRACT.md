# Frozen Contract — Cycle A: `worktree-family-2026-12`

- **Campaign:** `worktree-family-2026-12`
- **Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY`
- **Base Commit:** `f2d63c885faa915a045f78c95fa60803b8e76411`

---

## F1 — Concurrent, Versioned Family Store (`<git_common_dir>/vwt/family.json`)

1. **Files:** `<git_common_dir>/vwt/family.json` (data) and `<git_common_dir>/vwt/family.lock` (persistent, ordinary, never unlinked/truncated/replaced). Zero new Cargo dependencies; `#![deny(unsafe_code)]`; no direct `std::env::var` outside `crates/vibe-wt/src/env.rs`.
2. **Schema v1:**
   - Top-level fields: `schema: 1`, `revision: u64` (monotonic, bumped once per committed change), `prev_sha256: Option<String>` (lowercase hex SHA-256 of exact previous file bytes; `null` on genesis), `next_id: u64` (never reused; primary is `wt0`, subsequent `wt1`, `wt2`, …), `nodes: BTreeMap<String, FamilyNode>`, `pending: BTreeMap<String, PendingOp>`.
   - `FamilyNode`: `id`, `parent_id: Option<String>`, `git_id: String` (`"primary"` or relative `"worktrees/<admin_name>"`), `path: String` (canonical absolute UTF-8 path, verbatim-stripped; v1 explicitly diagnoses and refuses non-UTF-8 worktree paths before reconciling/mutating rather than silently lossy-decoding them!), `branch: Option<String>` (short local branch name or `None` when detached), `created_from_oid: Option<String>`, `transfer_mode: TransferMode` (`root | discovered | dirty-copy | commits-only`), `rainbow_slot: u64` (assigned once at allocation, never recomputed on move/reparent), `reparented_from: Option<String>`, `created_at_ms: u64`.
   - `PendingOp`: durable intent reserved BEFORE `git worktree add` or destructive removal (`op_id`, `kind`, `node_id`, `parent_id`, `expected_branch`, `expected_path`, `expected_oid`, `phase: Reserved | Added | Transferring | Removing | Partial`, `created_at_ms`). Pending edges are NEVER live edges!
3. **3-Layer Concurrency Protocol:**
   - **Locking:** Open persistent ordinary `family.lock` (`read+write, create(true), truncate(false)`), reject symlinks/reparse points, call `File::try_lock()` with bounded monotonic backoff (10, 20, 40, 80, 100 ms) up to **2 s** total deadline. On contention timeout fail clearly without mutating; distinguish I/O errors from `WouldBlock`. Never hold `family.lock` across Git hooks or bulk file copies!
   - **CAS & Atomic Replace:** Under lock, verify schema/revision/prev_sha256 + graph invariants (no cycles, unique `id`/`git_id`, valid parent references, `next_id` strictly above all numeric IDs), increment `revision`, serialize deterministically, write via `NamedTempFile::new_in → write_all → sync_all → persist` + Unix parent `sync_dir`. Retry CAS up to 3 times on revision race within the deadline; never silently reset malformed/corrupt/unknown-schema JSON to an empty graph!
   - **Self-Healing Reconciliation:** Against strict NUL `git worktree list --porcelain -z` (ignoring bare common-dir entries):
     - Match nodes by stable `git_id` (refreshing moved paths and changed branches).
     - Confirmed missing leaf → remove node; confirmed missing intermediate parent → walk old parent chain and re-parent surviving children to nearest living ancestor (recording `reparented_from`); never delete a locked/offline worktree.
     - Independently created live Git worktrees (not matching a `PendingOp`) → import deterministically as roots (or children of primary if primary exists, with `transfer_mode = discovered` and fresh ID + `rainbow_slot`).
     - A `PendingOp` whose transfer never completed stays marked `Partial` / non-live on recovery — NEVER silently promoted to `live`!
     - Reconciliation is idempotent (second run is a no-op with zero revision bump).

---

## F2 — Parent → Child Creation & Byte-Faithful Dirty Transfer

1. **CLI & API (`vwt switch [-c|--create] [<name>] --child [--no-stash]`):**
   - `--child` implies fresh creation (`require_new_branch = true`). If `<name>` is omitted, allocate a unique non-Jinja petname (`allocate_unique_petname`) before picker selection. Explicit `<name>` MUST be a valid literal branch name and MUST NOT already exist (never reopen).
   - Reject `--base` combined with `--child`, reject `--no-stash` without `--child`, reject detached/unborn/bare parent before mutation.
   - Parent is the calling live worktree (`-C` / cwd / subdir), never blindly the repo default!
   - Reserve `PendingOp` under `family.lock` BEFORE `git worktree add`; publish live node + edge ONLY after verified checkout + transfer + init!
2. **Commits-Only Mode (`--no-stash`):**
   - Pin `H = git --no-optional-locks -C P rev-parse --verify HEAD^{commit}`.
   - Run `git worktree add -b <B> -- <C> <H>`, verify child `HEAD == H`, run normal ignored-only init/hydration, publish live child with `transfer_mode = commits-only`.
   - Works even if parent has uncommitted changes or unmerged conflicts; zero reads of parent index or working files; zero `refs/stash` writes!
3. **Default Dirty Transfer Mode (without `--no-stash`):**
   - Pin `H` and resolve parent's per-worktree index (`git --no-optional-locks -C P rev-parse --path-format=absolute --git-path index`).
   - Copy parent's real index read-only to a private temp file `S` (`GIT_INDEX_FILE=S`); capture SHA-256 of parent's real index bytes before transfer.
   - Using `git --no-optional-locks -c core.fsmonitor=false -C P` with `GIT_INDEX_FILE=S`:
     - Refuse if `ls-files --unmerged -z` is non-empty (actionable error suggesting resolve conflicts or `--no-stash`).
     - Refuse split-index/unsupported special states cleanly if detected.
     - Capture staged tree `I = write-tree`, stage-0 manifest (`ls-files --stage -z`), and untracked non-ignored files (`ls-files --others --exclude-standard -z`).
     - Refuse dirty/changed `160000` gitlinks/submodules, special files (FIFO/socket/device), embedded `.git` admin directories inside untracked dirs, and escaping external symlinks (suggest `--no-stash`).
   - Run `git worktree add --no-checkout -b <B> -- <C> <H>` then `git -C C read-tree <I>` (WITHOUT `-u` — child index holds exact staged state `I`, child branch stays at `H`!).
   - Materialize child working files directly from parent's actual filesystem (no-follow ancestor checks):
     - Regular files → `vibe_reflink::link_file` with `LinkMode::Auto` (CoW → independent byte copy, NEVER hardlink, NO overwrite). Preserve executable permission where supported.
     - Safe symlinks → recreate raw link payload without following target (never follow to copy outside files!).
     - Tracked files deleted on parent disk → absent on child disk (preserving unstaged deletion!).
     - Untracked non-ignored files → same no-follow `LinkMode::Auto` copy.
   - **Verification & Parent Immutability Proof:** Verify child `HEAD == H`, `git -C C write-tree == I`, AND recheck parent `HEAD` + parent real index SHA-256 unchanged (fail `source_changed` if parent drifted mid-transfer; mark `Partial` and retain for inspection rather than publishing a corrupt live edge!).
   - **Ordering with Hydration:** Transfer runs **BEFORE** `.worktreeinclude` / host hydration, passing a protection manifest of all tracked (`H` ∪ `I`) + transferred untracked paths + `.git` + `.env.vwt` so hydration NEVER overwrites or resurrects transferred/deleted files!
   - **Zero `refs/stash` usage, zero writes to parent worktree or parent index!**

---

## F3 — Family-Aware `merge` & `remove`

1. **`vwt merge [<branch> | --target <branch>]`:**
   - Keep existing positional `<branch>` AND add `--target <branch>` (reject providing both).
   - If target is omitted: reconcile family; if source is a family child, use its **living parent's currently checked-out local branch** (if an intermediate parent was deleted, reconciliation promotes to nearest living ancestor and reports the promotion). If a known child has no living ancestor or its parent is detached/unborn, refuse before mutating and ask the user to pass an explicit target (NEVER silently retarget a child to `main`!). Unparented ordinary worktrees keep repo default branch.
   - If the merged source still has living family children, post-merge auto-cleanup MUST retain the source and report `"merged; source worktree retained (has living children)"`!
2. **`vwt remove [<target>] [--reparent | --recursive]`:**
   - Centralized non-leaf family guard below ALL destructive callers (CLI `remove`, `merge` auto-cleanup, `prune` skips non-leaf with clear reason).
   - Default (neither flag): if target has living children, refuse BEFORE any hooks/trash/slot/branch mutation, listing child IDs and suggesting `--reparent` or `--recursive`.
   - `--reparent` and `--recursive` are mutually exclusive; primary remains non-removable.
   - **`--reparent`:** prevalidate target removal, reserve promotion under lock, remove ONLY target, then promote direct living children to nearest living ancestor (preserving child subtrees, IDs, and `rainbow_slot`). Failed preflight leaves all edges untouched.
   - **`--recursive`:**
     - Reject `--recursive` combined with `-f`/`--force`, `-D`/`--force-delete`, `--kill-holders`, or `--reap` in Cycle A (safe-only batch removal; force requires explicit per-worktree review!).
     - Build immutable postorder plan (leaves first, target last). Pin surviving integration target OUTSIDE the deletion set (nearest living ancestor outside deletion set, else verified repo default outside it).
     - Preflight **EVERY** node in the subtree BEFORE deleting ANY directory/ref: primary/default protections, physical nesting, Git admin lock, live holder scan (requiring complete coverage!), dirt including untracked, and commit integration into the surviving pinned target! On ANY blocker, abort with ZERO deletions and list all blocking node IDs!
     - Execute bottom-up rechecking revision/identity before each node; report removed/retained/unattempted IDs truthfully on mid-execution drift.

---

## F4 — Agent-First, `grep`-Friendly CLI (`vwt family` / `vibe wt family`)

1. **Command:** `WtCommand::Family(FamilyArgs)` in `vibe-wt` (automatically surfaced as `vwt family`, `vibe wt family`, `vibe worktree family`; `family reparent` classified as mutation in `recover/mod.rs`!).
2. **Tree / Listing (`family [tree] [--root <sel>] [--flat] [--format pairs|tsv|json]`):**
   - Preorder DFS, roots then siblings sorted by numeric ID (`wt0`, `wt1`, …, `wt10`).
   - Strictly **one LF-terminated line per worktree**, zero headers, zero blank lines, zero truncation, zero wrapping, zero ANSI in data tokens! Auto-plain ASCII (`|- `, `` `- ``) when `!isatty(stdout)` or `--plain`. `--flat` removes tree prefix without changing order/depth.
   - Fixed 8-key `pairs` schema (single ASCII space between tokens):
     `id=<id> parent=<id|-> depth=<u32> slot=<rainbow_slot> state=<clean|dirty|conflict|unknown> ahead=<u32|-> locks=<u32|-> path=<percent_encoded>`
   - **Lossless percent-encoding for `path`** (and `--branch` when needed): pass `[A-Za-z0-9._~/-]`, percent-encode all other bytes with uppercase hex (`%25`, `%20`, `%09`, `%0A`, `%1B`, `%5C`, `%3D`, etc.). Guarantees `grep ' parent=wt1 '` and space-splitting NEVER break on spaces/tabs/newlines/`=`!
   - `--format tsv`: the same 8 values joined by literal TAB, no header.
   - `--format json` and global `--json`: **JSON Lines** (one compact JSON object per worktree per line; integers as numbers, root/unknown sentinels as `null`). `--json --format pairs|tsv` is a usage error!
3. **Scalar Query & Mutation Subcommands:**
   - `family {parent|children|siblings|root|lineage} [<selector>] [--id|--branch|--path|--json]` (`children` also accepts `--recursive`).
   - Default selector = current worktree (`@`); selectors accept `@`, `id:wtN`, `branch:<name>`, `path:<p>`, or unambiguous bare ID/branch/path. Default projection = `--id`. One scalar per line (no keys/decorations); `--json` outputs full row JSON Lines; empty relations exit 0 with 0 bytes!
   - `family reparent <target> --onto <parent>`: validates same repo, live endpoints, non-primary target, non-self, non-cycle under lock+CAS; updates edge only (no filesystem moves, no rebases, preserves IDs & `rainbow_slot`).

---

## F5 — Unified `vibe agent` / `vibe wt agent` Child Launch & Lease Integration

1. **Grammar (registered in BOTH `request.rs` header allowlist AND `worktree_mods.rs`):**
   - Shorthand: `+child`, `+child <literal>`, `+child=<literal>`.
   - Explicit flag: `+wt --child`, `+wt <literal> --child`, `+wt=<literal> --child` (`--child` is a pure boolean flag, NOT a name consumer: `+wt --child fix` creates an auto-named child and passes `fix` to the launcher; `+child fix` names the child `fix`; `+child -- fix` creates an auto-named child and passes `fix`).
   - Dirty opt-out: `--no-stash` or `+no-stash` (valid ONLY with child mode, at most once).
   - Reject conflicts: `--child` without `+wt`, `+wt +child`, `+wtui`/`--worktree` + child, duplicate flags, `--no-stash` without child, unknown `+` modifiers (including `+wt/child`).
2. **Pure `--dry-run --json`:**
   - Keep all existing fields; set `worktree_target` to `"create-child-auto"` or `"create-child-named"`, `target_dir: null`, `source_kind: "pending"`.
   - Add `parent_worktree: { id, path, branch, oid } | null` and `transfer_dirty: true | false | null` (`null` for non-child). Zero mutations, zero lock/audit writes, zero allocations!
3. **Family Lease & Post-Exit Safety (`worktree_exit.rs`):**
   - For a created child, pin `launch_base_branch`, `launch_base_oid`, `parent_family_id`, and `child_family_id` from the verified parent snapshot at creation.
   - Before `+ask`/`+merge`/`+merge/force`, revalidate child identity AND parent identity/branch/edge: if parent was deleted, detached, or reparented during the run, fail closed → **retain child** with diagnostic (NEVER silently retarget to `main`, even on `+merge/force`!).
   - Plain `+remove` preserves inherited dirty state (existing dirt gate stays intact — idle exit-0 dirty child is retained, never silently wiped; clean `--no-stash` child can be removed).
   - Post-exit cleanup NEVER recursively deletes grandchildren (if child acquired children during the session, retain with diagnostic!).
