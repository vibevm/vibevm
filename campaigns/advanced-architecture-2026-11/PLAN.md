# ADVANCED-ARCHITECTURE: the base, then the platform on top

Stage 1 of the campaign (2026-11-22, main `9d8428d07`), revised twice that day
as the owner stated the product direction (`CONTRACT-01.md`). This is the
planner's map. Executors never read it; they get entries in the plan tree.

## Two stages

The owner's split (2026-11-22): first build the base, VibeVM as a good system
for spec-driven development with a clear architecture. Then build clustering,
images and the OS on top of it.

```
VIBEVM-ROADMAP
  NST                     accepted
  ADVANCED-ARCHITECTURE   the base: VibeVM for spec-driven development,
                          drivable by any client, on every desktop OS
  VIBEVM-IDE-MVP          terminal IDE on the base
  VIBEVM-PLATFORM         on the base: targets, images, cluster, the AI OS
                          (ends with a major release, about 2.0.0)
```

The base does not build any target, image or cluster feature. It keeps the
invariants that let the platform be built on it without rework (below).

## How this was found

1. All 222 tasks of the original architecture map
   (`campaigns/next-semantic-transfer-2026-11/architecture/map.json`) were
   checked against today's code with file and test evidence:
   `research/inventory.json`. First-pass recommendations (code facts only,
   before intent recovery): 7 clear "do" items, 35 awaiting a product decision,
   130 marked drop or defer (80 drop, 50 defer), 50 already done. The 130 were
   mostly judged by their outdated form.
2. A second pass recovered each task's user intent for today's architecture
   and grouped it into 41 capabilities: `research/capabilities.json` (105 IDs
   in a capability, 69 already served, 25 owned elsewhere, 23 without user
   intent).
3. A third pass judged everything through the product direction:
   `research/direction-review.json`.

Historical IDs stay in the research files; nothing in the plan is named after
them.

## The base: architecture in one page

The base has six parts. Every capability below belongs to exactly one of them.

| Part | What it is | State today |
|---|---|---|
| Package core | resolve, lock, install, update, uninstall, configuration, registries, apps catalog | works; a few user-facing bugs |
| Spec layer | specs and their addresses, conversion, boot lanes, layers and overrides, facts and progress gates, authored changes | strong core; reading by address and the change workflow have no user surface yet |
| Agent clients | deploy, skills, MCP registration for claude, codex, opencode, qwen | works; never checked against the real clients |
| Machine control | the contract every client uses: `--json` reports, codes, progress events, cancellation, unattended answers, operation records, capability discovery, MCP | used by the Library app; gaps listed below |
| Shared read surfaces | what the IDEs, the Library and agents read: spec sections, the package tree, later editor buffers | CLI only for most of it |
| Release and trust | release bundles, bootstrap, smoke checks, provenance | macOS-only smoke, no ARM Linux |

### Invariants the base keeps for the platform

1. CLI plus JSON is the control transport for every client. No daemon, no
   second protocol. The same contract later travels over SSH or the mesh.
2. One event vocabulary: MCP progress mirrors the CLI `vibe-progress-event/1`
   stream.
3. Nothing assumes a single host. Operation records and refusals say which
   machine and home they concern.
4. Credentials are referenced by handle through the existing secrets owner,
   never stored inline.
5. Everything works on Windows, macOS and ordinary Linux.
6. No new engines, stores or resolvers: every capability extends the owner
   named in the research files.

### Polyglot SDD and refactoring foundation (2026-11-28)

The November 22 inventory covers the old mandate. This amendment is a new
product requirement, not an overlooked historical task. A package can supply a
reader without owning the project it reads. The base must demonstrate this on
native Vibe, Spec Kit feature documents and an OpenSpec baseline and proposal;
it does not ship full upstream workflow compatibility.

