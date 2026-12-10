# Mode 1 Cold Skeptic — pinned baseline audit

Campaign: `stealth-dialects-worktrees-2026-12`  
Reviewed HEAD: `a11688fd21ed545353bd4f9d51bfd32e62f8665f` (verified with `git rev-parse HEAD`).

Read `VISION.md` first. Static, adversarial review only: no builds, tests, agent launches, or behavioral experiments were run. Mode 3 witnesses below are proposed experiments, not reported results. References are repository-relative and refer to this baseline. Supporting implementation was traced where necessary to decide the questions in the packet.

**Verdict:** no substantiated Critical finding. Three High and six Medium findings follow. This is a pre-implementation baseline: neither source-row `anchor` nor worktree-keyed dialect mirrors exist here. Calling their prospective races demonstrated baseline defects would misstate the evidence.

## High

### H1 — Overlay Stealth has no representable source/target split or worktree-isolated mirror

**Evidence:** `crates/vibe-core/src/manifest/source_descriptor/mod.rs:98` gives `DialectSource` only dialect, edition, and mount; the wire schema at `:155` rejects unknown fields and its fields end at `:178`, without `anchor`. `crates/vibe-workspace/src/install/dialect_mirror.rs:101` opens the manifest node as the project; `:118` selects its mirror destination; `:135` captures dialect sources from that same root. `crates/vibe-core/src/manifest/source_descriptor/mount.rs:65` derives `vibevm/vibespecs/<mount>`, with no worktree key. `crates/vibe-workspace/src/user_project/stealth.rs:74` identifies a binding by common Git directory and node `.`; `:112` selects the same override for sibling worktrees.

**Failure scenario:** A and B have different tracked OpenSpec/SpecKit content but share one external project. A source row with `anchor = "target"` is rejected. Omitting it makes the capture read external-project content, not A's or B's checkout. Copying branch content into the external project as a workaround aliases the branches. There is no baseline `.vibe/mirrors/<wt-hash>` to isolate them.

**Required invariant:** VISION requirements 1B and 4: a command must retain both the trusted external project root and the exact selected checkout; branch-derived reads and generated mirrors must remain keyed to that checkout throughout capture, publication, and later consumption. Adding a parser field alone cannot implement this contract.

**Concurrency consequence:** `dialect_mirror.rs:181` publishes individual files and `:194` prunes against one captured keep-set, without a lock in this reconciliation function. If target-based capture is added while retaining this destination, concurrent A/B publishers can overwrite files and prune each other's output. This is a concrete future integration hazard, not a claim that today's rejected Overlay configuration already executes. Shared dependency resolution state may remain shared only where it is genuinely independent of branch-derived inputs; serializing one shared branch-specific mirror does not make it isolated.

**Mode 3 witness:** create two linked branches with mutually exclusive requirement sentinels, bind one external project, and attempt an Overlay row. Record the baseline schema rejection. After implementation, overlap check/apply/agent runs with barriers around capture and publication; assert A never sees B's sentinel, mirror directories differ, A's pruning cannot remove B's files, and shared `vibe.lock`/dependency state stays parseable and coherent. Repeat with the same branch checked out sequentially at the same path to catch stale cache identity.

### H2 — Stealth discovery works for agent launch but not check/change commands

**Evidence:** `crates/vibe-cli/src/commands/agent/launch.rs:83`–`:93` explicitly resolves a stealth binding. In contrast, `crates/vibe-workspace/src/discovery.rs:130`–`:144` calls ordinary discovery and requires an exact node identity; `:197` returns `NoManifest` when no manifest ancestor exists. `crates/vibe-cli/src/commands/change/apply.rs:12` calls the selection helper, which calls `Workspace::discover_selected` at `crates/vibe-cli/src/commands/change/mod.rs:46`. `crates/vibe-cli/src/commands/check.rs:285`–`:289` directly refuses a selected directory without `vibe.toml`.

**Failure scenario:** an initialized stealth checkout launches correctly through `vibe agent`, but the agent or human runs `vibe check` or `vibe change apply` from that checkout and gets a missing-manifest error. Pointing these verbs at the external project can serve Isolated content, but loses the checkout identity required for Overlay.

