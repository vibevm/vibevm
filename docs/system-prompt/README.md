# The cache-stable system prompt — a guide

**For whom:** a developer who wants their project's standing instructions to
reach a coding agent, or an API caller, without the agent re-reading the boot
lane every session — and who wants to know exactly what that does and does
not buy.

**How verified:** every command below runs offline on this repository's own
test suites; the whole scenario is
[`campaigns/sys-prompt-2026-11/accept.sh`](../../campaigns/sys-prompt-2026-11/accept.sh),
which runs in a network-isolated sandbox with every `vibe` call under
`strace -e trace=connect`. Claims that were **not** measured are marked
**“not measured here”** with the reason. No number below comes from a
provider's bill. One exception, and it says so wherever it appears: the Claude
Code delivery and cache rows were measured against a live model on 2026-11-10
(Claude Code 2.1.322, Linux, print mode) — the record is
[`campaigns/sys-prompt-2026-11/live/RESULTS.md`](../../campaigns/sys-prompt-2026-11/live/RESULTS.md),
and the scope of each number travels with it.

Design record: `spec://org.vibevm.core/vibevm/common/PROP-076#root`.

---

## 1. What it is

A vibevm project's boot is a lot of text. Measured on this repository
(2026-11-10): the compiled lane `vibevm/vibespecs/boot/STATIC.xml` is 251,817
bytes, the entrypoint `AGENTS.md` 27,069, and the eight files `INDEX.md` names
57,894 together — **336,780 bytes** of boot material, of which the lane alone
is **74.8%** and the lane plus the entrypoint **82.8%**.

Most of that changes only when packages, authored boot sources or your own
frame change. So `vibe` generates it once, as bytes that are a pure function
of their inputs:

| Artifact | What it holds | Who reads it |
|---|---|---|
| `vibevm/vibespecs/boot/SYSTEM.md` | your frame, then the entrypoint with its managed block replaced by the transport contract, then the compiled lane | an API caller, in an instruction role |
| `vibevm/vibespecs/boot/AGENT-LANE.md` | the compiled lane, then every unconditional `INDEX.md` file, each wrapped in a marker pair | a coding agent's own system/developer slot |
| `vibevm/vibespecs/boot/SYSTEM.meta.json` | the input witnesses, the segment map and the continuation plan | `vibe`, for freshness; never sent to a model |

That 82.8% is the prefix, so on this repository it is **about 278 KB** — the
exact figure depends on your own frame, which is an input. The agent lane,
composed from the same tree, is **312,345 bytes**: 309,711 of file bodies
across nine segments plus 2,634 of marker lines.

**The agent lane is not the prefix minus a segment.** `SYSTEM.md` is for a
runner with no base prompt of its own, so it carries your frame and the
entrypoint. The agent lane goes into a harness that has already loaded the
entrypoint itself, so it carries neither — and it carries the live `INDEX.md`
files, which the prefix deliberately does not.

**The live part stays live.** No `INDEX.md` row's bytes are ever frozen into
`SYSTEM.md`, however unconditional the row. The sidecar holds a *plan* — the
rows' identity, order and conditions — that a runner executes per request by
reading the current files, and `vibe agent` recomposes the agent lane at every
launch. Editing `vibevm/vibespecs/boot/90-user.xml` therefore leaves the
prefix current and costs no rebuild.

**`SYSTEM.md` alone is not a session.** A caller that sends it and nothing
else gets an explicitly incomplete boot. Obligations your entrypoint states
beyond reading files — resolve a local context, read a plan, consult a
campaign document — are not discharged by generation and are not reported as
discharged.

## 2. Opting in

Write one file:

```
vibevm/vibespecs/boot/SYSTEM-TEMPLATE.md
```

Its presence is the entire opt-in. A copyable starting point with the rules
in it is [`SYSTEM-TEMPLATE.example.md`](SYSTEM-TEMPLATE.example.md).

- **No template** → no generation and no change whatsoever to your boot.
  `vibe install` behaves byte-for-byte as it does today. That is what makes
  this feature free for a project that does not want it.
- **An empty template** → opt in with no frame of your own; the prefix is
  the entrypoint export plus the lane.
- **`vibe` never creates, overwrites or deletes your template.**
- **Opting out** is deleting it. The next install removes exactly the three
  generated artifacts and the ignore file it wrote, and touches nothing else
  in that directory.

The template is **text, not a program** — see the example file for the full
list of what has no effect.

### The artifacts are not committed

`vibe` writes `vibevm/vibespecs/boot/.gitignore` covering the three
artifacts and itself. The repository root's `.gitignore` is never touched —
that file is yours.

The prefix is a deterministic function of committed inputs, so a committed
copy would duplicate ~280 KB the repository already holds, in a file no
human can usefully merge, and would let a stale copy be committed and then
believed. `vibe check` reports a **git-tracked** generated prefix as an
error, naming the path and `git rm --cached`.

`STATIC.*` and `INDEX.md`, two generated files in the very same directory,
keep the opposite rule for the opposite reason: a session whose only tool is
a file reader must be able to boot from a fresh clone. Every consumer of a
*prefix* is a program already running `vibe`.

## 3. `[system_prompt]` — the manifest table

Everything that is not text goes in the node's own `vibe.toml`. Every member
is optional, and omitted when absent, so an existing manifest serialises
byte-identically.

```toml
[system_prompt]
entrypoint = "AGENTS.md"   # or "CLAUDE.md", "GEMINI.md", or false
lane_form  = "verbatim"    # the only accepted value in this version
recipe     = 1             # pins the transport-contract text
host       = "portable"    # or "linux" | "windows" | "macos"
target     = ["linux", "windows"]   # default: every operating system

[system_prompt.harness.claude]
delivery = "launch"        # "launch" | "read"  ("import" is refused, §6)

[system_prompt.harness.codex]
delivery = "launch"
doc_max_bytes = 262144     # the Codex limit this project is built for
```

A bad value fails **deserialisation**, naming the field as a TOML path — it
never silently defaults. `lane_form = "projected"` refuses as reserved
rather than behaving as verbatim; an `entrypoint` outside the closed set
refuses while naming all three legal spellings; `target = []` refuses,
because an empty selection and an absent key mean opposite things.
`[system_prompt]` with no `SYSTEM-TEMPLATE.md` beside it is a refusal too.

### `host` and `target` are two different questions

They cannot be one key, and the case that proves it is ordinary: a Linux
workstation building Windows software.

- **`host` is where the agent runs.** It governs the existing
  `when = "os:<name>"` gate, which has always meant the session's own
  operating system. `"portable"` (the default) keeps such a row in the gated
  continuation band, evaluated per session against an *explicitly supplied*
  target. A **fixed** host resolves them at build time — the matching row is
  baked into the artifacts, the others are dropped — so the gated band is
  empty and `vibe prompt prepare` needs no `--session-target`.
- **`target` is what the product is for.** It selects
  `when = "target:<os>"` rows, which are a property of the project and never
  of a session, so they are **always** resolved at build time and never reach
  a gated band. An absent `target` selects every operating system, so adding
  the spelling changed no existing project's boot — on this repository, not
  one byte of `INDEX.md`.

A baked host OS is not “environment detection”: the name is read from your
own manifest, exactly like `entrypoint`. Nothing about the generating machine
is observed.

**A host mismatch warns and continues.** When the operating system you are
running on differs from a fixed `host`, you get one line naming both and
saying what the prefix carries —

```
note: `[system_prompt] host` declares `windows` and this session runs on `linux`, so the prefix bakes in the `os:windows` continuation rows and carries none for `linux`; it is served as declared rather than refused
```

— from `vibe prompt check` and from `vibe prompt prepare`, in the human
report and in the `warnings[]` of both `--json` documents, and from
`vibe agent` as a stderr note before your harness starts. **Nothing
refuses**, and the exit status is untouched: `check` is still `equal` and
`prepare` still hands back every band. Refusing would leave a
cross-platform worker unable to read its own project's instructions.

Three cases are silent, each for its own reason. `host = "portable"` and an
absent `host` are the same value and carry no host decision, so there is
nothing to differ from — a project that sets neither key never sees this
line. An OS equal to the declared one is the expected state. And a platform
this build does not name says nothing at all, for the same reason an unknown
session gate never becomes `true`. On `vibe prompt prepare`, a
`--session-target os=<name>` you supply **is** your statement of the
session's OS and is what the line is measured against; it still decides the
gated band on its own.

