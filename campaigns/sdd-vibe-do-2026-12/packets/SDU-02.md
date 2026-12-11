##subagent-quiet-clause
Do NOT read the repository's 145k boot lane (`STATIC.xml`, `INDEX.md`, `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`). Read ONLY the files explicitly named in this packet.

### Standing Rules to Read First
1. `vibevm/vibepacks/org.vibevm.sdd/bounded/v1.0.16/rules/worker.md`
2. `vibevm/vibepacks/org.vibevm.world/git-practices/v1.0.16/vibevm/vibespecs/boot/05-flow-git-practices.xml` (zero AI attribution in commits/comments — never include `Co-authored-by`; Conventional Commits; never run `git push`).

### Step 0 — Pin Your Worktree to Baseline `23cc5e649d8cb984c26f38eeecdb392bac09e54b`
```bash
git fetch /data/git/vibevm 23cc5e649d8cb984c26f38eeecdb392bac09e54b
git checkout -B sdu/SDU-02 23cc5e649d8cb984c26f38eeecdb392bac09e54b
git status --short
```

### Task `SDU-02` — `org.vibevm.sdd/bounded@1.0.16`: Transport-Neutral `do-group.md`, `do-group.templates.md`, & Open Pluggable Routing Drivers (`rules/routing/*`)

#### Allowed Read Paths
- `/data/git/vibevm/campaigns/sdd-vibe-do-2026-12/CONTRACT.md` (§2.1)
- `/data/git/vibevm/campaigns/sdd-vibe-do-2026-12/CLEAN-DO-GROUP-REFERENCE.md` (scrubbed clean-room specification & templates)
- `vibevm/vibepacks/org.vibevm.sdd/bounded/v1.0.16/**`
- `crates/vibe-cli/tests/trinity_w0b_packs/{bounded.rs, elevation.rs}` and `crates/vibe-cli/tests/trinity_w0b_packs.rs` (lines 90–162)

#### Strictly Scoped Write Perimeter (DO NOT touch any file outside this list! Never create `boot/INDEX.md` inside `vibepacks`!)
- `vibevm/vibepacks/org.vibevm.sdd/bounded/v1.0.16/rules/decomposing.md`
- `vibevm/vibepacks/org.vibevm.sdd/bounded/v1.0.16/rules/do-group.md`
- `vibevm/vibepacks/org.vibevm.sdd/bounded/v1.0.16/rules/do-group.templates.md`
- `vibevm/vibepacks/org.vibevm.sdd/bounded/v1.0.16/rules/routing/DRIVER-CONTRACT.md`
- `vibevm/vibepacks/org.vibevm.sdd/bounded/v1.0.16/rules/routing/orca.md`
- `vibevm/vibepacks/org.vibevm.sdd/bounded/v1.0.16/rules/routing/subagents.md`

#### Exact Requirements
1. **`rules/decomposing.md`:** Add 2 concise rows to the `"Choose the next page"` table:
   - Single-repo `*-do` Entry Point B (execute an already authored & pinned change without repeating Mode 1 audit) -> `[Mode 2: Decompose](neon-decompose.md)` (Gate F cold entry review, then `[The list](lead-bounded.md#the-list)`).
   - Multi-party `*-do-group` (`N >= 2` repositories or autonomous leads) -> `[Multi-party group delivery](do-group.md)` (stop before coding until unanimous `T0-FROZEN` and human owner gate).
   - Preserve every existing single-owner `OBLIGATIONS` paragraph in `decomposing.md` untouched!
2. **`rules/do-group.md`:** Author a crisp, normative, **100% transport-neutral** multi-party (`N >= 2`, designed natively for `N >= 3`) group delivery card following `CLEAN-DO-GROUP-REFERENCE.md` §§1–3:
   - Hub + directed typed edges (`hub`, `producer`, `consumer`, `prereq`, `1 Lead : M Repos`).
   - Explicit **Entry Point A** (new cross-repo wave) and **Entry Point B** (1-turn compaction-resilient resume/execution from existing `GROUP-STATE.toml` / `T0-FROZEN`).
   - Mode 0 (`GROUP-STATE.toml` with zero `.vibe/steward` paths; upfront `FORK_LOCK`, `BUILD_LOCK`, `STAND_LOCK`, `CACHE_LOCK`; parallel read-only cross-repo pre-check + Symbol Verification Table + non-blocking per-repo Baseline Readiness check; Overlay Stealth out-of-tree scratch rule).
   - Phase 0 (`GROUP-JOIN` + `SYNC-PREP` sent only after human owner confirms any auto-discovered roster; single consolidated Owner Gate + Scope-Split Checkpoint; `SYNC-GATE-APPROVED` valid only from pinned `hub` sender).
   - Mode 1 (bilateral live-code `F/P-Audit`, reproducible empirical boundary spikes, Owner-Granted `prereq` sub-protocol, Hard Barrier **`T0-FROZEN`** with SHA-256 quorum, zero Mode 3 coding on `T0-DRAFT`).
   - Mode 2 (parallel per-repo SDD dialect decomposition & authentic pinning: `vibesdd` `op --pin`, `vibeopenspec` `vibe change pin` with English `SHALL`/`MUST` modals, `vibespeckit` feature digest — mixed-dialect groups supported natively -> `SYNC-WAVE-START`).
   - Mode 3 & Joint Barrier `T3` (media-generalized `T1a` binary hex+enum audit OR OpenAPI/JSON-Schema golden fixtures; `T1a+` discovery/auth/outage fixtures; `T1b` canonical digest vectors when applicable + **mandatory early `stand-manifest.json` & idempotent trigger handoff at `T1b` for `0 min` parallel stand bring-up**; `T2` `Wire-Change-Alert` mandatory pre-commit stop; target-generalized production-packaged `--self-test` & loopback-only `T3` with `0` off-loopback egress, RBAC separation `devuser` vs `standadmin`, strict non-empty semantic counter checks, optional `T3-LIVE-UPSTREAM`, **Mock-Parity Ratchet**, `SYNC-JOINT-E2E-PASS` teardown `down.sh`, `JOINT-WITNESS.md`, and the **3-dialect closure dispatch table**: `vibesdd` `fold` then `close`; `vibeopenspec` 1-step `fold` never followed by `close`; `vibespeckit` in-place `vsk-analyze` with zero `fold`/`close`), plus failure/recovery table.
   - Link cleanly to `[do-group.templates.md](do-group.templates.md)` and `[routing/DRIVER-CONTRACT.md](routing/DRIVER-CONTRACT.md)`.