**Required invariant:** VISION requirement 4: all participating commands agree on the same project/checkout selection; stealth resolution cannot exist only in the launch adapter. Preserve exact-node selection and distinguish missing manifest from malformed manifest when adding fallback.

**Mode 3 witness:** bind an otherwise manifest-free Git checkout to a valid external project, then compare agent dry-run selection, check, and change apply using a valid change. Repeat from a linked worktree and a nested subdirectory. Add a malformed local manifest and assert its error is preserved rather than silently adopting the external project.

### H3 — Isolated Stealth boot does not anchor dialect authoring paths

**Evidence:** `crates/vibe-workspace/src/user_project/stealth.rs:260`–`:277` anchors boot reads to the external root, but `:270` tells the agent to edit source files “in this repository” and only forbids edits to generated dependencies. It neither names the dialect nor distinguishes source-code and dialect-authoring roots. `crates/vibe-cli/src/commands/agent/launch.rs:151` and `:155` run the harness in the target checkout. `crates/vibe-cli/src/commands/agent/launch/stealth_boot.rs:60` uses precisely that generic redirect.

**Failure scenario:** an Isolated OpenSpec skill instructs “create openspec/changes/foo/proposal.md.” The harness cwd is the source checkout, and the supplied redirect gives no rule rebasing that authoring path to the external project. The agent can follow both the skill and the redirect yet create `source_dir/openspec/...`, violating the clean-source promise. SpecKit relative authoring commands have the same ambiguity. Merely granting `--add-dir` access does not change cwd or rewrite skill commands.

**Required invariant:** VISION requirement 1A: dialect sources and their authoring operations live under the external root, while code edits remain in the checkout. The boot contract must explicitly identify both roots, the selected dialect/anchor, and how relative skill paths and shell commands resolve.

**Mode 3 witness:** cold-launch each supported harness against Isolated OpenSpec and SpecKit fixtures, supply only the normal skill instruction to create a proposal/spec, and inspect both trees. Require exactly one correctly placed artifact under the external root and no dialect artifact in the checkout. Repeat a direct launch after materialize-local; do not help the agent by putting the desired absolute destination in the test prompt.

## Medium

### M1 — Child creation silently skips stealth hydration and does not inherit materialize-local

**Evidence:** `crates/vibe-cli/src/commands/wt/hydrate.rs:59`–`:62` returns `Ok(None)` when **destination** `vibe.toml` is absent, before any binding lookup. There is no symmetric source-manifest gate: with a destination manifest present it proceeds, consulting source paths opportunistically (`:69`, `:127`, `:303`–`:304`). `crates/vibe-wt/src/family/transfer.rs:140` enumerates untracked files with `--exclude-standard`, so ignored redirects are absent from the dirty snapshot. CLI child finalization accepts this no-op at `crates/vibe-cli/src/commands/wt/mod.rs:200`–`:209`; agent `+child` does the same at `crates/vibe-cli/src/commands/wt/agent.rs:343`–`:353`. Ordinary newly created agent worktrees call the same hydration adapter at `:408`.

**Failure scenario:** parent has materialized local redirects, excluded by Git; default child creation copies dirty source state but neither copies nor regenerates those redirects, then publishes success. A direct harness started in the child cannot rely on the parent's discoverability. The common-directory binding itself survives, so an explicit `vibe agent` launch can still resolve the external project; that does not repair direct launch or create the child's exclude ownership section.

**Required invariant:** VISION requirement 4: preserve the owner's materialize-local choice across child creation through fresh, ownership-aware materialization for the child, including its own `# worktree <hash>` section. Do not copy ignored local state indiscriminately or overwrite tracked child instructions.

**Mode 3 witness:** materialize a parent with no in-tree manifest, create a dirty child via switch and separately via agent `+child`, inspect all five redirect names and child hash ownership in common `info/exclude`, and cold-launch directly in the child. Also exercise source-without-manifest/destination-with-manifest and the inverse; verify no source manifest is invented and protected dirty paths survive.

### M2 — Remove/prune/+remove leak the removed worktree's exclude ownership