`vibe check` does **not** carry this finding. It reports what is wrong with
the project, and which machine you are sitting at is not a property your
collaborators share.

## 4. The commands

| Command | What it does |
|---|---|
| `vibe prompt build [--node <rel>]` | regenerate the three artifacts through the one boot transaction, and print one summary line |
| `vibe prompt check [--node <rel>] [--json] [--model-window <bytes>]` | compare the current inputs with the published artifacts; read-only |
| `vibe prompt prepare --json [--session-target os=<name>]` | one request's materials: bands P, U and G **separately**, with observed digests and the recommended cache breakpoints |
| `vibe prompt capture [--json] [--with-text] [--task <text>] [--usage <file>]` | the request envelope an API runner sends: which band in which role, in what order |
| `vibe prompt path [--part lane\|system] [--json]` | the absolute path of a generated artifact |
| `vibe prompt flags --harness <kind-or-launcher>` | ready-to-paste launch flags — flags only, never a program; a harness whose carrier is an environment variable gets its assignments first, one line each, and the flags last |
| `vibe prompt types [--node <rel>] [--path <dir>] [--check] [--json]` | write generated Claude subagent types, or check their freshness without writing |
| `vibe agent <launcher> [--] [args…]` | compose the lane, check the mode constraints, and start the harness with it |

### Generated Claude subagent types

For an opted-in node, `vibe prompt types` writes two definitions under
`.claude/agents/`. `vibe-worker` carries a fixed full-context worker preface
followed by the same composed lane bytes the parent launch uses.
`vibe-executor` carries only `rules/worker.md` from the locked installed
`org.vibevm.world/working-rules` package, never the project lane. If that package
body is unavailable, the report says so rather than substituting project boot.
Executor packets still need `##subagent-quiet-clause`: the type body does not
prevent Claude Code from supplying its own project memory.

`vibe agent claude` refreshes these definitions before exec. A soft launch or
an opted-out launch with a selected node withdraws only the vibe-generated
lane-bodied worker definition, so an older lane does not remain active.
The executor definition and ignore file stay. Authored files without vibe's
generated marker are never overwritten or removed; launch reports a warning
and continues if types cannot be refreshed.

The generated `.claude/agents/.gitignore` ignores itself and `/vibe-*.md` only
inside that directory. Vibe never edits the repository root `.gitignore` for
these types, and refuses publication if the nested ignore file is foreign.
`vibe prompt types --json` emits the `vibe-prompt-types/1` report.
`--check` writes nothing and exits non-zero for stale, missing or foreign type
files; current and unavailable outcomes alone succeed.

Claude Code discovers types at session startup: definitions written during an
existing session take effect in the **next session**. Do not combine
`--worker-prefix` with either generated type: it would deliver the lane twice
to `vibe-worker`, and would give `vibe-executor` the lane it must not receive.

Generation also happens inside `vibe install`, `vibe reinstall` and the
format-change and staged-publication paths, for every node that has opted
in. Nothing is generated at session boot: boot stays pure file reading.

Every build ends with one line naming what happened and where —
`system prompt: rebuilt → <path> (<size>), lane → <path> (<size>)` or
`system prompt: unchanged → <path>` — and a project that has not opted in
says so rather than staying silent.

**`vibe check` carries the verdict too, under the `system_prompt` check id.**
You do not have to know to run `vibe prompt check`: a stale, missing or
unverifiable prefix shows up in the ordinary report, with the exact
`vibe prompt build` that resolves it. A project with no authored
`SYSTEM-TEMPLATE.md` and no leftover artifact is **not reported at all** —
the feature stays invisible to a project that does not want it. Severity is
a **warning**, because a prefix is fully derivable from committed inputs by
one command and nothing but a program already running `vibe` reads it; a
caller who needs a hard gate uses `vibe prompt check`'s non-zero exit. The
one **error** is a generated artifact git tracks, which is the single state
the no-tracking rule exists to prevent.

### `check` and `prepare` are effect-free

Neither writes a product, cache, profile or config file; neither opens a
network connection; and neither hands control to an effectful compile
provider to recompute freshness. `check` reaches no analysis entrypoint at
all: it compares the sidecar's witnesses against the **committed** `STATIC.*`
and the digest of the committed `INDEX.md`. Measured 50–80 ms warm on this
repository. (Whether that committed lane is itself behind its own sources is
`vibe install`'s question, not the prefix's.)

One effect remains, and is stated rather than hidden: the
“is this artifact git-tracked?” question is asked by spawning `git ls-files`,
only where a `.git` entry exists, and “cannot tell” is reported as unknown
rather than as clean.

`prepare` **refuses** a stale artifact with the exact `vibe prompt build`
that fixes it, rather than rebuilding one — a command that promises no writes
does not write. `vibe prompt check` exits non-zero on any verdict but
`equal`, so a wrapper cannot read a stale prefix as current.

### `vibe agent` and named launchers

A harness **kind** (`claude`, `codex`, `opencode`, `qwen`) is the flag dialect
and the delivery rules. A **launcher** is a name bound to a kind and to the argv that starts
it, and it lives in your **user** configuration only —
`<settings>/agents.toml`:

```toml
[launchers.claude2]
kind = "claude"                  # the closed set of kinds
command = ["claude2"]            # an argv *prefix*, so a wrapper may carry its own flags
config_dir = "~/.claude2"        # optional: where that harness keeps its session logs
harness_version = "0.168.0"      # optional: a version you verified yourself
```

`vibe agent claude2 [args…]` resolves the launcher by name, takes its flags
from its kind, and execs `command` + flags + your own arguments. The
built-ins `claude`, `codex`, `opencode` and `qwen` always exist, and a user
launcher of the same name **overrides** the built-in — which is how a personal wrapper takes over
the plain name. Any number of launchers may share a kind: two Claude Code
launchers with different `config_dir`s are ordinary configuration.
`vibe agent list` prints each one's name, kind, command, config directory and
**source** — built-in, or the exact user-config path.

**A project manifest that names a launcher is a refusal.** A repository must
not choose which program runs on a contributor's machine.

`config_dir` exists for one reason: a wrapper that sets `CLAUDE_CONFIG_DIR`
internally makes the log directory unknowable from outside, and the cache
diagnostics read those logs. Absent it, `vibe` takes the directory from the
environment, then the kind's default; when it is still unknown the
diagnostics say so rather than guessing a path and reading someone else's
logs.

**A project that has not opted in still launches.** With no
`SYSTEM-TEMPLATE.md` there is no lane, so `vibe agent <launcher>` passes no
slot flag at all: it prints one note saying the project has not opted in and
that the harness starts unchanged, then starts it with your own arguments —
and the agent boots the classic way, reading the files its instruction file's
block names. A slot flag of your own is then no conflict, because there is
nothing of ours beside it. `vibe prompt flags` in such a project is still a
refusal: there is nothing to print.

### Every agent launches softly

**`vibe agent` never leaves you without a session because *vibe* could not
deliver the lane.** A launcher's job is to start a program. When safe
delivery is impossible the harness starts with **no** slot flag and **no**
carrier — the classic boot, which every project supports because the router
reads the files when it finds no markers — behind one loud warning naming
the reason and the exact command that fixes it:

```
warning: vibe cannot deliver this project's boot lane to `codex`, so the harness starts
WITHOUT it and the agent reads its boot files from disk — the classic boot the managed
block's router already handles.
warning:   reason: this machine's Codex is 0.168.0 and vibe verified the launch carrier on 0.167.0 only. …
warning:   fix: check this version offline with `codex debug prompt-input`, … and then say so with `[launchers.codex]`'s `harness_version = "0.168.0"`; …
warning: `--quiet` does not suppress this: it is about what the agent receives, not about what vibe says.
```

