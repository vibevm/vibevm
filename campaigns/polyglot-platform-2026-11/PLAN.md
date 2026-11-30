# POLYGLOT-PLATFORM: one spec model, several ways of writing it

Planned 2026-11-29 at `3bf4a7285`. This is the planner's map. Executors never
read it; they get entries in the plan tree. The contract is `CONTRACT-01.md`,
the decisions are in `DESIGN.md`, the normative text is in
`vibevm/vibespecs/common/PROP-078` to `PROP-085`.

## Where it stands in the roadmap

```
VIBEVM-ROADMAP
  NST                     accepted
  ADVANCED-ARCHITECTURE   the base: package control, machine contract, native spec surface
  POLYGLOT-PLATFORM       this campaign: one spec model for native, OpenSpec and Spec Kit
  VIBEVM-IDE-MVP          terminal IDE on the base
  VIBEVM-PLATFORM         targets, images, cluster, the AI OS
```

It needs three groups of the base: `ADV-SDD-SPEC-SECTION` (reading a section
by address), `ADV-SDD-CHANGE-READ` and `ADV-SDD-CHANGE-WRITE` (the commands
`vibe change list|show|check|new|rebase|ask|answer`). It replaces the base's
group `ADV-SDD-SUBJECT`.

## What exists today (code facts, `3bf4a7285`)

| Area | Fact | Where |
|---|---|---|
| Document model | `Section` has `id`, `title`, `status`, `when`, `blocks`, `sections`; no kind | `crates/vibe-specdoc/src/doc.rs` |
| XML reader | section attributes are a closed list: `id`, `title` (and `when` for documentation) | `crates/vibe-specdoc/src/xml_in_descent.rs`, `xml_support.rs` |
| Engine reader | the vendored specmap engine has its own closed list and drops a document on an unknown attribute | `.../core-ai-native-specmap/src/xmlspec/doc.rs` |
| Requirement rows | only a unit with a fact id becomes a row; a section never does | `crates/vibe-facts/src/report.rs` |
| Ids | one namespace per document, checked for XML and Markdown | `crates/vibe-specdoc/src/xml_in_ids.rs`, `progress-core` |
| Source rows | `file` or `directory`, `media`, `interpretation`, `role`, `loading`; five interpretations | `crates/vibe-core/src/manifest/source_descriptor/mod.rs` |
| Materialisation | declared sources are walked in `vibedeps/derived/declared.rs`; the slot record lists every file with its source and disposition | `crates/vibe-workspace/src/vibedeps/` |
| Slot currency | `format_is_current` compares format, recipe and overlay hash | `crates/vibe-workspace/src/vibedeps/derived.rs` |
| Changes | manifest and work parser, read-only reader, no command | `crates/vibe-core/src/manifest/change/`, `crates/vibe-requirements/src/change/` |
| Managed block | zero markers in a harness file is a silent legal state | `crates/vibe-check/src/checks/redirect_block.rs` |
| `.vibe/` | `vibe init` ignores the whole directory in git | `crates/vibe-cli/templates/root-gitignore` |

## Milestones

Sizes: S < 150 changed lines, M < 500, L < 1500. Every capability names the
facts it makes true; an entry turns a fact to `impl/done` only when all of it
is true.

A milestone is a plan node of kind `phase`. Its capabilities are nodes of kind
`group`. Entries are leaves. A goal is one group, so that an open list stays
short.

### POLY-COEXIST: a shared project stays intact

No dependency on other milestones. Normative text: `PROP-085`.

| Capability | Size | Core | Owner |
|---|---|---|---|
| POLY-COEXIST-LOST-BLOCK | S | `vibe check` reports an Error when a harness file has no `<vibevm>` marker and the project has a compiled static lane. | `crates/vibe-check` cell `redirect_block` |
| POLY-COEXIST-NEIGHBOUR | S | `vibe check` reports a Warning for an unpaired marker of a known neighbour tool. | `crates/vibe-check` cell `redirect_block` |
| POLY-COEXIST-VIBEDIR | M | `vibe init` stops ignoring `.vibe/skills/`; `vibe check` warns in a project that still ignores it. | `crates/vibe-cli` init templates, `crates/vibe-check` new cell `vibe_directory` |