**Evidence:** `crates/vibe-workspace/src/user_project/stealth.rs:234` hashes the selected worktree path; `:213` writes that owner's section and `:215` emits ordinary root-anchored ignore patterns. Removal of that section only happens through `materialize(..., remove=true)` at `:321`. `crates/vibe-wt/src/ops_remove.rs:291` stages the checkout, `:300` deletes its admin directory, `:303` releases its slot, and `:340` runs the post-remove hook, with no stealth cleanup. Prune delegates to this removal at `crates/vibe-wt/src/ops_remove/prune.rs:365`; agent exit delegates at `crates/vibe-cli/src/commands/agent/launch/worktree_exit.rs:126`.

**Failure scenario:** materialize a linked worktree, then remove it through any of these paths. The deleted worktree's `# worktree <hash>` remains in the common exclude file. Its patterns apply to all sibling worktrees: the hash is a comment, not a Git scope. After the last real owner disappears, stale entries can still hide newly created instruction files from Git status.

**Required invariant:** VISION requirement 4: deletion must reconcile exactly the removed worktree's owned metadata while preserving live sibling owners and unmanaged bytes. Cleanup needs the old identity before it is destroyed, and a recoverable failure strategy. Future per-worktree mirrors/boot carriers need the same lifecycle.

**Mode 3 witness:** materialize A and B, remove A, require only B's owner section to remain; remove B and require the managed block to disappear while original exclude bytes survive. Repeat through prune and agent +remove. After overlay artifacts exist, assert only A's mirror/carrier is deleted. At this baseline neither `.vibe/mirrors/<hash>` nor `STEALTH-BOOT-<hash>.md` is created, so their leakage is not an observed defect yet.

### M3 — Worktrees/Files TUI fails to identify stealth projects

**Evidence:** `crates/vibe-cli/src/commands/workspace_tui/dir_prober/phase_a.rs:94`–`:114` sets `vibe_coord`/`vibe_kind` solely from the inspected directory's `vibe.toml`. Git identity at `:115`–`:141` does not consult the user's binding table. `dir_prober/mod.rs:224` feeds this probe into both directory and worktree listings; `dir_prober/worktree_inventory.rs:29` lists Git worktrees but carries no external-project association.

**Failure scenario:** source and linked stealth worktrees appear as Git-only entries despite the agent launcher resolving a valid Vibe project. Reading the external project's metadata elsewhere cannot populate these checkout rows through this probe.

**Required invariant:** VISION requirement 4: TUI project identification agrees with command selection, with bounded, read-only binding resolution that does not initialize settings or adopt ambiguous/broken projects.

**Mode 3 witness:** compare rows for normal, slot-backed stealth, external-location stealth, disabled binding, and malformed binding fixtures in both Files and Worktrees panes. Require correct coordinates and explicit unavailable/error behavior without filesystem mutations.

### M4 — New-child dry-run uses the wrong root for stealth preview; explicit external root can make it fail

**Evidence:** `crates/vibe-cli/src/commands/wt/agent.rs:202` classifies new child targets as pending. `:216`–`:224` uses the donor as source unless `--vibe-dir` is explicit, bypassing `resolve_source_project`; the real launch uses that resolver at `:466`. `crates/vibe-cli/src/commands/agent/launch/preview.rs:78` calls `parent_snapshot(source)`, and `:110`–`:112` tries to obtain Git identity and the family snapshot from that source.

**Failure scenario:** with an implicit stealth binding, pending-child preview reports the donor as project source, potentially “no-prefix,” while the real launch uses the external project. With explicit `--vibe-dir` naming a non-Git external project, child preview attempts Git parent discovery there and fails. If the external project is a different Git repository, it can report the wrong parent instead.

**Required invariant:** preview must keep the known parent checkout separate from the boot/spec project and accurately expose the resolved external project without creating the child.

**Mode 3 witness:** compare pending +child dry-runs with implicit binding, explicit non-Git external project, and explicit external project in another Git repository. Require the actual donor's branch/OID/family and the external boot source in all three, with no writes.

### M5 — Direct launch discoverability is harness-dependent when tracked instruction files are skipped