| What happened | What `vibe agent <launcher>` does |
|---|---|
| The prefix build failed | soft launch; the older lane on disk is **not** passed |
| The lane file is absent after that build | soft launch |
| The lane is **stale** after that build | soft launch — the bytes on disk are not this node's current lane |
| This directory is not a vibe project | soft launch |
| Your Codex is a version vibe has not verified | soft launch |
| `harness_version` is not a version number | soft launch |
| No prompt-base set for your installed OpenCode | soft launch — there is no fallback to another version's base |
| That set is **not verified**, or is not what its provenance claims | soft launch — a guessed base replaces the harness's own instructions, silently |
| vibe cannot learn which OpenCode this launch would start, or which model it would use | soft launch |
| Any kind's carrier precondition fails | soft launch |
| The project has not opted in | starts unchanged, with a **note** — nothing to deliver is not a failure |
| `delivery = "read"` for this kind | starts unchanged, with a **note** — the router is doing the work by design |
| A project manifest names a launcher | **refusal** — a repository must not choose which program runs on your machine |
| An unknown launcher name | **refusal** — vibe does not know which program to start |
| Your own slot flag, while vibe is delivering | **refusal** — two system prompts in one slot is a session nobody chose |
| Your own `--agent`, while vibe is delivering to OpenCode | **refusal** — it selects an agent whose `system` is not the one carrying the lane, and nothing reports that |

**`--quiet` does not suppress the warning.** `--quiet` asks for less
narration about what vibe did; this sentence is about what the **agent
receives** — a session without its boot lane, which you are about to spend
tokens in.

**A stale or half-written lane is never delivered.** If the build failed,
the file on disk is the previous build's or half of this one's. Handing that
to the agent is worse than handing it nothing, because the router cannot
notice a lane it was given.

**`vibe prompt flags` keeps refusing.** It prints flags and starts nothing,
so there is no session to save, and flags pointing at a lane that is not
there are the one answer a shell alias turns silently into a session with no
lane in it. Its one exception is a **stale** lane: it prints the flags
beside a note saying so, because they point at real bytes and you can
decide. A launch cannot.

**A resumed Claude Code session keeps the lane it started with.** Claude Code
resends the system prompt a conversation began with, so boot files edited since
do not arrive, and the router cannot notice — the block states the expected id
of `STATIC.*` alone, and a changed `INDEX.md` file leaves that id untouched.
`vibe agent` says so when your arguments resume a session (`-c`, `--continue`,
`-r`, `--resume`). **A new session is the remedy**, and the only one.

## 5. Delivering it to a coding agent

Three tiers, one mode per harness, set by
`[system_prompt.harness.<name>] delivery`:

| Tier | What carries the lane | Lane position |
|---|---|---|
| **launch** | a vibe-composed lane file handed to the harness's own system/developer slot by `vibe agent <launcher>` | before the entrypoint, in an instruction role |
| **read** | the router block in your instruction file tells the agent to read the files with its tools | after the entrypoint, as tool results |
| **import** | an `@path` line inside the managed block — **refused in this version** (§6) |  |

Default: `launch` for `claude`, `codex`, `opencode`, `qwen`, and `agy`; `read` for `hermes` and `pi`.

**User-level `use_prefix` switch (`~/.vibe/config.toml`).** Any user can disable
prefix injection for one harness or for all harnesses without touching a
repository's `vibe.toml` (and a repository can never enable `use_prefix` for a
user):

```toml
[system_prompt]
use_prefix = true            # global user default for all 7 harnesses (default: true)

[system_prompt.harness.agy]
use_prefix = false           # disable prefix injection for agy only
carrier = "hook"             # "hook" (default) | "agent"
```

Precedence: one-shot CLI `--use-prefix` / `--no-prefix` (before `--`, mutually
exclusive) > `[system_prompt.harness.<kind>] use_prefix` > `[system_prompt]
use_prefix` > built-in `true`. Whenever effective `use_prefix` is `false`,
`vibe prompt flags`, `vibe agent`, and `vibe worktree agent` (`vwt agent`,
including `--dry-run --json` and the `Ctrl-E` picker) emit no prefix flags or
environment overrides, create no runtime carrier, and fall back to classic
`read` boot. Explicit user overrides appear in `vibe show config`.

**Worktree launches share the same engine (`+wt` modifiers & `vibe worktree agent` / `vwt agent`).**
`vibe agent <launcher>` accepts `+wt` (auto petname branch/worktree),
`+wt <name>` / `+wt=<name>`, and `+wtui` (interactive picker) together with
post-exit strategies `+ask` (default on created/picked worktrees; degrades
safely to `+keep` on non-TTY/`--quiet`), `+keep`, `+merge`, `+merge/force`
(`--force-merge`), `+remove`, and `+remove/force` (`--force-remove`). The same
engine powers `vibe wt agent` / `vibe worktree agent`, standalone `vwt agent`
(one-hop delegation to sibling `vibe`), and the `Ctrl-E` picker — including
full `PROP-076` cache-stable prefix delivery, named `agents.toml` launchers,
and external `vibedeps` store access (`--no-store-access` opt-out). Legacy
`vibe wt exec` is removed.

**`read` and `launch` share one byte-identical block.** The router's test is
“are the lane markers anywhere in your context”, never “above”. Launched
through `vibe agent` they are there and the agent reads nothing; launched
plain they are absent and the agent reads the lane. So a project in `launch`
mode cannot contradict itself, and `launch` is a safe default before any live
measurement.

**No lane bytes ever go on a command line**, on any operating system: one
argument is capped at 128 KiB on Linux and the whole line at about 32,767
characters on Windows, against a ~310 KB lane. A harness with no file-based
slot therefore has no `launch` tier.

**What vibe enforces around the setting.** `vibe agent` injects **only** for
a harness in `launch`: in `read` it passes no slot flag, writes no Codex
carrier, does not gate on the harness's version and does not refuse a slot
flag of your own — there is nothing for yours to collide with. And in
`launch`, a delivery that cannot be made safely becomes the soft launch
above rather than a refusal. `vibe prompt
check` reports two configuration findings: your `CLAUDE.md`, `AGENTS.md` and
`GEMINI.md` carrying **different** managed blocks, because a *per-harness*
`delivery` only describes what a harness receives while those files are
byte-identical; and the same divergence seen from the harness side, since
Gemini CLI reads several of those names and concatenates them, so one session
would get two contradicting routers. (Qwen Code was measured on 0.27.2 and
reads `QWEN.md` and `AGENTS.md`, so of the three it reads exactly one and
cannot see a divergence.) Identical copies are fine
and cost only their own bytes. A managed block **below** your project root
that a harness's downward discovery would also read is `vibe check`'s
`redirect_block` warning.

| Harness | launch | read | recommended default |
|---|---|---|---|
| Claude Code | yes — `--append-system-prompt-file`, plus `--exclude-dynamic-system-prompt-sections` | yes | `launch` |
| Codex | yes — `developer_instructions` at the **top level** of a launch-time profile file | yes | `launch` |
| OpenCode | yes — one per-launch configuration layer declaring vibe's own primary agent, with OpenCode's **own** base prompt in front of the lane (see below) | yes | `launch` |
| Qwen Code | yes — one environment path to a file holding Qwen Code's **own** identity sentence, sampled from the installed program at launch, and then the lane (see below) | yes | `launch` |
| Antigravity CLI (`agy`) | yes — two zero-repo-mutation carriers via `--add-dir <carrier>` selected by `--agy-carrier` / `carrier`: `hook` (default: `SessionStart` invoking `vibe prompt agy-hook --lane <path>`, chunked `<= 24,000` UTF-8 bytes per step, child-filtered via `conversationId == rootConversationId`) or `agent` (`--agent vibe-boot` with verified 14-tool roster) | yes (`GEMINI.md` / `AGENTS.md`) | `launch` |
| Hermes, Pi | native bootstrap / `--append-system-prompt` | yes | `read` |

Antigravity CLI (`agy`) was measured live on **`1.5.27`** (`hook` chunked at
353,646 bytes with exact-once `--conversation` resume, `agent` at 353,646 bytes
with all 14 tools, and `--no-prefix` read fallback). Legacy `@google/gemini-cli`
(`gemini`) is retired; `GEMINI.md` remains generated because `agy` reads it
natively.

### OpenCode

`vibe agent opencode` delivers the lane, and the shape of how it does is worth
reading before you rely on it, because OpenCode is the one harness where vibe
hands over **the harness's own prompt** as well as yours.