| Boundary to freeze | Existing owner and compatibility rule | Observable exit |
|---|---|---|
| Subject and observation | Workspace owns the trusted root and selected package world. The SDD reader distinguishes project/profile, subject, current vs proposed vs feature material, observed revision and source locations. Do not mint a Vibe package for a foreign project. The package-specific `show section` stays usable unchanged. | A common consumer reads the bounded three-profile corpus without initializing the foreign roots, fetching, executing hooks or writing files. Two feature-local `FR-001` symbols are not silently merged. |
| Capability and evidence | `capabilities` describes the binary. A profile describes its supported operations. The operation answers for the selected subject and observation; none grants write authority. Keep native change drift, consumer adoption, relations and measured test evidence separate. | A complete Markdown replacement that loses a preserved OpenSpec scenario produces a subject-specific refusal with baseline and proposal origins; it does not assert that an application test ran. Unknown, missing, ambiguous and unsupported are not empty success. |
| Mutation and retry | The refactoring owner plans edits within a declared reference census. The effect owner checks actual inputs before writing. Client operation history records outcomes; it is neither approval, proof of a complete census nor a transaction manager. | Out-of-scope sources and generated files are visible; stale inputs do not get overwritten. Report partial effects honestly. Losing a process or its reply never authorizes blind repetition of an uncertain write. |
| Conformance | Existing readers, format owners and the library result serve clients. Keep package reports native; new SDD reports identify their contract, supported profile scope and compatibility boundary. Source revision is not a permanent subject ID. | Check profile behavior against pinned native cases **and** test the common consumer's interpretation independently. Byte-identical CLI/MCP answers alone can share the same error. |

This is a dependency boundary, not a new service: package resolution remains
below SDD semantics; typed views are consumed by surfaces and by optional
language/discipline tooling. A parser or compiler pass for a source does not
by itself confer a requirements view or a writer. Keep the selected context
explicit enough to re-observe inputs; do not pretend on-disk results refer to
an unsaved editor buffer. The IDE owns buffer UX later. No second graph store,
resolver, effect journal, public VM bytecode, package kind or live debugger.

The new closed group is `ADV-SDD-SUBJECT` (passive subject observations and an
independent consumer). Its four briefs and the revised `ADV-SDD-RENAME` and
`ADV-CONTROL-OPS` briefs are the implementation boundaries. A later full
compatibility campaign owns custom templates/schemas, full native write-back,
upstream agent execution and parity across versions. Do not schedule that
campaign implicitly if a qualification case exposes an unsupported feature.

## Base milestones

Sizes: S < 150 changed lines, M < 500, L < 1500.

### ADV-FIX: bugs users hit today

`vibe bin` runs the newest build (S); legacy feature flags applied (S); install
warns when a spec document was not converted (M); exact boot sizes in
`vibe tree` (S); publish dry-run and docs tell the truth (M); documented
examples checked by self-check (S); each release states what changed (S).

### ADV-CONTROL: drivable by any client

How the Library drives vibe today: it runs the user's `vibe` with
`--json --unattended --invoked-by vibevm-app` (+ `--progress-format json`),
gates features by two hard-coded versions, cancels with SIGINT (impossible on
Windows), and loses a project operation's outcome when it restarts.

| Capability | Size | Core |
|---|---|---|
| Tell the Library what already exists | S | Most app asks are already in 1.0.12. One handoff note with flags and recorded JSON; close B-232, B-254. Done by the planner, not an entry. |
| A client asks vibe what it supports | M | `vibe capabilities --json`: version, commit, platform, commands and flags from the `vibe doc surface` walk, formats with epochs, a tested feature list. |
| Stable codes and remedies | M | Under `--json`, parse errors and refusals are envelopes with `code`, `refusal`, `remedy.args`; exit codes unchanged. |
| Stop from any client on every platform | M | `--stop-file` for application verbs and `install -g`. |
| Runs without a terminal | M | Every prompt has a flag or answers-file equivalent; `--unattended` never blocks. |
| Operations outlive the client | L | `vibe ops list\|show` inspects the retained outcome. Bind retries to the subject and effect owner, not just display argv. A known terminal replay is not re-execution; unknown writes require recovery, not an automatic retry. |
| Strict MCP arguments | M | serde decoding with unknown fields refused, every tool. |
| MCP progress and cancel | L | Same events as the CLI stream; cancellation honoured. |
| Uninstall a configured package | M | The Library's Uninstall works for every package. |
| A checked contract | L | Conformance suite: every mutating command has `--json`, events and codes; outputs validate against registered schemas. |

### ADV-SDD: the spec layer gets its user surface