**Evidence:** `crates/vibe-workspace/src/user_project/stealth.rs:13`–`:19` lists the five materialization names; `:295`–`:297` skips every tracked name without modifying it. It also skips unmanaged existing files at `:305`–`:307`. The launch-time injection path is separate: `crates/vibe-cli/src/commands/agent/launch.rs:343`–`:387` delivers the external redirect through the launcher.

**Failure scenario:** a checkout's tracked `GEMINI.md` has no Vibe redirect; materialize-local skips it, and a directly started harness that reads only that file has no supplied route to the external project. An existing unmanaged override file can similarly defeat the alternate route. This is not a blanket claim that tracked `AGENTS.md` breaks Codex: `AGENTS.override.md` is independently materialized and can provide its route when supported and available. Claude likewise has `CLAUDE.local.md`.

**Required invariant:** the product must make direct-launch coverage explicit per harness; it cannot promise universal discovery while silently skipping the only recognized entrypoint. Preserve tracked instructions and either supply a supported local carrier or report that this harness requires `vibe agent`.

**Mode 3 witness:** use tracked OpenSpec `AGENTS.md`, tracked `GEMINI.md`, and pre-existing unmanaged override variants. For each harness compare direct launch versus `vibe agent`, recording the files actually read and whether the external root was discovered. Require tracked content byte-identical throughout.

### M6 — Dialect traversal is selective and no-follow, but its resource use is not bounded

**Evidence:** `crates/vibe-facts/src/scan/dialect.rs:372`–`:375` enumerates every name in each visited directory; `crates/vibe-safefs/src/project/enumerate.rs:25`–`:26` makes that an explicitly unbounded enumeration. The walker recursively visits at `scan/dialect.rs:403` and retains every accepted source's bytes at `:410`–`:413`, with no aggregate file-count/depth/byte budget in this walker. SpecKit's area is `specs/**` plus the constitution (`crates/vibe-dialect/src/speckit/mod.rs:39`).

**Failure scenario:** a repository has an enormous admitted `specs/` tree, deeply nested content, or a very wide root selected by `directory = "."`. Even unrelated root entries must be enumerated before filtering. The capture can consume excessive time/memory or recursion depth. This applies to today's project-anchored scan and will apply to target-anchored scans if this walker is reused unchanged.

**Required invariant:** inspecting an untrusted source tree must have explicit resource limits or cancellable bounded work, with diagnostics rather than partial success. Directory filtering alone is not a resource ceiling.

**Mode 3 witness:** under externally enforced memory/time limits, vary root width, admitted `specs/` width/depth, and aggregate source size; require bounded refusal/cancellation. Separately put sentinels behind symlinks and in root `target/` and `node_modules/`; require no reads there. The latter controls already exist and must not regress.

## Specific attack claims rejected or qualified by the baseline

1. **Shared `STEALTH-BOOT.md` does not currently embed `target_dir`.** `crates/vibe-cli/src/commands/agent/launch/stealth_boot.rs:21` uses a single basename, but `:50` accepts only `source_root`, and `:60` renders only that root. Sibling worktrees bound to one external project therefore request identical redirect bytes, not A/B-specific bytes. The alleged target-path clobber is not present. Publication still uses ordinary `fs::write` at `:62`, without the boot transaction lock or atomic rename; concurrent first creation/read deserves a Mode 3 witness. If H3 is fixed by embedding worktree-specific paths, the carrier must become worktree/session-specific or be delivered immutably, otherwise the proposed clobber becomes real.

2. **There are locks, but no proof of whole-command branch isolation.** Boot publication takes an OS file lock at `crates/vibe-workspace/src/boot_artifacts/transaction/lock.rs:24`–`:45`; binding mutations take a settings-store lock at `crates/vibe-cli/src/commands/user_override.rs:225`–`:230`. Neither fact proves that mirror capture, mirror reconciliation, `vibe.lock`, and later agent reads form one branch-consistent transaction. Hydration reads destination/source `vibe.lock` at `crates/vibe-cli/src/commands/wt/hydrate.rs:303`–`:304`; it does not clone an external project per worktree. No demonstrated `vibe.lock` corruption is claimed from this read-only audit. Mode 3 must include lock-contention and crash-recovery checks once Overlay is executable.