**The additive carrier is closed and the worker-safe carrier replaces.**
OpenCode's configuration `instructions` array is additive and file-based,
which looks ideal — and a `subagent` child receives it. Measured offline on
**2.2.7** with a provider that answered the first request with a `subagent`
tool call: the child's request came back **byte-identical to the primary's
with the lane in it**, which `#SYS-WORKER-EXCLUSION` forbids outright. So
that door is shut for good. The one slot a child does *not* inherit is an
**agent's `system`** — the child's own agent has a `system` of its own — and
that value **replaces** OpenCode's base prompt instead of adding to it.

So a launch supplies that base. `vibe agent opencode` sets one environment
variable, `OPENCODE_CONFIG_CONTENT`, holding one configuration layer that
declares a `mode = "primary"` agent named `vibe`, selects it with the
document's own `default_agent`, and gives it a `system` of

```text
<OpenCode's own base prompt for this version and this model>

{file:<abs path to AGENT-LANE.md>}
```

and passes `--standalone`. Three details are each a measurement rather than a
preference:

- **`--standalone` is required.** OpenCode's default mode serves sessions
  from one long-lived background service that never sees your launch's
  environment, so without it the document either does not arrive or arrives
  for every session that service goes on to serve.
- **`--agent` is not passed, and `default_agent` is.** `--agent` is a flag of
  the `run` and `mini` subcommands only: `opencode --standalone --agent
  <name>` prints the usage and starts nothing, so a launcher that must also
  start the interactive interface cannot use it. The document's own
  `default_agent` selects the agent for the TUI and for every subcommand
  alike.
- **`--agent` of your own is refused**, which is the one new conflict. It is
  not a second prompt but a bypass of the first: it selects an agent whose
  `system` is not the one carrying the lane, and nothing reports that.

**No lane byte is in the variable.** The document carries the base — 1,470
bytes on 2.2.7 — and the lane's **path** in a `{file:}` token; OpenCode reads
the file itself.

#### Where the base comes from, and why that is data

A base from the wrong version, or for the wrong model family, gives you a
session whose OpenCode instructions are not the ones OpenCode wrote, **with
no error anywhere**. That is worse than delivering no lane. So nothing about
the base is in vibe's source code:

- The text, the rule that renders it and the table that selects it per model
  are **data**, carried per OpenCode version in OpenCode's own vibe package:
  `prompt-bases/<opencode-version>/` with a `PROVENANCE.toml` beside it. vibe
  carries a generic interpreter and no OpenCode strings at all.
- **The lookup is exact and short.** The installed
  `org.vibevm.opencode/opencode` application's own package source first, then
  the directory `VIBE_PROMPT_BASES_DIR` names if you set one — and nothing
  else. No search, and **no nearest-version fallback**: a base for 2.2.6 is
  not a base for 2.2.7.
- **The model is learned, never assumed.** `--model` / `-m` in your own
  arguments if you wrote one (the last wins), otherwise the effective
  configuration as `opencode debug config` reports it — OpenCode's own
  resolution rather than a reimplementation of its precedence. The model id
  is matched without the provider and without a `#variant` suffix.
- **Three gates stand between the bytes and your session**, and each answers
  a different failure: every recorded digest is checked before its bytes are
  used; a set whose `verified` flag is not set refuses outright; and a launch
  whose model cannot be learned refuses rather than taking the generic base.
- `verified` is earned by a **whole-request measurement** against the
  installed binary — not by a checksum, which cannot see that a published
  bundle disagrees with its own tag. The tool that runs it is
  `cargo run -p xtask -- opencode-bases`, and it is the only thing that may
  write the flag.

**Each of those refusals is a soft launch, not an error.** OpenCode starts
without the carrier, the agent reads the boot files the way the router block
already tells it to, and one loud warning names which refusal it was and the
exact command that fixes it. A machine with no prompt-base set for its
installed OpenCode therefore behaves exactly as it did before this tier
existed.

#### What was measured

Offline on 2.2.7, against a loopback recorder, with a 204,845-byte lane
(`campaigns/sys-prompt-2026-11/live/opencode-prove.sh`):

- the base vibe composes is **1,470 bytes** and is **byte-identical** to what
  the installed binary puts at the head of its own prompt — which is also the
  only evidence that the published bundle carries the tag's bytes;
- against a plain run of the same shape the carrier request differs by **one
  contiguous insertion at byte 1,472**, and removing that window gives the
  plain request back byte for byte: the model, the tools, the request
  parameters and every non-system message are identical;
- the inserted window is `AGENT-LANE.md` **exactly**, all 204,845 bytes —
  `{file:}` trims the lane's single trailing newline and OpenCode's own join
  between the agent's `system` and its next part puts one back;
- the seam reads `…overwriting them.\n\n` before the first marker and
  `\n# Your Model` after the last, so a base sentence is never glued to a
  marker line;
- two consecutive launches are byte-identical throughout, so every per-day
  byte sits after the lane;
- a real `subagent` child carries the lane **zero** times and its request is
  **byte-identical to its own plain counterpart**.

Live on the local 27B model with the tiny sample, the one thing a byte diff
cannot establish: the agent quoted the delivered tail marker, read **no** boot
file, and still obeyed an instruction that exists only in OpenCode's own base
text — the edit tool's rule that `oldString` must occur exactly once unless
`replaceAll` is set. So the base was supplied and not displaced.

**The Claude Code row is measured.** On 2026-11-10, against Claude Code
**2.1.322** on Linux in print mode: a 2,570-byte lane, a 202,349-byte one and
this repository's own **312,345-byte** lane each reached the slot whole — the
agent quoted the last `vibe:lane-end` line byte-equal, reported every canary
including the one on the lane's last line, and **read no lane file with a
tool**. No size limit was found up to 312,345 bytes. Classic mode was measured
in the same run: with the template removed, the agent read `STATIC.*` first and
then the `INDEX.md` files in order, **once each**. A subagent of such a session
sees none of it. Two things that are **not** measured: Windows, and the
interactive terminal UI — an agent cannot drive it, so every session was
`-p … --output-format json`, which passes the same flag.

### Qwen Code

`vibe agent qwen` delivers the lane, and it passes **no flag at all**. The
whole carrier is one environment variable:

```
QWEN_SYSTEM_IDENTITY_MD=<your settings>/agent/qwen/qwen-identity-<shape>-<digest>.md
```

That variable replaces the base prompt's **first paragraph** — its single
identity sentence — and nothing else. So the file vibe writes is Qwen Code's
**own** identity sentence, a blank line, and your lane; Qwen Code then builds
every other byte of the prompt itself, live, for the session it is actually
starting. Measured on **Qwen Code 0.27.2**: the request is a plain request
with exactly one insertion in it, the inserted bytes are `AGENT-LANE.md` byte
for byte, and a subagent receives **none** of it.

**vibe stores no part of Qwen Code's prompt.** The identity sentence is
*sampled at launch* from the installed program's own prompt builder, the way
Qwen Code's own test suite samples it. That is the difference between this
carrier and the one below, and it is why there is no `prompt-bases` package
for this harness and nothing to re-record at an upgrade. A small helper of
vibe's — shipped inside the binary, carrying no word of anyone's prompt — is
written into your settings tree and run under the Node that Qwen Code itself
runs on; it samples the sentence, composes the file, and then **proves on
that same installed package** that the variable yields the plain prompt with
one insertion and nothing else. It calls no model and starts no session.

**You need no new file.** Qwen Code reads `QWEN.md` and `AGENTS.md` — both,
together — and `AGENTS.md` is already one of the three files vibe writes the
managed block into. So the router reaches Qwen Code in a project that
installed vibe before this harness was a kind, with nothing to change. vibe
does **not** write a `QWEN.md`: the same block under both names would arrive
twice and you would pay for it twice.

**When a launch delivers nothing, and says so.** Each of these is you asking
Qwen Code for something the carrier would contradict, so vibe starts your
session anyway — unchanged, behind one loud warning that `--quiet` does not
suppress — and the router has the agent read the boot files instead:

- your Qwen Code is **not 0.27.2**. The carrier is measured per version, and
  a release that replaced more than the first paragraph would swap the
  harness's own instructions with no error anywhere;