### POLY-MODEL: units carry a kind, a key, a label and relations

Normative text: `PROP-078`. No dependency on other milestones.

| Capability | Size | Core | Owner |
|---|---|---|---|
| POLY-MODEL-ATTRS | M | A section reads and writes `kind`, `key`, `label` in XML; a document without them is byte-identical to today; Markdown output of such a document refuses. | `crates/vibe-specdoc` |
| POLY-MODEL-RELATES | M | A section reads and writes `<relates verb=".." ref=".."/>`. | `crates/vibe-specdoc` |
| POLY-MODEL-ENGINE | S | The vendored specmap engine reads a document with the new attributes and the `relates` element and keeps its units. | the engine crate under `vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-lang/` |
| POLY-MODEL-DIGEST | S | `vibe_specdoc::unit_digest` gives the digest of one section. | `crates/vibe-specdoc` |
| POLY-MODEL-ROWS | M | `vibe requirements` lists sections of kind `req` and `principle`. | `crates/vibe-facts` |
| POLY-MODEL-UNITS | L | `vibe units` and MCP `units_query` list kinded units with kind, key, label, parent, space, digest. | `crates/vibe-facts`, `crates/vibe-requirements`, `crates/vibe-cli`, `crates/vibe-mcp` |
| POLY-MODEL-CHECK | M | `vibe check` cell `unit_model` reports the five structural errors. | `crates/vibe-check` |

### POLY-NAMES: a dialect key becomes an ordinary anchor

Normative text: `PROP-079`. No dependency on other milestones.

| Capability | Size | Core | Owner |
|---|---|---|---|
| POLY-NAMES-CODEC | M | `encode_title`, `decode_title` and the child id helper, with the sixteen vectors and the refused ids. The mount name check belongs to POLY-DIALECT-ROW. | `crates/vibe-specdoc` module `names` |

### POLY-DIALECT: a declared dialect source is lowered

Normative text: `PROP-081`. Needs POLY-MODEL-ATTRS, POLY-MODEL-RELATES,
POLY-NAMES-CODEC. The capabilities marked (*) also need the first recipe,
POLY-OPENSPEC-BASELINE, because their tests lower a real tree.

| Capability | Size | Core | Owner |
|---|---|---|---|
| POLY-DIALECT-ROW | M | A source row accepts `interpretation = "dialect"` with `dialect`, `edition`, `mount`, checks the mount name (`check_mount_name`, PROP-079 MOUNT-NAME) and refuses every wrong combination. | `crates/vibe-core` source descriptor |
| POLY-DIALECT-CRATE | M | The crate `vibe-dialect` exists with the recipe contract, the diagnostic envelope and an empty registry. | `crates/vibe-dialect` (new), `Cargo.toml`, `conform.toml` |
| POLY-DIALECT-BLOCKS | M | `lower_blocks` turns CommonMark body text into pivot blocks and carries the rest as fenced text with a diagnostic. | `crates/vibe-dialect` |
| POLY-DIALECT-MANIFEST | M | `LOWERED.toml` is read, written and registered as format `lowered-manifest`. | `crates/vibe-dialect`, `formats/` |
| POLY-DIALECT-TREE | S | A lowering result is rendered to the files of a lowered tree, deterministically. | `crates/vibe-dialect` |
| POLY-DIALECT-CLI | M | `vibe dialect list` and `vibe dialect check`. | `crates/vibe-cli` |
| POLY-DIALECT-SLOT (*) | L | Materialising a package with a dialect row writes the lowered tree into the slot; a recipe change makes the slot stale; a carried mirror that differs refuses; the Markdown target refuses. | `crates/vibe-workspace` |
| POLY-DIALECT-SCAN (*) | M | The source scan gives rows and units for dialect rows: lowered in memory for the host, read from the slot for a dependency. | `crates/vibe-facts` |
| POLY-DIALECT-MIRROR (*) | M | `vibe install` and `vibe reinstall` write the host mirror; `vibe check` cell `lowered_mirror` warns when it is stale. | `crates/vibe-workspace`, `crates/vibe-check` |

### POLY-OPENSPEC: the edition `openspec/2.2` reads OpenSpec