3. **Tracked/nonignored dialect dirt is transferred normally by `--child`.** `crates/vibe-wt/src/ops_switch/child.rs:124` captures the snapshot, `:156` installs it, and `crates/vibe-wt/src/family/transfer.rs:166`–`:170` restores the index and copies tracked plus nonignored untracked paths. Thus ordinary dirty `openspec/changes/...` or `specs/...` is not inherently skipped merely because it is a dialect path. Ignored untracked dialect content is skipped, as are materialize-local redirects. `--no-stash` intentionally disables the snapshot. The outstanding defect is subsequent selection/interpretation of those child bytes (H1/H2), not proven loss of tracked dialect dirt. Mode 3 should verify HEAD/index/worktree separately, including staged deletion, unstaged edit, new file, and parent retention.

4. **Hooks are not an automatic stealth integration.** `crates/vibe-wt/src/ops_switch.rs:306`–`:307` requires approved hooks, `ops_switch/init.rs:261` and `:289` run pre/post-init around generic configured hydration, and `ops_switch.rs:423` runs post-switch. These hooks carry checkout context, not a resolved dialect anchor or a built-in materialize-local operation. Depending on user hooks to fix H1/M1 would leave default operation broken; acceptance should run with no custom hooks and then with hooks enabled. Ordinary `switch`/`+wt` creates/checks out a branch (`ops_switch/target.rs:126`–`:128`); it is not the dirty-copy promise of `--child`/`+child`.

5. **Properly ignored managed redirects do not cause the removal dirty refusal.** `crates/vibe-wt/src/ops_remove/gates.rs:162` uses ordinary porcelain status without `--ignored`; prune uses that gate at `ops_remove/prune.rs:313`, and agent exit uses the same class of status at `launch/worktree_exit.rs:98`. Therefore managed redirects excluded successfully should not block removal. They can become visible after external ignore-rule changes; that is different from the normal managed case and should not be “fixed” by ignoring arbitrary instruction files during removal.

6. **A malicious source row cannot currently use `anchor = "target"` to escape.** It is an unknown field and is rejected (H1). Future support must derive target authority from a validated user binding/explicit selection, never an arbitrary path authorized by a cloned manifest. `location.toml` is user-local: `crates/vibe-workspace/src/user_project/location.rs:41` rejects simultaneous manifest and pointer, `:72` requires an absolute target, `:81`–`:88` validates the path and forbids pointer chains; `user_project/stealth.rs:118`–`:119` requires disjointness from both checkout and common Git directory. Mode 3 should attack sibling/ancestor paths, symlink ancestors, changed pointers, and unrelated repositories after target-anchor support lands.

7. **`Workspace::discover_selected` has no stealth fallback to swallow parse errors.** `discovery.rs:133` propagates discovery errors; `:134` enforces exact-node membership. The launch resolver is different: it checks local manifest existence first (`launch.rs:83`), while `Repository::discover` in `user_project/stealth.rs:63`–`:71` canonicalizes a subdirectory to Git top-level for binding identity. Launching from a subdirectory can therefore intentionally find the repository's binding, whereas current exact workspace selection rejects a non-node directory. Adding a generic `Err(_) => stealth` fallback would destroy this distinction. Preserve malformed-manifest errors and decide exact-root versus subdirectory behavior explicitly.

8. **The proposed broad SpecKit symlink/target scan is not supported.** `crates/vibe-dialect/src/recipe.rs:218`–`:224` excludes root `target/`/`node_modules/` and every `.git`; `:249` constrains descent by edition area. `crates/vibe-facts/src/scan/dialect.rs:393` checks the entry itself, then uses held no-follow child/file APIs at `:401` and `:407`. Links are not recursively followed. M6 is the narrower supported resource finding, not a claim that these protections are absent.

## Mode 3 acceptance boundary

Run the witnesses against both slot-backed and external `location.toml` projects, across primary and linked checkouts. Distinguish shared project configuration from branch-derived artifacts; verify an explicit checkout identity reaches every command that reads or writes branch-varying dialect data. Include cold direct launches and launcher-mediated launches. No witness in this report has been executed, and the report does not certify behavioral acceptance.