- `--system-prompt`, which replaces the whole prompt the slot lives in;
- `--safe-mode`, which asks for every customization off — and your lane is
  one;
- `--bare`, which asks Qwen Code to honour only what is explicitly on its
  command line;
- `QWEN_SYSTEM_MD` is set, and while it is, Qwen Code never reads the
  identity slot at all;
- `QWEN_SYSTEM_IDENTITY_MD` already names a file that is not vibe's, so
  something else owns your session's identity sentence;
- vibe cannot tell what shape your session is. A bare word on the command
  line with a terminal attached is either your prompt (a non-interactive
  turn) or a subcommand (an interactive session), and the identity sentence
  differs between the two — so say which with `-p <prompt>` or
  `-i <prompt>`.

None of these is a refusal, and `--append-system-prompt` or
`--system-prompt` of your own is never refused either: vibe passes this
harness no flag, so nothing of yours can be a second one beside ours.

**One thing to know about a sentence vibe cannot see.** If you have set
`general.outputStyle` in Qwen Code's own settings, its identity sentence
points at that style — and a launcher cannot read another program's settings
precedence without reimplementing it, so what arrives is Qwen Code's
**unstyled** sentence. That is one clause of one sentence; the style's own
section still lands. Passing `--output-style <name>` on the command line is
read and composes the styled sentence.

**The three other carriers were measured and are closed**, and the reasons
are worth knowing because they are what makes the shipped one admissible.

`--append-system-prompt` is additive, subagent-safe and lands in a good
place — and it takes the instructions as **text**. There is no file variant,
and **vibe puts no lane byte on a command line in any delivery** — a rule,
not a size limit it checks, because one argument is capped at 128 KiB on
Linux while a whole Windows command line is about 32,767 characters, so
delivering by size would work for you and fail for the next person on the
team. The measurement behind the rule: a 202,349-byte lane is «Argument list
too long» at `execve`, before Qwen Code starts. An environment *value* is
capped the same way — which is why the carrier above travels a **path**.

`QWEN_SYSTEM_MD` names a file, is not read by a subagent, and replaces the
**whole** base prompt; supplying Qwen Code's own prompt in front of the lane
through it was measured end to end and works, including a 202 KB lane live.
What stops it is the prompt it replaces: Qwen Code builds that from the
session's own shape — interactive or not, the tool set, the model, whether
you are in a git repository — and the interactive variant is 4.5 KB longer
than the non-interactive one. A launcher cannot tell which one your launch
will use without starting a second session in a pseudo terminal, and handing
over the wrong one would silently replace your harness's own instructions.
It also switches off your `general.outputStyle`, which Qwen Code tells you
itself. The shipped carrier is that same idea reduced to the one paragraph
that *is* knowable.

Delivering the lane as a **context file** fails for the OpenCode reason: it
would be additive and byte-stable — and your lane's `@spec://…` tokens
arrive verbatim, which is worth knowing — but Qwen Code gives the context
layer to every subagent, so a bounded worker would receive your whole
project prefix. A generated `QWEN.md` is that same layer with an extra file
on top.

**Measured live** on the local `qwen3.8-27b` with a small lane: the session
quoted the delivered tail marker byte-equal, read **no file with a tool**,
reported every canary, stated a rule that exists only in Qwen Code's own
base prompt, and — asked for its own first sentence — answered «You are Qwen
Code, a non-interactive CLI agent developed by Alibaba Group, specializing in
software engineering tasks.» The `read` tier was measured live too, on a
512,000-token model: the agent read `STATIC.md`, `INDEX.md`, `00-core.md`
and `90-user.md` in that order, once each, and correctly left the
harness-injected `AGENTS.md` off its read list. One honest caveat: the live
check's own prompt ends «do not read any file to answer this», so it cannot
test the router's read rule at all; that rule was measured on a prompt with
work in it.

**Windows and macOS are unrun.** The package and Node lookups name both
layouts and are tested over fixture trees, but no Qwen Code session has been
measured on either, and a sandbox that drops environment variables will put
you in the `read` tier with the warning to say so.

### Codex and `doc_max_bytes`

Codex truncates a project instruction file at `project_doc_max_bytes`
(default 32 KiB) **with no notice in the prompt**. Two things follow.

The managed `<vibevm>` block sits at the **top** of each instruction file, so
a truncation costs authored prose — legible to its author and reportable by
`vibe check` — and never the boot router.

The 32 KiB is Codex's own *default*, not a law: your `~/.codex/config.toml`
or a trusted project's `.codex/config.toml` may raise it. So the project
declares the limit it is built for, as
`[system_prompt.harness.codex] doc_max_bytes`, and
`vibe agent <codex launcher>` passes `-c project_doc_max_bytes=<declared>` on
every launch. A Codex started **directly** has not been told, so `vibe check`
warns and hands over the exact one-line setting, and counts the authored
bytes a session will not see.

Verified offline against codex-cli **0.167.0** with `codex debug prompt-input`
(which renders the model-visible prompt and calls no model): a 312,345-byte
lane arrives byte-equal and exactly once, as the first part of the second
developer item — directly behind Codex's base instructions and ahead of
skills, permissions and everything dynamic. A 43,271-byte `AGENTS.md`
renders the router whole and drops its tail canary under the default limit,
and renders both under `-c project_doc_max_bytes=262144`.

**The version is part of that claim.** The carrier is a configuration key,
and a key the program does not read produces no warning, no error and no
non-zero exit — a session that starts looking exactly right with no boot lane
in it. So `vibe agent` and `vibe prompt flags --harness codex` ask the
launcher's program its version and will **not deliver the carrier** on one
this build has not verified, naming the installed version, the verified one
(`0.167.0`), the offline command that re-checks it, and
`[launchers.<name>] harness_version`, which records your own measurement by
number. The two commands then part ways: `vibe agent` starts Codex **without
the carrier**, warning loudly (the soft launch of §4), while `vibe prompt
flags` refuses, because it prints and starts nothing. A version that cannot
be read at all is a note and the carrier is delivered: “cannot tell” is not
“wrong”.

### The lane's markers

Each lane segment is wrapped:

```
<!-- vibe:lane-begin <node-id> <path> <hash12> -->
…the file's bytes, verbatim…
<!-- vibe:lane-end <node-id> <path> <hash12> -->
```

The path is the file's project-relative path rather than a label, because the
truncation rule must tell the model **which file** to read. `<hash12>` is the
first 12 hex digits of the SHA-256 of the bytes between the two lines.
Markers exist only in the composed lane; the files on disk are untouched.

They have four uses — presence (both lines ⇒ do not read that file),
truncation (a begin with no end ⇒ read it from disk), duplication (the same
pair twice ⇒ follow one copy) and staleness (the delivered `STATIC` id
differs from the one the router states ⇒ read the lane from disk). **All four
are instructions to a model**, and a model can skip a comparison or miss an
absent end marker in 300 KB of text. What can be relied on is
`vibe prompt check`, offline: every begin has its end, pairs are unique, each
hash matches its own bytes, the router's expected id matches the current
`STATIC.*`, and no marker-shaped line occurs inside a body.

## 6. Limitations

Each of these is a stated boundary, not a to-do.

- **`import` is refused in this version.** Four blockers: `AGENTS.md`,
  `CLAUDE.md` and `GEMINI.md` are kept byte-identical, so one import line
  reaches every import-processing harness and would deliver the lane twice;
  the lane is not import-inert (this repository's `STATIC.xml` carries 68
  `@spec://` tokens, and the composed lane 74, which Gemini CLI and Qwen Code
  would try to resolve as paths); an import is unconditional, so it reaches
  quiet workers against the worker-exclusion rule; and it follows a harness's
  downward discovery into nested projects. The refusal names all four.
- **Ambient config carriers are refused outright** — a project file a harness
  reads on every launch (`.codex/config.toml`, OpenCode `instructions`, pi
  `APPEND_SYSTEM.md`). Each lands in the slot like `launch` but is
  unconditional like `import`, so each reaches quiet workers.
- **A quiet worker receives no central prefix at all.** The profile and the
  packet are selected before the request is constructed, so the prefix is
  never assembled for a bounded worker. There is no “ignore the parts that do
  not apply to you” clause, and deliberately no attempt to write one: a later
  message cannot return spent context.