Normative text: `PROP-082`. Needs POLY-DIALECT-CRATE, POLY-DIALECT-BLOCKS,
POLY-NAMES-CODEC, POLY-MODEL-ATTRS, POLY-MODEL-RELATES.

| Capability | Size | Core | Owner |
|---|---|---|---|
| POLY-OPENSPEC-LEX | S | The edition's own lexer: normalised lines, masked fences and headings with line numbers. | `crates/vibe-dialect` |
| POLY-OPENSPEC-BASELINE | L | A capability spec becomes a lowered document with `req` and `scenario` units, a purpose section, relations and unit origins. | `crates/vibe-dialect` |
| POLY-OPENSPEC-RULES | M | The edition's diagnostics for baseline specs. | `crates/vibe-dialect` |
| POLY-OPENSPEC-CHANGE | L | A change directory becomes a change: operations from the four delta sections, payload units, document roles, work items from `tasks.md`, pins from `vibe-change.toml`. Needs POLY-OVERLAY-DELTA for the operation types. | `crates/vibe-dialect` |
| POLY-OPENSPEC-ARCHIVE | M | Archived changes give space `closed` and the tombstones of renamed and removed requirements. | `crates/vibe-dialect` |
| POLY-OPENSPEC-CORPUS | M | The conformance corpus holds the six named cases and the tests read it. | `crates/vibe-dialect/tests` |

### POLY-SPECKIT: the edition `speckit/1.4` reads Spec Kit

Normative text: `PROP-083`. Needs the same as POLY-OPENSPEC.

| Capability | Size | Core | Owner |
|---|---|---|---|
| POLY-SPECKIT-LEX | S | The edition's own lexer: normalised lines, masked fences, HTML comments and front matter, `##` and `###` headings with line numbers. | `crates/vibe-dialect` |
| POLY-SPECKIT-SPEC | L | `spec.md` of a feature becomes a lowered document with stories, acceptance scenarios, functional requirements and success criteria. | `crates/vibe-dialect` |
| POLY-SPECKIT-QUESTIONS | S | Clarification markers and the clarifications section become questions of the feature's change. | `crates/vibe-dialect` |
| POLY-SPECKIT-TASKS | M | `tasks.md` becomes work items with `parallel`, `group` and `serves`. Needs POLY-OVERLAY-WORK. | `crates/vibe-dialect` |
| POLY-SPECKIT-CONSTITUTION | S | The constitution becomes a baseline document with `principle` units. | `crates/vibe-dialect` |
| POLY-SPECKIT-OTHER | S | Plan, research, data model, quickstart, contracts and checklists become plain lowered documents. | `crates/vibe-dialect` |
| POLY-SPECKIT-RULES | M | The edition's diagnostics. | `crates/vibe-dialect` |
| POLY-SPECKIT-CORPUS | S | The conformance corpus holds the six named cases. | `crates/vibe-dialect/tests` |

### POLY-OVERLAY: operations, pins, fold and closure on native documents

Normative text: `PROP-080`. Needs POLY-MODEL-DIGEST, POLY-MODEL-CHECK and the
base's ADV-SDD-CHANGE-READ-3 and ADV-SDD-CHANGE-WRITE-3 (the `vibe change`
command exists).

| Capability | Size | Core | Owner |
|---|---|---|---|
| POLY-OVERLAY-DELTA | M | `delta.toml` is parsed, validated, registered as format `change-delta`, and has its identity digest. | `crates/vibe-core` change module, `formats/` |
| POLY-OVERLAY-WORK | S | Work items accept `group`, `parallel` and `serves`. | `crates/vibe-core` change work |
| POLY-OVERLAY-MODEL | M | A native change with a delta and payload files is read into the change model. | `crates/vibe-requirements` |
| POLY-OVERLAY-PINS | M | Freshness per operation and per change; `vibe change pin`; `vibe change check` prints freshness and exits 1 on `stale`. | `crates/vibe-requirements`, `crates/vibe-cli` |
| POLY-OVERLAY-PLAN | L | `vibe change apply --plan-only` prints the fold plan with every refusal code. | `crates/vibe-requirements`, `crates/vibe-cli` |
| POLY-OVERLAY-APPLY | L | `vibe change apply` writes native documents, verifies the result and restores on mismatch. | `crates/vibe-requirements`, `crates/vibe-cli` |
| POLY-OVERLAY-CLOSE | M | `vibe change close` writes `closure.toml`. | `crates/vibe-requirements`, `crates/vibe-cli`, `formats/` |

