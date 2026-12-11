---
name: vibevm
description: Use whenever the user mentions vibevm, vibe install/update/check/show/outdated/registry/search/init/list/uninstall/mcp/skill/agentic/command, packages, skills, subskills, or the lockfile. Also when the user asks to create a new vibevm-managed project. The MCP server exposes lockfile-aware queries; query it before guessing about installed packages. `vibe skill` installs package-declared skills into agents; `vibe agentic …` + `vibe command` delegate reasoning tasks back to you to carry out.
---

# vibevm

This skill teaches you how to use **vibevm** — a CLI package manager
for spec-driven AI-assisted development. It covers only the package
manager's CLI surface and the MCP-server queries it exposes. Any
project-specific conventions (custom commit rules, write-ahead log
protocols, custom spec corpus, etc.) live elsewhere — see the last
section.

**The manual is a package.** When the fuller explanation of something
here is wanted — how the boot lane works, what a registry is, how to
publish — it is the `doc` package `org.vibevm.core/vibevm-docs`: install
its skill (`vibe skill install --skill vibevm-docs`), read a page with
the `read_doc` MCP tool, or serve it locally with `vibe doc serve`.
Nothing below depends on having it.

## First step — detect the situation

Check whether `vibe.toml` exists in the working directory.

- **Exists** → the directory is a vibevm-managed project. You can
  call `vibe install`, `vibe update`, MCP tools, etc. against it.
  See [Section B](#section-b--inside-a-vibevm-project).
- **Absent** → not a vibevm project. If the user wants to create
  one, see [Section A](#section-a--no-vibevm-project-here-yet).
  If they just want ad-hoc CLI access (`vibe search`, `vibe show
  config`, etc.), most read-only commands work without a project.

If the user explicitly says "create a vibevm project" / "set up
vibevm" / "I have a vibevm project" — trust them, skip the probe.

## Section A — no vibevm project here yet

To create one:

1. **`vibe init`** — scaffolds `vibe.toml` (project manifest with
   default registries) + an empty `vibe.lock`. It also writes a
   handful of starter files (`spec/boot/00-core.md`,
   `spec/boot/90-user.md`, `CLAUDE.md`, `AGENTS.md`, `GEMINI.md`).
   These starter files are **project conventions**, not load-bearing
   for vibevm itself — they're a template the project's owner can
   keep, edit, or delete. vibevm commands work the same way whether
   they're present or not.

   **`vibe init` writes no `[[registry]]` table**, and `vibe install`
   does not need one: it resolves through the registries configured
   for the machine. **Do NOT call `vibe registry add`** unless the
   user explicitly asked for a custom host — adding a redundant entry
   just slows resolves and confuses code review. One command does
   want a project-level entry today: `vibe outdated` refuses without
   one and says so. That is a known defect of `outdated`, not a
   missing step here — report it rather than editing the manifest to
   work around it.

2. **(Optional) `vibe install <pkgref> --assume-yes`** — install one
   or more packages from the configured registries. There is no
   required first package.

3. The project is now operational. Switch to Section B for further
   work.

### Happy path — typical bootstrap

The two-command shape an agent should use when the user asks to
"create a vibevm project with `<kind>:<name>`":

```
vibe init --invoked-by <agent>
vibe install <kind>:<name> --assume-yes --invoked-by <agent>
```

That is sufficient. No `vibe search`, no `vibe registry add`, no
environment variables. If the install fails with a real error
(see "Reading exit codes" below), report it back to the user
verbatim — do NOT improvise registry / index reconfiguration.

## Section B — inside a vibevm project

### Use the MCP server before guessing

The vibevm MCP server is registered as `vibevm` in your MCP config.
The lockfile is canonical — query the server rather than inferring
package state from filenames or commit history.

Tools:

- **`plan_manifest_migration(...)`** — plan supplied TOML text with explicit
  profiles/recipe. Returns in-memory edits, questions or refusal without
  reading/writing a project or invoking providers. Inspect the exact plan
  before separately authorized application.
- **`manifest_migration_operation(...)`** — apply, inspect or recover one
  authored manifest within the server's independently configured
  project/file/recovery-store grant. Payload paths grant no authority.
  Inspect reported effects, uncertainty and residue; refusal does not
  imply that earlier effects were undone.
- **`list_tools()`** — the registry of what this project lets you RUN:
  every `[[binary]]` an installed package declares (a PATH-facing
  executable) and every `[[mcp_server]]` (an agent-facing server), each
  with its declaring package and the author's own description. Takes no
  arguments. A project with nothing installed returns an empty list, not
  an error.
- **`tree()`** — the project's package tree: the same document
  `vibe tree --json` prints (package-tree schema v1) without the CLI
  `ok`/`command` keys — every locked package, its effective boot load
  type and why, its source and provenance, the boot lanes and
  diagnostics. Takes no arguments; read-only.
- **`lifecycle_run(phase)`** — execute the canonical default lifecycle from
  `validate` through the named phase using VibeVM's algorithmic engine. The
  server fixes offline/install policy for its whole session; there is no
  per-call path, force, provider, model, resume or clean override. Ordinary
  algorithmic rows run locally. An agent row parks without an API/provider
  call and returns a successful generated report with a durable delegation;
  call `lifecycle_tasks()`, complete the exact task, then call
  `lifecycle_run` again with the same phase. Send `_meta.progressToken` with the
  call to receive `notifications/progress` (each carries the `vibe-progress-event/1`
  event under `_meta["org.vibevm/progress-event"]`). Send `notifications/cancelled`
  with the call's id to stop it at the next safe point; the response then starts
  with `cancelled:` and still carries the report.
- **`lifecycle_tasks()`** — read the exact durable hosted-agent handoff for
  this selected workspace node. It takes no arguments and returns generated
  structured status `absent`, `idle`, or `parked`; a parked result carries
  each exact bounded UTF-8 task document in lifecycle order. Complete the
  task(s), then call `lifecycle_tasks()` again to observe the transition. The
  tool is read-only, creates no lifecycle state/lock, enumerates no outbox and
  never calls an LLM provider.
- **`requirements_query(address_prefix?, limit?, relations?)`** — read bounded
  requirement metadata for the selected workspace node: full `spec://…#fact`
  addresses, authoring status, separately recorded consumer adoption, and —
  only when `relations=true` — current/carried specmap relation provenance.
  It returns no fact prose, recommendation, ranking or next task. The tool is
  algorithmic and read-only: no sync, project write, provider or LLM call.
- **`units_query(address_prefix?, kind?, space?, key?, limit?)`** — list the
  units that have a kind (`req`, `scenario`, `principle`, `prop`, `design`,
  `guide`) in this project and in the packages its lock selects: address,
  kind, key, label, parent, space (`baseline`, `change`, `closed`), digest
  and relations with their state. It returns the `vibe-units-report/1`
  document, the same one `vibe units --json` prints, and no unit text. Ask
  `space="baseline"` for what is in force now. Read-only: no sync, project
  write, provider or LLM call.
- **`coverage_query(change?, prefix?, evidence?)`** — supply exactly one change
  name or `spec://` address prefix. Optional evidence names a regular file by
  its portable path relative to the server project root. Returns the same
  read-only `vibe-coverage-report/1` document as `vibe coverage --json`.
- **`change_query(mode, id?, ids?)`** — read authored changes of the
  selected workspace node (PROP-071): `list` names every change, `show`
  returns one change's digests, documents, work items and origin drift,
  `check` reports whether each change still matches the installed origin
  bytes. It returns the same document `vibe change ... --json` prints. The
  tool is read-only: no sync, install, project write or network.
- **`change_review(id, against?, with_coverage?, format?)`** — review one change in the
  server project. Omit `against` for the working tree or supply a Git ref for native
  replay. Set `with_coverage=true` to include coverage rows and their snapshot.
  `format="json"` (default) returns the CLI report; `"markdown"` returns only its PR text.
- **`process_status(change, with_gates?)`** — read artifact states for one open
  change without writing any files. The text is the JSON printed by `vibe
  --json process status`. A process with declared gates, or `with_gates=true`,
  returns `vibe-process-status/2` with a `gates` array; otherwise the report
  is `vibe-process-status/1`.
- **`query_package(name)`** — returns the lockfile entry for an
  installed package: kind, name, version, content_hash, registry,
  source_url, source_ref, resolved_commit, files_written, features,
  subskills_active (with delivery + describes), top-level describes
  PURL, language.
- **`configuration_preview(package, input?)`** — describe one ordinary
  flow's configuration (one exactly-one choice plus one required boolean)
  for a compulsory `<group>/<name>` requirement of this project, read from
  its own local-directory registry. Without `input` it returns the
  description and the open questions; with `input` (`selections`: group →
  member, `parameters`: id → boolean) it also returns the resolved features
  and parameters. Read-only: it installs, solves and authorises nothing,
  and refuses any definition or project shape outside that narrow slice.
- **`configuration_preview_v2(protocol, package, input?)`** — the same
  read-only preview for a flow declaring one bounded integer parameter, one
  parameter preset and one choice. `protocol` is always
  `vibe-ordinary-integer-preview/2`. It returns the bounds, the preset and
  the choice members; with `input` (`profile` naming the declared preset,
  `selections`, integer `parameters`) it also returns the effective integer
  values.
- **`read_subskill(package, subskill_path)`** — returns the textual
  content of an active subskill's files. For `lazy-pull` deliveries,
  reads from the package cache; for `eager` / `lazy-push`, reads
  from the project tree.
- **`materialise_subskill(package, subskill_path, force?)`** —
  promotes a `lazy-pull` subskill into the project tree on demand.
  Refuses to overwrite existing files unless `force=true`.

- **`where_context`** — locate the editable source of a phrase or file:line.

Traceability over the code↔spec map (the map is built fresh on every
call; the three are read-only):

- **`query`** — FIND nodes by flat, AND-joined filters (`uri`,
  `symbol`, `kind`). The grep-like floor: "every `fn`", "the spec
  unit at this address".
- **`explain(target)`** — look at ONE target's one-hop subgraph. The
  canonical "which test verifies this rule?" lookup.
- **`select(where)`** — RELATIONAL queries over the graph. `where` is
  predicates joined by spaces: `uri:` / `symbol:` / `kind:` (the same
  filters as `query`), `scope:` (a `spec://` prefix), `has:<verb>` /
  `lacks:<verb>` (an edge does/does not touch the seed), and
  `depth:<0..3>` (an undirected walk; seeds stay at `d0`). Reach for
  `select` over `query` when the answer needs the edges: e.g.
  `lacks:verifies` (spec rules with no verifier), `uri:… depth:1` (a
  rule's implementers and one hop around them).

Documentation travels in that same map — a page that cites a rule is a
`documents` edge into it — so `explain` answers "where is this rule
explained" with no new tool. Reading the page is the one thing the map
cannot do:

- **`read_doc(address, format?, lang?)`** — one page of a documentation
  package (kind `doc`) by its `spec://<group>/<name>[@<version>]/<document>`
  address. `format` is `md` (default; each cited rule's current text
  substituted in — what you want to READ) or `xml` (the addresses kept —
  what you want if you will resolve them yourself). `lang` looks for the
  adaptation published as `<name>-<lang>` and falls back to the source,
  saying which language came back. Both projections carry the same `pNN`
  block numbers the website shows, so `…/<document>#p12` means one block
  everywhere. The usual shape is `explain` to find the page, `read_doc`
  to read it.
- **`read_spec(address, expand_embeds?)`** — one spec section by its
  `spec://<group>/<name>[@<version>]/<document>[#anchor]` address, read from
  the version `vibe.lock` selects. Returns `package`, `version`, `file`,
  `format`, `disposition`, `sha256` and `text` — the object
  `vibe show section --json` prints. Use it instead of guessing a
  `vibedeps` path.

Workflow sessions (workspace-bound delivery transitions and read-only checks):

- **`workflow_start(track, creation_key, control_level?, storage?, destination?, request?)`** —
  create or replay a workflow session within the granted workspace.
- **`workflow_next(session, ack?, issued_generation?, evidence?, verdict_input?, adopt_import?, commit_digest?, destination?)`** —
  read, acknowledge, or advance the outstanding workflow step, or adopt an
  imported snapshot.
- **`workflow_decide(session, step, issued_generation, actor?, confirm_digest?, proof?)`** —
  submit the human decision proof over an exact effect manifest for a pending
  gate.
- **`workflow_move(session, to, step, issued_generation, destination?)`** —
  relocate a committed workflow session between storage destinations.
- **`workflow_status(session, destination?)`** — read a committed workflow
  session without advancing it (read-only).
- **`workflow_diagnose(domain?)`** — inspect workspace evidence without starting a
  session (read-only).
- **`workflow_slop(auto_control?, baseline?, scope?)`** — compare workflow
  telemetry without changing the workspace (read-only).

If the user asks about installed packages — what's installed, what
version, what features are active, what files a package contributed
— call `query_package` first. Don't infer.

If you need to know what you can *invoke* — which discipline gates,
type oracles or servers this project brought — call `list_tools`. The
session's boot lane already tells you which language guides the project
follows; it does not tell you what they shipped that runs.

### The discipline servers (per-language MCP, PROP-027)

The discipline toolchain and the agentic type oracle no longer ride
THIS server: each language ships its own standalone MCP server as an
`mcp`-kind package — `mcp:org.vibevm/rust-ai-native-mcp` (18 tools) and
`mcp:org.vibevm/typescript-ai-native-mcp` (17 tools): the whole
discipline command surface (init, floor, the conform and specmap
gates, trace, test-gate, tripwire, health, fast-loop, codemod) plus
`tcg_validate` / `tcg_scope` / `tcg_complete` / `tcg_type` /
`tcg_bench` over a persistent language-service session. Consult
`tcg_validate` with `content` BEFORE writing an edit — checking a
hypothetical overlay costs less than one red gate run, and the answer
carries the gate's own findings flagged against the frozen ratchet.

If those tools are not mounted in this session, the wiring is one
command away: `vibe install mcp:org.vibevm/<language>-ai-native-mcp`
(`<language>` = `rust` | `typescript`; the exact pin pulls the
matching stack), `vibe bin build <language>-ai-native-mcp`, then
`vibe mcp install` — the server registers as a vibevm-managed entry
launching the slot artifact directly; no vibe in the runtime path.

### Project conventions are out of scope here

A vibevm project may carry its own additional disciplines (write-
ahead-log protocols, commit-message rules, spec corpus,
PROP/FEAT documents, etc.). Those are NOT part of this skill — they
live in:

- The project's own `CLAUDE.md` / `AGENTS.md` / `GEMINI.md` (if
  present — read those before acting; they're how the project's
  owner expresses local rules).
- Additional skills installed in the project's `.<agent>/skills/`
  or your user-level `~/.<agent>/skills/` dirs.
- Specific packages installed via `vibe install` (for example,
  `flow:wal` ships a write-ahead-log protocol; a project that
  installed it has opted into that protocol; one that didn't,
  hasn't).

If you see custom conventions in the project (new files in `spec/`
you don't recognise, references to a protocol in CLAUDE.md, etc.),
follow what's documented there. This skill doesn't impose any
particular workflow on the project.

## Agentic commands — vibevm composes the instruction, you execute it

vibevm carries stable, algorithmic knowledge of its own domain — the
spec-driven model, the package and dependency rules, the discipline. For a
task that needs reasoning, it puts that knowledge to work: it composes a
precise, domain-grounded **instruction** and hands it to you to carry out.
Two things make this the right division of labour, not a hand-off of
drudgery:

- **In agent mode you are the better executor.** You hold the live
  context, the tools, and the conversation with the user, so you are best
  placed to act on a complex instruction.
- **vibevm's instruction is worth trusting.** It is grounded in vibevm's
  algorithmic domain knowledge rather than improvised, so it is more
  informative and more reliable than a prompt written from scratch. Treat
  it as the authoritative description of the task and follow it.

These are the `vibe agentic …` commands. The protocol is two steps:

1. Run a producer, e.g. **`vibe agentic explain`**. It does NOT produce
   the answer — it parks an instruction and tells you to fetch it. (It
   writes only `.vibe/agentic/command.md`; nothing else.)
2. Run **`vibe command`**. It prints the parked instruction to stdout and
   clears the slot. **Read that instruction and carry it out yourself** —
   it is a task *for you*, not a report to echo back verbatim. When the
   slot is empty it prints `no pending command` and exits 0.

Example: `vibe agentic explain` parks "explain this project in at most
three paragraphs from README.md + vibe.toml". After `vibe command`, do
exactly that and answer the user.

There is **no automatic write-back** — vibevm does not see your result.
If the result should reach vibevm, that is your call to arrange with a
follow-up command; vibevm will not wait for one.

### Two ways to reach these — pick by situation

- **One-shot CLI** (`vibe agentic explain`, then `vibe command`):
  stateless, one process per call. Best when you touch vibevm once and
  move on — e.g. scanning a directory of many vibevm projects for a quick
  fact. Per-call state does not survive.
- **MCP server** (the `vibevm` server's `agentic_explain` tool): the
  instruction comes back inline in the tool result — no file, zero
  latency, session persists. Best when you are working inside one project
  for a while. If the `vibevm` MCP server is registered, prefer its
  `agentic_explain` tool over the CLI two-step.

## Installing package skills into agents — `vibe skill`

Packages can ship **skills** for coding agents (declared in a package's
`[[skill]]` manifest table). Installable kinds: `flow`, `feat`, `stack`, `tool`, `mcp`, `lang`, `doc`, `app`, `remap`, `repo`. Data-only `repo` and `remap` packages cannot carry skills. `vibe skill`
projects the skills declared by the project and its installed packages
into agents' own skill directories (`.<agent>/skills/<name>/`). This is
vibevm's **standalone mode** — no LLM required.

- **`vibe skill list`** — what skills are declared and where they'd land.
- **`vibe skill install [--agent <a>] [--scope project|user|both] [--skill <name>] --assume-yes`**
  — project them. Default: every declared skill into every
  skill-supporting agent (Claude Code, OpenCode, Codex). Idempotent.
- **`vibe skill uninstall …`** — remove only vibevm-projected skills.

## Common — applies to both sections

### Non-interactive invocation: always pass `--assume-yes`

You are running vibe through an agent harness, not at a real terminal.
`vibe install` and `vibe uninstall` show the plan and then prompt the
operator to confirm; without a TTY they exit with code `1` and the
message:

```
error: no TTY available for confirmation; re-run with `--assume-yes` to apply this plan non-interactively
```

The plan IS printed before that error, which can be misread as success.
**It is not success — exit code is 1 and nothing was written to disk.**

Always pass `--assume-yes` (alias `--yes`) on every `vibe install` /
`vibe uninstall` invocation. The plan still prints; the prompt is
skipped; the command runs to completion. Same flag for both commands.

### Reading exit codes

`vibe` exits with `0` on success, non-zero on failure. The output
preceding the prompt or the report is **not** a status indicator on
its own — read the exit code (or the `error:` prefix in the last
output lines) before declaring victory. `error:` in the last line is
always a failure even if a plan / partial report was printed earlier.

### `vibe search` is optional discovery

`vibe search <query>` walks per-registry index servers (PROP-005).
On a fresh machine the index URLs are usually unset (`VIBEVM_INDEX_URL_<R>`
is empty) and `search` returns "0 searched, N without index URL".
**This is expected, not an error, and does not block install.**

If you already know the pkgref (`flow:wal`, `stack:rust-cli`, etc.)
go straight to `vibe install <kind>:<name> --assume-yes`. The install
path resolves through the configured `[[registry]]` entries directly
via git — it does not consult the index. The index is a discovery
optimisation, not a runtime dependency.

Do not "fix" empty search results by adding new registries, setting
fictional `VIBEVM_INDEX_URL_<R>` values, or otherwise mutating the
project's configuration.

### `vibe --help` is the source of truth for the CLI

The vibevm CLI evolves between releases. Before suggesting **any**
vibe command, run `vibe <subcommand> --help` and read the actual
current surface. Do not invent flags from training data — they
will be wrong.

Frequently relevant subcommands (all of them have flags worth
checking via `--help`):

- `vibe init` — scaffold a new project (Section A entry point).
- `vibe install <pkgref> --assume-yes` — install one or more packages.
  `--assume-yes` is mandatory in non-TTY runs (see above).
  `vibe install` with no pkgref reads `vibe.toml` `[requires]` and
  installs every entry — the cargo `cargo build` shape.
- `vibe uninstall <pkgref> --assume-yes` — symmetric to install.
- `vibe update <pkgref>` / `vibe update --all` — version-bump within
  the lockfile's root constraints.
- `vibe outdated [--json]` — preview upstream-newer versions.
- `vibe check [--quiet] [--json]` — spec-consistency linter.
- `vibe show effective | config | features | subskills | purls`
  — pure inspection.
- `vibe list [--kind] [--verbose]` — what's in the lockfile.
- `vibe search <query>` — optional discovery (see above; safe to skip).
- `vibe registry list` — inspect registries. Do **not** call
  `vibe registry add` / `set-mirror` / `remove` unless the user
  explicitly asked for it; `vibe init` already wires the defaults.
- `vibe registry vendor | sync | publish` — operator-driven registry
  CRUD; reach for these only on explicit request.
- `vibe mcp install | upgrade | uninstall | status | serve` —
  agent integration. Use `--scope project|user|both` and
  `--what mcp|skill|both` to control where and what.
- `vibe skill list | install | uninstall` — project package-declared
  skills into agents (standalone mode). `--assume-yes` in non-TTY runs;
  `--agent` / `--scope` / `--skill` narrow the target.
- `vibe agentic explain` then `vibe command` — delegated reasoning: the
  first parks an instruction, the second prints it for you to carry out
  (see the agentic-commands section above). No auto write-back.

### Pass `--invoked-by <agent>` (recommended)

vibevm stamps a top-level `invoked_by` field on every JSON envelope
for log / telemetry attribution. Pass `--invoked-by <YOUR-AGENT>`
on every CLI invocation:

- `--invoked-by claude-code`
- `--invoked-by claude-desktop`
- `--invoked-by cursor`
- `--invoked-by opencode`
- `--invoked-by codex`

Or set `VIBE_INVOKED_BY=<your-agent>` once for the session — the
CLI reads it whenever the flag is absent. The flag wins on
conflict.

This is **not** required for the commands to function — without
it, envelopes simply have no `invoked_by` field. But the operator
relies on attribution to track which agent proposed which change,
so pass it whenever you can.