- **Nothing user-local is pulled in by reference.** An authored instruction
  that *mentions* a home directory, a local plan or settings file, or a token
  path is an instruction to a tool-using agent, not permission to embed that
  file. `vibe` opens none of them, and the sentence itself travels verbatim.
- **No cache is promised.** A text artifact is not a portable KV cache. Equal
  `SYSTEM.md` bytes do not prove identical actual API prefixes, because
  provider wrapper text, role arrangement, tools and request framing may
  change independently of your file. One cache **read** was observed, and it
  is an observation and not a promise: on 2026-11-10 a repeat Claude Code
  session on a 202,349-byte lane reported zero cache creation and an
  85,262-token read, the same bytes at another checkout path with a different
  `git status` gave 75,803, and this repository's own lane gave 183,981 — which
  is the evidence that `--exclude-dynamic-system-prompt-sections` keeps
  per-machine text out of the cached prefix. **The scope is the claim:** one
  account, one model, one Claude Code version, every run inside one hour, on
  Linux, counters read from each run's own usage record. **No TTL, no latency,
  no hit rate and no saving** is claimed anywhere: those are **not measured
  here**, deliberately, because measuring them spends real money on named
  models and is a separately authorised exercise.
- **Cache diagnostics are read, never computed.** `vibe prompt capture
  --usage <file>` reads a provider response you already have; there is no
  constructor that accepts a local estimate. A counter the provider did not
  report is **absent**, never zero — zero is a measurement.
- **Risks `vibe` cannot control.** A tool list precedes the system slot in
  every provider cache hierarchy that was checked, so an MCP server that
  connects late or changes its tools invalidates the lane's entry. A cache
  entry does not transfer between models, so a mid-session switch pays the
  lane again. A resumed Claude Code conversation keeps the system prompt it
  recorded until compaction — **measured**, on 2026-11-10: a resumed session
  came back with the lane it started with after a boot file had changed, and
  the router could not notice, because the block carries the expected id of
  `STATIC.*` alone. `vibe agent` prints this when your arguments resume a
  session, and a new session is the remedy. Claude Code's file flag is hidden
  from `--help` and Codex's profile option is labelled `CONFIG_PROFILE_V2`;
  either may change — and the fallback is safe by construction, because when the
  slot stops working the markers are absent and the router reads. A ~310 KB
  lane in the slot cannot be dropped by compaction the way tool results can.
  User-local additions (`~/.codex/AGENTS.md`, a harness's own global
  instruction file, auto-memory) enter the context outside `vibe`'s
  accounting.
- **A text separator is not a security boundary.** Moving repository text
  into an instruction role is a real elevation of authority, acknowledged
  rather than assumed away: project instructions, package boot text, examples
  and operational grants do not acquire provider-level authority by sitting
  on disk or by being in a file called `SYSTEM.md`.

## 7. What invalidates what

The question this table answers is the one you need to predict the feature's
behaviour. The six verdicts are exactly `vibe prompt check`'s own, and each
non-`equal` one names the command that resolves it.

| What changed | Verdict | What to do |
|---|---|---|
| the task, the time, the current plan, the working directory | — | nothing. The prefix is never built from any of these. |
| the bytes of an applicable dynamic boot file, plan unchanged | `equal` | nothing. A fresh continuation is read per request, and `vibe agent` recomposes the lane at launch. |
| the template's bytes | `stale` | `vibe prompt build` |
| the entrypoint's bytes, or a different declared `entrypoint` | `stale` | `vibe prompt build` |
| the compiled lane's bytes | `stale` | `vibe prompt build` |
| `recipe`, `lane_form` or `host` | `stale` | `vibe prompt build` |
| `INDEX.md`'s composition, order or a condition | `stale` | recompute the boot plan: `vibe install`, then `vibe prompt build`. Never pair an old prefix with a new plan. |
| a generated artifact is gone | `missing` | `vibe prompt build` |
| the template is gone and artifacts remain | `stale` (opted out) | `vibe install` or `vibe prompt build` retires them |
| git tracks a generated artifact | `conflict` | `git rm --cached <path>` |
| the node's world cannot be read at all | `unavailable` | fix the checkout; the message names the path |
| the sidecar witnesses a lane with no `STATIC.*` on disk | `freshness_unverifiable` | `vibe prompt build` |
| the model, the tools, the SDK wrapper or the request framing | — | the file may be identical while the provider's actual cached prefix differs. A local digest is not a remote cache identity. |
| the provider's TTL expired | — | a new cache write may be needed with a completely unchanged `SYSTEM.md`. |

Each `stale` row above is one case of
`crates/vibe-cli/tests/cli_prompt_stale.rs`'s own sweep, which asserts the
verdict **and** the sentence that names it.

### Determinism, and what it rests on

The same relevant inputs always give the same bytes: the segment order is
fixed, the framing and encoding are fixed (UTF-8, no BOM, LF frames), the
continuation plan's order is `INDEX.md`'s order, and the composer is
*incapable* of observing a path, a clock, an environment variable or the host
operating system — pinned by a test over its own dependency surface. Two
checkouts of the same commit in different directories produce byte-identical
artifacts, and a repeated generation with unchanged inputs rewrites nothing
and does not even move an mtime.

One repository-level prerequisite: `.gitattributes` must pin line endings
(`* text=auto eol=lf` here). Without it a Windows checkout produces different
bytes. The cross-operating-system half of the determinism claim is argued
from that plus the composer's proven inability to observe the host; it is
**not measured here** on macOS or Windows, where only
`cargo check --target x86_64-pc-windows-gnu` and the cross-platform test
discipline run.

**It is, however, now runnable by whoever has one of those hosts.**
`campaigns/sys-prompt-2026-11/live/determinism-hashes.sh <scratch-dir>`
builds a committed fixture project twice, at two different paths, with
`vibe install --offline` against a `file://` registry inside the copy — no
network, no agent, no model — and prints the SHA-256 of the three artifacts
plus the two-paths verdict. It prints a digest of the fixture's own **inputs**
first, so a checkout whose bytes differ is diagnosed as that rather than
discovered as an artifact mismatch; the fixture tree carries an explicit
`text eol=lf` attribute so the heuristic is out of the argument. The Linux
figures are recorded in that campaign's `LOG.md`; a macOS or Windows run that
prints the same three hashes closes the claim.

## 8. Does caching save you anything?

Parametrically, and only parametrically. For a prefix of **L** tokens with
**W** cache writes and **H** cache reads, compare

```
uncached:  L × (W + H) × uncached_rate
cached:    L × (W × write_rate + H × read_rate) + storage_cost
```

then add the requests that cannot be cached at all and the unchanged cost of
the dynamic and output tokens. **Substitute current rates**: every rate is
read from your provider's current pricing, never from this document, which
would be wrong within a quarter.

What this repository's own numbers put into **L**: a prefix of about 278 KB
and an agent lane of 312,345 bytes. A token count depends on the
tokenizer, so use the provider's own usage report rather than a byte-to-token
rule of thumb — which is also why `vibe prompt capture --usage <file>` reads
the counters out of a response instead of estimating them.

Two honest caveats on the arithmetic itself. A first request and frequent
expiries can reduce or erase the benefit entirely. And **padding a prefix
with useless text to reach a provider's minimum cacheable length is forbidden
outright** — the prefix's size is the sum of what the resolution says the
session must have, and nothing else.

Whether a boot that large is deserved at all is a separate engineering
question this feature does not answer. Stabilising a large prefix is not the
same as earning one.

## 9. Adopting it in an existing project

1. `cp docs/system-prompt/SYSTEM-TEMPLATE.example.md vibevm/vibespecs/boot/SYSTEM-TEMPLATE.md`
   and edit it down to your project's standing rules.
2. `vibe prompt build` — read the summary line, and check the two sizes
   against what you expected.
3. `vibe prompt check --json` — confirm `equal`, and read the warnings. They
   are the ones worth acting on: an `@` token census, the Codex whole-file
   budget, the lane's size against `--model-window`, a nested managed block,
   a `vibedeps/` copy whose block is not neutralised.