### POLY-LINK: units of different dialects refer to each other

Normative text: `PROP-078` (relations), `PROP-079` (tombstones). Needs
POLY-MODEL-UNITS, POLY-DIALECT-SCAN, POLY-OPENSPEC-BASELINE,
POLY-OPENSPEC-ARCHIVE, POLY-SPECKIT-SPEC.

| Capability | Size | Core | Owner |
|---|---|---|---|
| POLY-LINK-STATE | M | `vibe units` shows each relation as `resolved`, `missing` or `void` with the heir. | `crates/vibe-requirements` |
| POLY-LINK-CHECK | M | `vibe check` reports `link-missing` as an Error and `link-void` as a Warning. | `crates/vibe-check` |
| POLY-LINK-CHANGES | M | `vibe change list|show|check` include the changes a dialect recipe found, with freshness from their pins. | `crates/vibe-requirements`, `crates/vibe-cli` |
| POLY-LINK-TRIALS | M | Acceptance trials 1, 2 and 7. | `crates/vibe-cli/tests` |

### POLY-WRITEBACK: vibe folds an OpenSpec change

Normative text: `PROP-081` (patching), `PROP-082` (fold specifics). Needs
POLY-OVERLAY-PLAN, POLY-OPENSPEC-CHANGE, POLY-LINK-CHANGES.

| Capability | Size | Core | Owner |
|---|---|---|---|
| POLY-WRITEBACK-PATCH | M | Text edits are applied to a source tree and verified by lowering again. | `crates/vibe-dialect` |
| POLY-WRITEBACK-OPENSPEC | L | The OpenSpec patch backend plans edits for `add`, `replace`, `remove`, `rename` and a new capability, with the edition's normalisation. | `crates/vibe-dialect` |
| POLY-WRITEBACK-PINS | S | `vibe change pin` writes `vibe-change.toml` for an OpenSpec change. | `crates/vibe-requirements`, `crates/vibe-cli` |
| POLY-WRITEBACK-APPLY | M | `vibe change apply` folds an OpenSpec change, moves it to the archive and writes the closure. | `crates/vibe-requirements`, `crates/vibe-cli` |
| POLY-WRITEBACK-TRIALS | M | Acceptance trials 3, 4, 5 and 6. | `crates/vibe-cli/tests`, `crates/vibe-dialect/tests` |

### POLY-PROCESS: the status of a change

Normative text: `PROP-084`. Needs POLY-LINK-CHANGES.

| Capability | Size | Core | Owner |
|---|---|---|---|
| POLY-PROCESS-DATA | S | The three standard processes as data. | `crates/vibe-dialect` |
| POLY-PROCESS-STATUS | M | `vibe process status --change <id>` with the report `vibe-process-status/1`. | `crates/vibe-requirements`, `crates/vibe-cli` |
| POLY-PROCESS-TRIAL | S | Acceptance trial 8. | `crates/vibe-cli/tests` |

## Order

```
POLY-COEXIST ─────────────────────────────────────────────── (independent)
POLY-MODEL ──┬─> POLY-DIALECT (seat) ──┬─> POLY-OPENSPEC ──┬─> POLY-DIALECT (slot, scan, mirror) ─┐
POLY-NAMES ──┘                         └─> POLY-SPECKIT ───┘                                      ├─> POLY-LINK ─┬─> POLY-WRITEBACK
ADV-SDD-CHANGE-* ──> POLY-OVERLAY ────────────────────────────────────────────────────────────────┘              └─> POLY-PROCESS
```

POLY-COEXIST, POLY-MODEL and POLY-NAMES can start at once. POLY-OVERLAY waits
for the base's change commands. The diagram is a summary: in the plan tree the
milestones have no dependencies of their own; every entry names the exact
entries and capabilities it needs, so work starts as soon as its own inputs
exist.

## Acceptance trials

The eight trials of `DESIGN.md` section 16. POLY-LINK-TRIALS covers 1, 2 and
7; POLY-WRITEBACK-TRIALS covers 3, 4, 5 and 6; POLY-PROCESS-TRIAL covers 8.