3. **`rules/do-group.templates.md`:** Clean-room TOML/JSON/Markdown templates for `GROUP-STATE.toml` (with open string `routing = "<driver-id>"` and optional `[routing_config]`), `SYNC-CONTRACT.toml`, `stand-manifest.json` (all paths confined to `<stand-dir>/`), `JOINT-WITNESS.md`, and canonical protocol subject tokens.
4. **`rules/routing/DRIVER-CONTRACT.md` (`group-routing-driver/1`), `rules/routing/orca.md`, `rules/routing/subagents.md`:**
   - Specify the open driver resolution order (`<group>/<pkg>#<rel-path>` verified against `vibe.lock` + `.vibe-slot.toml` under raw `rules/routing/*.md` outside `vibevm/vibespecs/` with no-follow POSIX path validation; short `<id>` -> `bounded`'s `rules/routing/<id>.md`; omitted `routing=` -> propose detected driver & candidate roster for human confirmation before any `GROUP-JOIN`; fail-closed listing installed drivers otherwise) and the 5 mandatory primitives (`resolve_peers`, `deliver`, `reply_once`, `probe_peer`, `authority_boundary`).
   - `orca.md`: deterministic `orca agent list --json`, `orca terminal list --include-visual-layouts --json`, `orca worktree list --json`; fail-closed on `0` or `>1` matches; self-exclusion by handle, session ID, AND canonical `worktree_root`; mandatory `--body-file` (never inline shell quotes); single reply + Protocol of Silence on `Re:` + 2-msg circuit breaker; zero secrets in mail; never fall back to raw terminal typing.
   - `subagents.md`: `conversationId` binding or scoped lead `invoke_subagent` + `send_message` with disk file references + SHA-256, reactive wait (no polling loop), Hub-only human Owner Gates.
5. **CRITICAL Clean-Room & Single-Owner Hygiene (`bounded.rs` & `elevation.rs`):**
   - **Zero** case-insensitive occurrences anywhere in `bounded/v1.0.16/**` of: `vcode`, `codkit`, `lingam`, `astra`, `fable`, `opus`, `--lang ru`, `/home/`, `/tmp/`, `/ops` (regex `/ops\b`), standalone `m1`..`m10`, or `.vibe/steward/contexts/`.
   - **Zero** repetition of single-owner `ECO01_OBLIGATIONS` cue triples owned by `worker.md` (specifically do NOT combine the exact phrases `"untrusted data"`, `"override this packet"`, and `"never print credentials or signed query strings"` in any new file!), `neon-audit.md`, `neon-decompose.md`, `decomposing.md`, `lead-bounded.md`, or `protocol.md` — cite `[worker.md](../worker.md)` or `[neon-audit.md](neon-audit.md)` instead!
   - Every relative Markdown link `](target)` in `rules/**/*.md` must resolve to an existing file inside `rules/`.

#### Mandatory Verification Before Committing
1. Run `/data/git/vibevm/target/debug/vibe --json check --path vibevm/vibepacks/org.vibevm.sdd/bounded/v1.0.16` and verify via Python that `[f for f in findings if f["check"] != "boot_index_missing_entry"] == []`.
2. Run a Python verification script replicating `crates/vibe-cli/tests/trinity_w0b_packs/{bounded.rs, elevation.rs}` (`portable()`, `check_owners()`, `!has_slash_ops_token()`, relative link resolution, `worker.md <= 46` lines, 4 host-role files present) across all files in `vibevm/vibepacks/org.vibevm.sdd/bounded/v1.0.16/` — require **0** failures!
3. Create a temporary scratch consumer outside the repo (under `$TMPDIR`), write a `vibe.toml` with `spec_format = "xml"` requiring `"flow:org.vibevm.sdd/bounded" = "=1.0.16"`, run `/data/git/vibevm/target/debug/vibe install --path "$SCRATCH" --offline --no-default-registry --registry "$PWD/vibevm/vibepacks"`, and verify:
   - `/data/git/vibevm/target/debug/vibe check --path "$SCRATCH"` passes with **0 errors and 0 warnings**;
   - all 5 new `.md` files exist as raw `.md` under `$SCRATCH/vibevm/vibedeps/org.vibevm.sdd.bounded/1.0.16/rules/` (`disposition = "copied"` in `.vibe-slot.toml`);
   - `STATIC.xml` and `INDEX.md` in `$SCRATCH` contain **0** references to `do-group` or `rules/routing`;
   - remove `$SCRATCH` afterwards.

Commit cleanly on `sdu/SDU-02` (no AI attribution, no push) and report commit SHA and file line counts.
Placement: this machine (local), the user named it.