4. `git status` — nothing new should appear. If an artifact does, `vibe` did
   not get to write its ignore file; run the build again and read the error.
5. Add a launcher for however you actually start your agent, and launch
   through `vibe agent <launcher>` instead of the bare program.
6. If your entrypoint carries frequently-edited current-state material — a
   machine fact, an operating ledger, a date — move it into the boot lane.
   The entrypoint is a build input, so every such edit is a cache write. The
   remedy is repository hygiene, and `vibe` will not take it on your behalf:
   it never summarises, shortens, reorders or filters authored instructions.

## Personal specification boot

### Quickstart: one personal setup, then ordinary project launches

Use the explicit `--user-project` selector as the normal supported interface.
Examples below assume a POSIX shell, an absolute existing project path, and a
specification package available in a registry you trust. Replace the example
package coordinates and paths; they are not public packages to download.

```sh
PROJECT=/absolute/path/to/your/project
REGISTRY=/absolute/path/to/your/spec-package-registry

vibe user init
vibe user status --json                 # reports <settings>/user-project
vibe install -g --user-project org.example/preferences --registry "$REGISTRY"
vibe list -g
vibe check -g
```

`<settings>` is the existing settings location (`VIBE_SETTINGS` when explicitly
set, otherwise the normal user settings). Use the root reported by status, not a
path inferred from your current directory. The personal root is separate from
both the selected project and MCP service settings. Initialization alone does
not compile boot; ordinary installation does.

To author your own preference or an authorized user-memory record, create a
Markdown file such as `<reported-root>/vibevm/vibespecs/boot/preferences.md`,
then run `vibe install -g --user-project --registry "$REGISTRY"` to regenerate
its boot INDEX. Repeat the registry option while it is not declared persistently
in the personal manifest; the first install does not save that option. For
example: “Prefer concise examples; ask before remembering sensitive personal
facts.” An edit to an already indexed file is read on the **next launch**; a
new file needs ordinary INDEX regeneration. User-specific preferences belong
here; build decisions and facts collaborators need belong in the project.
Never put credentials in either boot or memory. A durable authored opt-out can
name a different memory mechanism; this is guidance, not an automatic memory
writer or a harness-memory import.

Prepare the selected project through its ordinary installation. For launch
transport, it must also have a SYSTEM template as described in section 9, and an
existing launcher configured for your harness:

```sh
vibe install --path "$PROJECT"          # ordinary shared project requirements
vibe prompt build --path "$PROJECT"     # after opting into SYSTEM-TEMPLATE.md
cd "$PROJECT"
vibe agent YOUR_CONFIGURED_LAUNCHER
```

The next launch receives project boot, then personal boot. Shared project
SYSTEM/AGENT artifacts stay unchanged by personal edits. A classic/no-template
entrypoint instead supplies late file-reading instructions; it does not inject
a launch carrier or establish that a model followed those instructions.

For an additional preference used only with this project:

```sh
vibe user override init --alias work --path "$PROJECT"
vibe user override status --path "$PROJECT" --json  # reports override root
# Substitute that reported root below:
vibe install org.example/work-preferences --path /reported/override/root --registry "$REGISTRY"
vibe user override disable --path "$PROJECT"       # absent from next launch
vibe user override enable --path "$PROJECT"        # present again next launch
# Only when explicitly attaching the same alias to a new checkout:
vibe user override bind --alias work --path /absolute/path/to/new-checkout

vibe tree --layers --plain --path "$PROJECT"
vibe prompt compose --path "$PROJECT" --session-target os=linux
```

Override packages and authored files use their own ordinary project root; they
are not installed with `-g --user-project`. For new authored override boot
files, regenerate with `vibe install --path /reported/override/root --registry
"$REGISTRY"`, or declare the registry persistently in that override's own
manifest. The initial override install does not persist `--registry`. Enabled
override boot comes after personal boot, without permission to replace safety,
attribution, commit discipline or unmarked project rules. Controls affect the
next launch, not instructions already loaded in a running session. Use your
actual target OS for compose (`linux`, `macos`, or `windows`). The returned
composed file is private text, not a provider request. **Do not commit or publish
`vibevm/vibespecs/boot/local/`**; ignore rules cannot sanitize tracked Git history.

Personal package maintenance uses the same explicit destination:

```sh
vibe update -g --user-project
vibe uninstall -g --user-project org.example/preferences
```

Keep durable source/registry policy in the personal manifest if later updates
need it; a one-command `--registry` is not a promise to rewrite that policy.
For the local-registry example, add this ordinary declaration to
`<reported-personal-root>/vibe.toml` before updating (use your real registry URI):

```toml
[[registry]]
name = "my-specifications"
url = "file:///absolute/path/to/your/spec-package-registry"
```

The offline walkthrough uses this declaration, publishes a synthetic newer
version, then verifies update and uninstall through the next actual launch.
Uninstall removes the dependency, not your authored preference/memory files.
Absent/unavailable optional boot layers diagnose and skip; explicit lifecycle
operations require a valid initialized root. Automatic `install -g <spec-package>`
also supports an existing declared/locked personal context: kind preflight retains
its selected source, then ordinary personal source policy admits the continued
root and resolves dependencies. Inferred personal `--stop-file` supports cooperative
cancellation, including pre-existing stops. Legacy application/MCP/remap routes
still reject an explicit stop input after classification and before acquisition.
Global remap `--plan-only` remains unsupported and refuses without adopting an offer.

**Runnable offline walkthrough:** build the current CLI, then run the following
on Linux with Python 3.11+. It creates a fresh scratch directory, synthetic local
registry, isolated settings/home and an argv-recording launcher. It runs this
whole lifecycle including live memory edits, override toggles/binding, tree,
compose, update and uninstall; it calls no provider and leaves a `RESULTS.json`.
Use a scratch parent with enough disk space, not a RAM-backed temporary mount.

```sh
cargo build -p vibe-cli --offline
python3 -I docs/system-prompt/user-project-onboarding.py /absolute/path/to/target/debug/vibe /scratch/parent
# Include the same personal root's four shipping AI-native consumers:
python3 -I docs/system-prompt/user-project-onboarding.py /absolute/path/to/target/debug/vibe \
  /scratch/parent /absolute/path/to/consumer/bin /absolute/path/to/node_modules/typescript
```

The walkthrough records its own hash, binary hash, each CLI result and behavioral
checks. It proves local delivery transport, not model compliance, autonomous
memory writing, graphical Electron operation or API/provider consumption.

For the global PROP-074 coverage, remaining limits and practical release scope,
see [USER-PROJECT status](USER-PROJECT-STATUS.md).

### Explicit preference relations and independent controls

Personal and override loading have independent project-scoped switches:

```sh
vibe user disable --path "$PROJECT"
vibe user enable --path "$PROJECT"
# These neither create nor toggle an override binding.
```

A grouped project can explicitly grant replacement of its own anchored preference:

```toml
[layers]
schema = 1
[[layers.targets]]
id = "width"
source = "spec://org.example/project/common/STYLE#width"
policy = "overridable"
category = "preference"
```

Its personal project can declare the later source unit (both documents and exact
anchors must exist, followed by ordinary installation of each project):

```toml
[layers]
schema = 1
[[layers.relations]]
id = "my-width"
kind = "replace" # or "supplement", which needs no replacement grant
source = "spec://org.example/personal/common/STYLE#width"
target_layer = "project"
target = "width"
```

Root declarations default to the lower root; package declarations default to the
same package coordinate in the lower layer. Use `target_owner = "org.example/rules"`
for a different owner. Installed versions remain independent: views show both exact
owner/version provenances. Only the unit's own owner can grant replacement.
Safety, attribution and commit-discipline targets are always protected; missing
grants, ambiguous anchors and competing replacements deny the whole optional layer.
Use an ordinary explicit project group for addressable root rules, not an invented
self namespace. Revision-qualified `~rN` relation sources currently refuse explicitly;
ordinary exact anchors and supported `@version` addresses apply.

Plain/JSON/TUI views share the relation model. They describe declared precedence
for available layers, not a promise that an unknown future session can load every
optional layer. Capture, compose and launch resolve precedence from the layers
actually delivered to that request; a failed higher layer cannot suppress the
surviving lower relation. Earlier shared prefix bytes are not removed. No NLP
contradiction inference or cross-layer merged lock is performed.