| Capability | Size | Core |
|---|---|---|
| Read one spec section by address | M | `vibe show section spec://…#anchor` + MCP `read_spec`, over the existing resolver. |
| Package tree over MCP | M | MCP `tree` returns the `vibe tree --json` document. |
| Show and check an authored change | L | `vibe change list|show|check` (+ MCP `change_query`) over the PROP-071 reader: validation, roles, origin pins against what is installed, digests, work items. |
| Start a native change and record questions | L | `vibe change new --from spec://…`, `ask`, `answer` after native change reading. This workflow is not a prerequisite for opening foreign sources. |
| Read a scoped SDD subject without migration | L | Four bounded subject-reading entries: shared contract, Spec Kit and OpenSpec cases, then one independent consumer over native and external material. No upstream writer or agent. |
| Tracked local copy of a dependency file or tree | L | `vibe derive … --to`, `list|show|diff|rebase`. |
| Rename a package across the project | L | `vibe refactor rename-package`. |
| Detect the stack in `vibe init` | L | Onboarding an existing repository for vibecoders. |
| Preview the boot change before install | L | `--plan-only --boot-delta`: what a package adds to the agent's context. |

### ADV-NATIVE: other package managers as native (owner, 2026-11-22)

vibe manages the packages of other package managers as its own: the
operating system's (pacman first, then apt, brew, winget) and language
ecosystems', above all global npm and pip packages. Today's base for this is
the ecosystem adapter of PROP-075 (`#ECOSYSTEM-ADAPTER`, `crates/vibe-app/src/ecosystem.rs`):
a package declares four verbs (install, list, remove, self-upgrade), the code
holds no ecosystem word, and the npm adapter ships in `org.vibevm.node/node`.
Today an adapter runs inside one installed runtime version. The capability
lifts it to a platform adapter:

| Capability | Size | Core |
|---|---|---|
| Platform adapters for system package managers | L | An adapter package declares a system package manager (verbs, privilege needs, how to detect it). `vibe` lists, installs, removes and upgrades its packages with the usual `--json`, events, codes and consent; privilege escalation is an explicit, refusable step. No package-manager word in vibe's code. |
| pacman adapter | M | First system adapter, as a package. |
| Global npm and pip packages as first-class | M | The existing runtime adapters show and manage global packages in the same view and the same Library screens. |

This stays data-driven: adding apt, brew or winget is a new adapter package,
not a vibe release. On the VibeVM OS the same adapter serves image builds and,
in developer mode, the running system.

### ADV-CLIENTS: real agent clients

Live check of deploy and skill install against real claude, codex, opencode
and qwen (M); bridge skills whose scripts actually run (M).

### ADV-RELEASE: release safety (owner's word: CI edits)

Smoke the installed bootstrap on all targets (S); refuse to replace a published release by accident (S); build provenance
attestations (S); deep Windows project roots (S).

### Not in the base, kept for later

Closing a change with evidence and waivers; compile-trace reader; Redbook
continuity as a configuration group; conditional requirements with
configuration; `[features]` migrator; stale-input reason code; human manifest
migration verb.

## VIBEVM-PLATFORM (separate campaign, after the base)

Planned now so the base keeps its invariants; not decomposed until the base is
done. Central decision: **run the same vibe inside the target** instead of
computing host-side where files land. One global flag carries any command:

```
vibe --on ssh:node7     app install ripgrep --json --progress-format json
vibe --on rootfs:./img  app import apps.vibe-apps
vibe --on group:gpu     app install ollama
vibe --on mesh:<node>   …    (when the mesh moves into VibeVM)
```

Milestones: TARGETS (named targets, `--on ssh`, `--on rootfs`, system scope
home, target-keyed lifecycle reuse); IMAGES (OCI image from an app set, build
record and reproducibility, generations of an app set, mkosi system images);
CLUSTER (fan-out to groups, peer mirrors, offline nodes, signatures, app
permissions, host-fact requirements); OS (Arch ownership boundary, app set at
boot, atomic A/B updates and rollback). Early decisions and open owner
questions for it are in `research/direction-review.json` and in the owner
conversation of 2026-11-22.

## Owned elsewhere

VIBEVM-IDE-MVP: editor-buffer analysis (built as a shared vibe surface when
needed). CORP-ENV / AGENT-ADAPTER-CONSOLIDATION: package-declared agent
clients. External repositories: bridge content. Release policy: the historical
"1.1.0 floor". Planning packages: tracker export.

## Owner decisions (2026-11-22)