## Lead steps that are not entries

- After any entry that adds or changes a spec file or a `#[spec]` edge:
  `cargo xtask specmap` on the main tree, amended into the same commit.
- After an entry that registers a format: `cargo xtask codegen` needs
  `tools/jtd-codegen/jtd-codegen` in the worktree.
- After the engine entry (POLY-MODEL-ENGINE): `vibe reinstall` on the main
  tree, so the dependency copies follow the package source.
- At the close of each milestone, the lead marks `impl/done` the cross-cutting
  facts that several entries make true together and no single entry flips
  (for example PROP-081 RECIPE-IS-PURE, RECIPE-NEVER-FAILS), after reading the
  merged code and the passing tests. The list is `research/OPEN-FACTS.md`.
- Recording `upstream/` directories of the conformance corpus: allowed by the
  owner on 2026-11-30. It is the plan node `POLY-GATE-UPSTREAM-CORPUS` (kind
  `gate`, state `planned`, after POLY-OPENSPEC-CORPUS-2): run
  `bash campaigns/polyglot-platform-2026-11/research/record-openspec-upstream.sh`
  once from the repository root and commit the `upstream/` directories it
  writes. The script was tested on two synthetic cases. Entries that compare
  vibe's output with upstream output (POLY-OPENSPEC-CORPUS-3,
  POLY-WRITEBACK-TRIALS-4) depend on it; every other entry runs without it.

## Not in this campaign

See `DESIGN.md` section 17. Each item there needs its own later plan.

## Planner decisions

The owner may overturn any of these. Each one removed a question from an
entry.

- **Kinds.** Three new kinds, `req`, `scenario`, `principle`. Questions and
  tasks stay in the change model.
- **Recipes in the kernel.** The first two dialects are kernel code in the
  crate `vibe-dialect`. A package-supplied recipe is not planned before a
  third dialect.
- **Markdown form later.** The new attributes exist only in XML for now.
- **Queries read sources.** In the host project the mirror is never an input
  of a query.
- **The mirror is tracked.** It is committed like the boot artifacts.
- **No new field in `requirements-report`.** Kinds are shown by the new units
  report.
- **Unpinned changes are refused.** `vibe change apply` needs pins unless
  `--allow-unpinned` is given.
- **Pins of an OpenSpec change** live in `changes/<name>/vibe-change.toml`.
- **A Spec Kit feature is never folded.**
- **No upstream tool is started.** Conformance uses recorded outputs.

## Decomposition result (2026-11-30)

Every milestone went through decompose → skeptic → revise. All entries are in
`entries/`, indexed in `research/<MILESTONE>.entries.json`, with the skeptic's
problem list in `research/<MILESTONE>.skeptic.md` (or the combined
`POLY-COEXIST-NAMES` and `POLY-LINK-PROCESS` lists).

| Milestone | Entries | Problems found and fixed by the skeptic |
|---|---|---|
| POLY-COEXIST | 4 | 9 together with POLY-NAMES |
| POLY-NAMES | 3 | (above) |
| POLY-MODEL | 17 | 16 fixed, 1 split |
| POLY-DIALECT | 28 | 19 fixed |
| POLY-OPENSPEC | 16 | 20 fixed, 4 settled by the planner |
| POLY-SPECKIT | 15 | 9 fixed, 2 split |
| POLY-OVERLAY | 22 | 34 fixed, 1 added |
| POLY-LINK | 11 | 12 fixed together with POLY-PROCESS |
| POLY-WRITEBACK | 20 | 11 fixed, 1 split, 2 settled by the planner |
| POLY-PROCESS | 4 | (above) |
| **Total** | **140** | |

In the plan tree: node `POLYGLOT-PLATFORM` (order 25, beside
ADVANCED-ARCHITECTURE), ten phases, 53 capability groups, 140 atoms, and the
owner gate `POLY-GATE-UPSTREAM-CORPUS`. Every planner decision taken during the
run is in `research/PLANNER-DECISIONS.md`; facts that the lead marks done at
milestone close are in `research/OPEN-FACTS.md`. The briefs used are in
`research/*-BRIEF.md`.