### AI-native dependency authority

Ordinary install produces private `.vibe/specmap-authority.json` from the exact
planner-selected per-node roots and durable dependency edges. A selected workspace
member does not inherit sibling dependencies. Configured dependency spec roots and
namespace aliases are admitted only for that selected dependency world. Rust and
TypeScript CLI/MCP consumers reject undeclared configured roots and direct code
references to unknown/private namespaces before publishing an index. Missing or
stale context names `vibe install --path <project>`; checks never repair it.
Generic non-Vibe projects retain explicit `external_specs` configuration.

Update and uninstall refresh authority after durable changes. A valid installed
context is refreshed by source-free reinstall; legacy boot repair without a valid
context still works and diagnoses the ordinary install remedy instead of silently
granting authority. Repeated unchanged publication preserves bytes and mtime.

Run the shipping boundary proof using already built consumer binaries and an
existing TypeScript compiler installation (nothing is installed by this script):

```sh
python3 -I docs/system-prompt/user-project-authority-proof.py \
  /absolute/path/to/vibe /absolute/path/to/consumer/bin /scratch/parent \
  /absolute/path/to/node_modules/typescript
```

### Delivery behavior and boundaries

`vibe user init` initializes the separate personal specification project under
`<settings>/user-project`; it does not initialize or migrate the MCP service
project. Install its requirements with `vibe install -g --user-project <pkgref>`.
Use `vibe list -g`, `vibe check -g`, and explicit personal `update`/`uninstall`
for ordinary lifecycle operations. Automatic global specification installation
continues the selected root through ordinary personal policy, including existing
manifest/lock contexts; conflicting source identity refuses rather than silently
changing the selection. Application and literal `mcp:` routing retain their
separate destinations.

For an opted-in project using **launch delivery**, `vibe agent <launcher>` adds
the current personal boot after the complete project lane. Its local composed
carrier lives under the selected node's `vibevm/vibespecs/boot/local/`, with an
in-directory `.gitignore` containing `*`. A personal edit is read at the next
launch; the shared `SYSTEM.md` and `AGENT-LANE.md` never receive personal bytes.
Absent personal boot creates no local carrier. An unavailable personal layer
is skipped with a diagnostic; the project lane remains usable. `vibe prompt
flags` still prints the project-only flags and does not create personal output.
`vibe prompt capture` includes the optional personal layer in the captured
request. Classic/no-template reading instructions are described below; actual
provider/API consumption is not established by this launch increment.

Ordinary filesystem-copy publication excludes the reserved boot `local/`
subtree before descending into it. **Do not commit or publish personal/composed
boot files.** Ignore rules do not protect files already tracked by Git and do
not prevent `git add -f`. Explicit faithful Git history publication is not a
secret scanner or a sanitizing export. Credentials are not boot or memory
content. Launch transport tests use an argv-recording shim, not a real model;
they demonstrate the file passed to the harness, not model compliance.

### Classic discovery and memory guidance

Fresh ordinary entrypoints also carry a late personal-discovery instruction;
it does not require `SYSTEM-TEMPLATE.md`. After the complete project boot it
uses only a settings/home location already exposed to the session, respecting
`VIBE_SETTINGS`, and skips unknown or unsafe locations rather than running a
command or guessing a path. It never imports the personal project's instruction
entrypoints as another project router. This is a generated reading contract,
not a measurement of a model following it.

Classic and request-local personal boot share memory guidance: remember
user-specific facts as ordinary authored personal specification records when
authorized, keep collaborator-relevant project facts in the repository, and
never record credentials. An explicit durable opt-out in the loaded user snippet
selects the user's chosen alternative memory mechanism. No preference parser,
automatic migration from harness memory, new configuration key or boot-time
memory write is introduced. A personal record is seen next session only when
boot-indexed or explicitly linked from the user's authored boot snippet;
placing a file arbitrarily under `vibespecs` does not auto-enroll it. The explicit
authored-record → ordinary INDEX regeneration → next-process read scenario is
tested, including live edits and opt-out preservation. This is not autonomous
model fact-writing or permission to initialize an absent root during memory use.

### Explicit project overrides

Create an independent override project with:

```sh
vibe user override init --alias work --path /path/to/project
vibe user override status --path /path/to/project
```

Status reports its root. Install its packages using ordinary `vibe install
--path <reported-root>`; its manifest, lock and boot remain separate. Capture
and launch composition append an enabled compiled override after global personal
boot. `vibe user override disable --path <project>` preserves its files and
removes it from the next request; `enable` requires a valid existing project.
Already loaded instructions are not removed from a running session.

Linked Git worktrees of the same common directory and selected project node
share a binding; branches do not select different overrides. A fresh clone or
moved non-Git checkout is not guessed from its name or remote. Attach it explicitly
with `vibe user override bind --alias work --path <new-checkout>`. Bind preserves
the enabled state. Alias conflicts refuse; no implicit reassignment occurs.
Bindings live only under settings, and ordinary status/boot lookup never creates
them. Broken optional override boot is skipped without disabling the project or
personal layer. Classic entrypoints describe read-only lookup of an existing
enabled binding after personal boot; unknown identity is skipped, never guessed.
Console tree controls use the same binding owner, as described below.

### Layered tree read model

`vibe tree --layers --json` is an explicit separate `tree:layers` envelope;
the frozen `vibe tree --json` project document is unchanged. `--layers --plain`
shows the same ordered project/user/override attribution. The project payload
is the ordinary tree; each available local layer has its own independent tree.
A package coordinate is scoped by its layer, so equal coordinates in different
stores are not merged or claimed as replacements. Disabled and unavailable
layers remain visible as descriptors; enabled plus available describes additive
participation, not proof that arbitrary preference text overrides a project rule.
The console layer browser uses the same descriptors: Up/Down selects a layer,
Space hides/shows it only in the view, and Enter explicitly enables/disables a
bound project override for the next session. Project/global-user loading controls
are reported as unsupported, not faked. A failed control leaves the displayed
state unchanged until a fresh observation. `--terminal --layers` forwards this
console view through the existing terminal launcher. Hosted-PTY tests verify
icon upgrade/revert and the same hide/enable controls; graphical Electron
smoke remains unrun.

### AI-native local-layer boundary

The shared specmap engine rejects configured spec roots that resolve into the
current personal project, project-overrides store, or reserved project boot/local
subtree when analyzing another project. Existing aliases are resolved before the
component containment check; ordinary external dependency roots remain supported.
A personal/override project can analyze its own specifications independently,
without gaining access to sibling layers. Composed boot/local content is never a
specification authority or part of project coverage. Rust/TypeScript CLI and MCP
consumers receive the canonical guard through the existing engine sync owner.
This is a bounded current-root exclusion, not a new complete dependency-authority
model, automatic secret scan, or proof of native vibeterm layer parity.

### Explicit full-prefix composition

`vibe prompt compose --path <project> --session-target os=linux` explicitly
publishes a private `boot/local/SYSTEM-<hash>.md` and prints its path; `--json`
returns the registered `prompt:compose` artifact report. It sends nothing to a
provider. The ordinary shared `SYSTEM.md` is an exact byte-identical leading
part, followed by current project continuation and then user/override layers.
Personal edits produce a different local content-addressed artifact; disabled
or broken optional layers are not silently reused from an older composition.
Without optional layers the answer is the existing project `SYSTEM.md`, with
no local directory created. This full prefix is separate from the launch-only
AGENT carrier, which deliberately omits the harness's already loaded entrypoint.
Capture/flags/status retain their read-only behavior. An API caller may consume
the reported text artifact; actual provider consumption is not established by
composition or capture alone.

Global remap offers retain their dedicated owner. `install -g <remap>
--plan-only` currently refuses explicitly rather than recording an offer while
pretending to preview. Ordinary project previews still report required remaps
without adopting them. This explicit limitation is not full global-remap preview
support or proof that all global routing source-continuation cases are complete.

Inferred and explicit global personal installation support `--stop-file`,
including a pre-existing stop and cancellation during source preflight. Destination
classification does not enable cancellation for legacy application/MCP/remap routes:
those routes reject an explicit stop input before acquisition or target writes.