The owner agreed with every recommendation:

1. An operation finishes when its client disappears and keeps a record; a
   retry with the same id returns the earlier outcome.
2. Authored changes are in the base: reading first, then creating; closing
   later.
3. Linux aarch64 becomes a release target now.
4. The CI batch is approved, as separate commits: smoke on all targets,
   aarch64, the published-release guard, attestations after the smoke.
5. The first real user of package configuration is an app with a choice
   visible in the Library, not Redbook.
6. System package managers come through platform adapters (ADV-NATIVE).

Platform-stage recommendations stay working assumptions until that stage
starts. The Library is built by a separate agent; coordination is in
`LIBRARY-COORDINATION.md`.

## ARM moved out (owner, 2026-11-22)

There is no ARM hardware now. ARM releases for everything vibevm ships are a
separate campaign, RELEASE-ARM; the aarch64 entries moved there. The aarch64
decision below still describes how that campaign should roll out.

## Planner decisions taken while the owner was away (2026-11-22)

The owner may overturn any of these. Each one unblocked a decomposed entry.

- **aarch64 rollout.** Every released vibe refuses a DISTRIBUTIONS.json that
  lists a target it does not know. So a release containing
  ADV-RELEASE-AARCH64-1 (an installed vibe skips unknown targets) goes out
  before ADV-RELEASE-AARCH64-2 adds the target. AARCH64-2 waits for that
  release; AARCH64-5 waits for one build-only workflow dispatch by the owner.
  Only the musl ABI ships for aarch64.
- **Boot delta.** `--plan-only --boot-delta` is an explicit, opt-in exception
  to the preview law: it may fill the package store and registry cache, trusts
  no dependency and asks nothing; when a dependency's boot contribution would
  have to run, the delta is reported unavailable. Copying the workspace (about
  290 MB here) is accepted for the first version.
- **Tracked copies.** Recorded in a separate committed `vibe-derive.toml` with a
  two-way diff against the installed upstream and per-file base hashes.
- **First configured app.** `org.vibevm.opencode/opencode` with a "Build"
  choice, based on the canonical published `2.4.2` source. Published `2.4.2`
  bytes stay immutable: at execution, select a new unpublished configured-slot
  identity under the existing owner/release rules and refresh and verify its
  archive metadata. No version is chosen by this retargeting and no new
  approval gate is added. No legacy-group alias or compatibility path. Publish only
  with a vibe release that parses installer configuration; see
  `entries/ADV-CONTROL-CONFIG-FIRST-1.md` for the prerequisites and gates.
- **Authored changes.** An origin capture is the digest of the whole file;
  `vibe change check` passes when an origin is unavailable and reports it.
- **Stack detection.** An unattended run with several or no detected stacks
  refuses and writes nothing. Recording `[active].stack` on install is a
  backlog item.
- **Platform adapters.** Their own consent spelling (`--elevate` family) now;
  lifting it into `remedy.args` is ADV-CONTROL's job. The full CLI path is
  proven on Linux; the gate logic on every platform by unit tests.
- **Live client checks.** A Windows-injectable home and the clients that turn
  out red on the first run are backlog findings after the run.
- **Attestations.** Assume the public GitHub repository; the owner confirms.
- **Generated files.** `specmap.json` is regenerated by the lead on `main`
  after an executor's commit is applied, never in a task worktree.

## Order of work in the base

1. Start independent package fixes and machine-control work in parallel. Begin
   the passive subject contract alongside them; it does not require a completed
   package install, a running agent or the entire control milestone.
2. Qualify the subject readers before accepting the mixed-profile consumer.
   Keep native section/change/tree reports available as their own projections.
   Start real-client checks on their existing prerequisites.
3. Qualify retry ownership before exposing recorded writes as replayable, and
   qualify the rename census, stale inputs and partial results before promising
   a project-wide edit. Neither a parsed flag nor `remedy.args` grants consent.
4. Native package-manager adapters use the existing control contract. Release
   work follows its own owner gates; ARM remains in RELEASE-ARM. Neither is a
   prerequisite for passive SDD reads.

At the base-to-IDE handoff report the actual outcomes of the subject, replay
and rename checks separately from legacy package gates. A waiver or deferral
closes its plan entry under the ordinary rules, but is not a successful
qualification of the corresponding platform capability.
