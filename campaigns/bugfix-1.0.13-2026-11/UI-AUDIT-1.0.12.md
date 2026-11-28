# UI audit of the vibe 1.0.12 CLI

Contract: `vibevm/vibespecs/common/PROP-067-terminal-display-language.xml` (PROP-067).
Binary: `vibe` 1.0.12. Source: `/data/git/vibevm`.
Six areas were audited: agents and prompts, keys and trust, network and self, registries and mirrors, apps and versions, install/update/plan.
All runs used sandboxed HOME, VIBE_SETTINGS and caches under `/data/tmp/ui-audit/<area>/`.

## 1. Verdict

Most new 1.0.12 surfaces do not use the display language yet.
The shared core is sound: `output::language` (blocks, lists, rules, meta, trailers, refusals) and the progress panel draw well where they are used.
But many of the newest commands bypass it. They use raw `println!`, prose headings, box tables, or pretty JSON in human mode.
The worst offenders are `vibe ai *`, `vibe secrets`, `vibe prompt *`, `vibe agent` launch notices, `vibe registry alias|mirror|test|list`, `vibe search`, `vibe app versions|describe|extras|migrate`, `vibe self apply|doctor|source|releases`, `vibe dl --headers|--test-proxy`, and the slot-contribution rows of install.

Refusals are the second big gap. Dozens of errors have no stable code, so `refusal_of` can only draw one long red headline with backticks and no `why`/`fix`/`see`.
The reader also misparses nested parentheses and the resolver's `violates REQ …: …; fix surface: …` chain.

Third: commands that change state often end without a `✻` trailer, or print lines after the trailer, or redraw over a live spinner.

After deduplication there are **168 findings: 77 ugly, 59 inconsistent, 32 minor.**

| area | ugly | inconsistent | minor | total |
|---|---|---|---|---|
| agents, prompts, personal layers | 13 | 11 | 3 | 27 |
| keyring, AI connections, trust, download headers | 9 | 11 | 2 | 22 |
| network, site profile, self | 13 | 8 | 5 | 26 |
| registries, mirrors, search, show, kit | 20 | 11 | 6 | 37 |
| apps, versions, activation | 10 | 7 | 10 | 27 |
| install, update, reinstall, init, transfers, remap | 12 | 11 | 6 | 29 |
| **all** | **77** | **59** | **32** | **168** |

Deduplication merged 12 of the 180 raw findings into others:
- the two reinstall findings;
- the two `vibe agent list` trust findings;
- the slot plan rows seen by the keys and install audits;
- `secrets list` table, identifier cut and `secrets details`;
- the three `ai connections|default|bindings` JSON dumps;
- the `registry list` and `show config` findings from the network audit;
- the short-name alias line in install and in apps;
- the duplicated install progress rows;
- the "Command X · still running" label seen in prompt build and registry alias.

## 2. Cross-cutting patterns

Each pattern has one shared fix. The API names are in `crates/vibe-cli/src/output/`.

### P1. Refusals with no stable code (about 45 findings)

Many errors are bare `bail!` / `anyhow!` sentences, or library `Display` texts with no code. `refusal_of` then draws one red headline, often with backticks, a path, and a prose fix in it, and no body.
Examples: secrets, ai, launchers, agents.toml, user override, alias, kit, hook, shell, init, remap, px exec, self source, download headers, `vibe app start`, registry add.

Shared fix:
- Give every refusal a code.
- Either raise a `vibe_app::AppError` with `code()`, or spell the message as `<code>: <headline> (violates <spec>; fix: <command>)`.
- `output::lines::refusal_of` turns that into `language::block::Refusal { code, headline, why, fix, see }`, and `Refusal::block()` draws it.
- Put each typeable command in `fix`, once. Put the cause in `why`. Put no backticks or paths in the headline beyond the identifier.

### P2. `refusal_of` misreads valid-looking errors (about 12 findings)

- A nested `(…)` closes the tail early, so `)` opens `why`. Examples: `vibe app extras add`, `alias add Bad_Name`.
- The resolver chain `violates REQ X: violates REQ Y: …; fix surface: …` is not parsed. It becomes a headline of more than 300 columns, with the cause repeated and Debug-quoted arrays. Examples: `install org.acme/x`, `install org.example/legacy`, `init --app-install-way prebuilt`.
- `REQ ` leaks into `see`.
- A fix sentence is painted in the accent role and then repeated as an extracted bare command. Examples: `dl_usage`, mirror URL, `app versions --offline`, `agent_unknown`.
- The headline and `fix` values are not wrapped at the viewport. Multi-line causes (TOML diagnostics, `git said:`) start at column 0.

Shared fix, all in `output/lines.rs` `refusal_of` / `fix_lines` and `language::block::Block::render_at`:
- Match parentheses by depth from the outermost `(violates`.
- Parse the `violates REQ <spec>: <msg>; fix surface: <…>` lead into `see` and `why`, and drop repeats.
- Strip `REQ `.
- Keep a prose fix only when it names no command. Otherwise keep only the commands.
- Wrap headline and label values at `width::viewport()`, continuing at column 2 or the label column.
- Indent embedded multi-line causes under `why`.

### P3. Pretty JSON printed in human mode (9 findings)

Affected: `vibe ai connections list|details|add|remove`, `ai connections default *`, `ai bindings *`, `ai setup` (preview and apply), `ai setup --native-settings`, `--set-default` scope review, `show configuration-data`, `show configuration-preview`, `remap preview`.

Shared fix:
- Keep `serde_json::to_string_pretty` behind `ctx.is_json()` only.
- The human branch draws a `language::list::List` (one `Row` per item, `Row::meta`, `Row::child` for sub-lines) under a rule.
- A write ends with `ctx.trailer(...)`.

### P4. Prose headings instead of rules (about 30 findings)

Examples: `Registries (2; declared order)`, `Local keyring — store revision 5`, `query     : node`, `release source:`, `closure diff:`, `Preview: 1 selected packages`, `Reinstall — …`, `vibe self doctor`, `Mirroring registry …`, `layer project — enabled — available`, `org.vibevm.node/node: 406 version(s)`.
`ctx.heading` prints its text raw.

Shared fix:
- Open each section with `ctx.block(&language::rule::rule(label, right))`.
- The label is lower case with no colon and no count in parentheses. Counts or the source go in `right` or in meta.
- Consider making `ctx.heading` itself draw a rule, so call sites cannot regress.

### P5. Hand-made rows: `key: value` cards, `key=value`, ` — `, `(s)`, fixed `{:<16}` widths (about 40 findings)

Affected: registry list/test/show config, search, app versions/describe/extras/migrate, self apply/doctor, slot plan rows, prompt check/prepare/capture/types, agent list, transfers watch, mirror rows, artifacts where.

Shared fix:
- Use `language::list::List::new(rows)` with `Cell`s, so columns are measured.
- Join metadata with `language::meta::join_meta` (dim ` · `).
- Put state words in `[brackets]` at the row end.
- Format values with `meta::bytes`, `meta::elapsed` and `meta::short_path`.
- Use one plural helper instead of `(s)`.
- Use `Row::child` / `children_under` for `└` children.

### P6. Box tables in human output (3 commands)

Affected: `vibe secrets list|details|create|…`, `vibe dl --headers`, `vibe dl --test-proxy`.
`language::table::Table` draws `┌─┐` boxes and capitalised column titles. `wrap_hard` cuts identifiers the user must paste (item id, revision).
The box ignores the ASCII set on dumb terminals.

Shared fix:
- Replace each with `List` under a rule. A long revision becomes a `Row::child`.
- Retire `Table` from human output, or limit it to `--json`-free debug views.
- An identifier is never cut.

### P7. Work without a trailer, or a trailer in the wrong place (about 25 findings)

No trailer, or `ctx.summary` prose with a `vibe X:` prefix:
- `secrets create|edit|rotate|remove` (they reprint the table instead);
- `registry add|remove|alias add|remove`;
- `hook`, `app extras add|drop|import`, `user init`, `user override *`, `user enable|disable`;
- `self source set|reset`, `self apply`;
- `reinstall`, `remap bind-source`, update parked, `prompt build`, `prompt types`, `kit init`, `app collection create`.

Trailer in the wrong place:
- install prints the root `✓ Installing packages` row and the system-prompt line after the trailer;
- `extras apply` / `migrate` always draw an ok-role trailer, even on failure;
- install cancelled by `--stop-file` prints no trailer at all.

Shared fix:
- End every write with `ctx.trailer(what)` / `ctx.trailer_at(what, record)`, which use `language::block::trailer(ok, what, meta, log)`.
- Use `ok=false` when anything failed.
- Use `language::block::parked_trailer` for parked runs.
- Finish the root progress task and print step summaries before the trailer. The trailer is the last line.

### P8. Raw `note:` / `warning:` / `vibe X:` lines on stderr (about 15 findings)

Affected: agent launch soft path, prompt flags notes, agent types, prompt path, app env notices, app versions notices, self px status, `$VIBEVM_HOME` stale, mirror `--keep-history`, hook.

Shared fix:
- A warning is `ctx.diagnostic(text)`. It draws `language::block::warning`: one line in the warn role, with a follow-up command on its own accent line.
- A note is `language::block::hint`, dim, at column 2.
- A decision vibe made for the user is `ctx.decision`.
- Never write a `warning:` / `note:` / `vibe <cmd>:` prefix by hand.

### P9. Output written over a live progress row (5 findings)

Affected:
- `dl --show` writes the body into the spinner line;
- `install qwen` writes the alias line on the spinner;
- the trust question is redrawn by the spinner, and keystrokes are lost;
- `self px status` prints over its spinner;
- `install` prints the recommends diagnostic as a block that splits the progress list.

Shared fix:
- Wrap every write that is not progress in `ctx.suspend_progress(|| …)`. In `install/trust.rs judgment()`, call the confirm inside it, as the install confirmation already does.
- Replace raw `eprintln!` in `commands/short_name.rs:243` with `ctx.decision`.

### P10. Progress stream order and spacing (about 8 findings)

- Children print before their parent.
- Repeated sub-tasks give duplicate finished rows: `Discovering versions` ×4, `Reading Git metadata` ×32, `Selecting version` ×4.
- Orphan `└` rows appear in `dl`.
- Plain and piped output lacks the blank lines the TTY has.
- A failed step uses `✗` where it was stopped.
- `--verbose` detail lines sit at column 4 before their row.
- The step count in the trailer counts the duplicates.
- The generic root label "Command registry · still running" shows.

Shared fix in `output/progress/*`, `output/panel.rs` and `output/progress/plain.rs`:
- Collapse finished duplicates per (name, key).
- Emit a parent before its children.
- Call `language::page::before` in the plain writer.
- Map stopped to `○ … · stopped`.
- Fold detail lines under their row as `│`.
- Label the root task with the command's own headline.

### P11. `--quiet` and `--plain` not honoured (about 8 findings)

`--quiet` still prints:
- the secrets table;
- the ai JSON;
- the alias rows;
- the app versions header and footer;
- the system-prompt line after install.

`--plain` on a dumb terminal still gets Unicode glyphs and boxes.
`dl --quiet` success prints nothing.

Shared fix:
- Gate on `ctx.is_quiet()` and print one summary line.
- Pick the glyph set from `GlyphSet::detect()` for stdout as well as stderr. This covers `Table` and `print_rows` in `dl`.

### P12. Width: lines not bounded by the viewport (cross-cuts P2, P5)

Lines of 150–900 columns appear in many places:
- `dl` trailer sha256;
- `ai setup` "Unselected bindings preserved";
- `self apply`, `artifacts where`, slot rows, `search`;
- `px status`, `VIBEVM_HOME`.

`vibe check` draws its rule at 80 columns on a 100-column TTY.

Shared fix:
- Use `width::viewport()` for all rules and `width::cut` for metadata.
- Shorten paths with `meta::short_path` in the body. Write a path in full only in the trailer.
- Drop metadata before identifiers.

### P13. Internal values shown to the user (5 findings)

- Rust Debug values: `Some(Bash)`, `Missing`, `Absent`, `["org.acme/x"]`, `added {added:?}`.
- A `tracing` `WARN` line with a timestamp reaches the human stderr.
- `pid:seq` transfer ids and raw RFC 3339 instants.
- Snake-case state words in prose (`is not_installed`, `is conflict`).

Shared fix:
- Human strings get `Display` wording only.
- The tracing subscriber stays at `error` (or off) for human mode unless `-v`. A registry warning goes through `ctx.diagnostic`.

### P14. One name per thing (4 findings)

- Presets `claude-code` / `qwen-code` versus launchers and kinds `claude` / `qwen`.
- Layer `user` (tree) versus `personal` (prose and docs).
- `tag:1.0.12 #7` versus `tag:1.0.12#7`.
- `Layer project (…)` in the TUI versus `layer project` in plain output.

Shared fix: pick one spelling per concept and use it in every renderer.

## 3. Findings per command

Each entry gives the severity, the command, an observed excerpt, the target, and the renderer.
Rule tags refer to PROP-067 paragraphs.

### 3.1 Agents, launchers, system prompt, personal layers

#### ugly

**A1. `vibe agent fake -p hi` outside a project; every soft launch of codex/qwen/opencode** (#gutter #coverage #refusal #inline #width #palette)
```
warning: vibe cannot deliver this project's boot lane to `fake`, so the harness starts WITHOUT it …
warning:   reason: this directory is not a vibe project (discovering the workspace: no `vibe.toml` found … (violates …; fix: …))
warning:   fix: run `vibe agent` from inside a vibe project, or `vibe init` here
warning: `--quiet` does not suppress this: …
```
Target:
```
! fake starts without this project's boot lane: this directory is not a vibe project
  vibe init
```
Renderer: `crates/vibe-cli/src/commands/agent/launch.rs` `soft()` 396-410; reasons at 151-186, 204-211, 309-316.

**A2. `vibe prompt build`; system-prompt line inside `vibe agent`, `install` and `reinstall`** (#block #gutter #meta #trailer #width #coverage)
```
system prompt: rebuilt → /data/…/p2/vibevm/vibespecs/boot/SYSTEM.md (1209 bytes), lane → /data/…/AGENT-LANE.md (2079 bytes)
system prompt: unchanged → ./vibevm/vibespecs/boot/SYSTEM.md
```
Target. As a command:
```
✻ system prompt rebuilt · SYSTEM.md 1209 bytes · AGENT-LANE.md 2079 bytes · /data/…/p2/vibevm/vibespecs/boot/
```
As a step row in agent, install and reinstall:
```
✓ system prompt  rebuilt · SYSTEM.md 1209 bytes · AGENT-LANE.md 2091 bytes
```
Renderer: `crates/vibe-cli/src/commands/prompt/build.rs` `summary_line()` 79-101. A second hand copy is in `Snapshot::summary()` 162-189 (absolute versus `./` paths). Keep one spelling.

**A3. `vibe install --offline` in an opted-in project: the system-prompt line lands after the trailer** (#trailer #list #block #coverage)
```
✻ vibe.lock unchanged · nothing to re-resolve · 1 node up to date · 3s
✓ Installing packages · 3s
system prompt: unchanged → ./vibevm/vibespecs/boot/SYSTEM.md
```
Target:
```
✓ system prompt  unchanged · vibevm/vibespecs/boot/SYSTEM.md

✻ vibe.lock unchanged · nothing to re-resolve · 1 node up to date · 3s
```
Renderer: `prompt/build.rs` `Snapshot::summary()`, printed by the install command after the trailer. See also I4.

**A4. `vibe prompt flags --harness qwen`** (#coverage #palette #width #inline #meta)
```
QWEN_SYSTEM_IDENTITY_MD=/data/…/qwen-identity-interactive-bb388daac98c281e.md

note: `QWEN_SYSTEM_IDENTITY_MD` names a 2339-byte file: Qwen Code's OWN identity sentence … (3 long note: lines)
```
Target:
```
QWEN_SYSTEM_IDENTITY_MD=/data/…/qwen-identity-interactive-bb388daac98c281e.md
  the file holds Qwen Code 0.27.2's own identity sentence and the lane · 2339 bytes · interactive shape
  vibe agent qwen composes the file for the session it starts
```
Renderer: `crates/vibe-cli/src/commands/prompt/flags.rs` 141-145. The notes are composed in `commands/prompt.rs` `compose_launch_flags`.

**A5. `vibe agent nosuch`; `vibe prompt flags --harness nosuch`** (#refusal #inline #width)
```
✗ `nosuch` is not an agent launcher; this machine has `claude`, `codex`, … `fakeqwen`. Declare one as `[launchers.nosuch]` with `kind` and `command` in `/data/…/agents.toml`
```
Target:
```
✗ launcher_unknown  nosuch is not an agent launcher
  why   this machine has claude, codex, opencode, qwen, hermes, pi, fake, fakeclaude, fakecodex, …
  fix   declare [launchers.nosuch] with kind and command in ~/…/settings/agents.toml
  see   spec://org.vibevm.core/vibevm/common/PROP-076
```
Renderer: `crates/vibe-cli/src/commands/agent/launchers.rs` `resolve()` 111-121.

**A6. agents.toml with `kind = "nope"`, then any `vibe agent …`** (#refusal #inline)
```
✗ `[launchers.bad] kind = "nope"` in `/data/…/agents.toml` names no harness kind this build knows; they are `claude`, …
```
Target:
```
✗ launcher_kind_unknown  [launchers.bad] names kind nope, which this build does not know
  why   the kinds are claude, codex, opencode, qwen, hermes, pi
  fix   set kind in /data/…/settings/agents.toml
  see   spec://org.vibevm.core/vibevm/common/PROP-076
```
Renderer: `agent/launchers.rs` ~66-75.

**A7. `vibe agent add|use|remove|list` with launchers and trust lists** (#heading #list #meta #width #trailer #coverage #inline). This merges the keys area's trust-list finding.
```
vibe agent: added agent `myag`
1 agent definition(s) in /data/…/agents.toml; default: none
  effective trust — a group's package-authored code runs unasked when …:
    trusted:   org.vibevm.* [base]
    trusted:   org.example.* [user]
    untrusted: org.vibevm.ai-native [user] — overrides base
    written in /data/…/agents.toml: trusted_groups = org.example.*, org.example
  13 agent launcher(s) — `vibe agent <name>` starts one …:
    claude (kind claude) — claude [built-in]
    fake (kind claude) — /data/…/bin/fakeclaude [/data/…/agents.toml]
```
Target:
```
0 agent definitions · default none · ~/…/settings/agents.toml

── trust ──────────────────────────────────────────────────────────────────────

  org.vibevm.*          trusted    [base]
  org.example.*         trusted    [user]
  org.vibevm.ai-native  untrusted  · overrides base  [user]
  a group's package code runs unasked when a trusted entry covers it and no untrusted entry does

── 13 launchers ───────────────────────────────────────────────────────────────

  claude  (claude)  claude                     [built-in]
  fake    (claude)  /data/…/bin/fakeclaude     [agents.toml]

✻ added agent myag · /data/…/settings/agents.toml
```
Renderer: `crates/vibe-cli/src/commands/agent.rs` `edit()` 101, `list()` 125-174, `print_trust()` 182-213.

**A8. `vibe prompt check` (missing or stale)** (#refusal #gutter #list #meta #width #plain)
```
system prompt: stale — `.`
  reason: the template input `vibevm/vibespecs/boot/SYSTEM-TEMPLATE.md` changed since …
  fix: vibe prompt build
  /data/…/SYSTEM.md — 1209 bytes, 0adfc0c6c3cc
  note: the agent lane delivers 2 segment(s), 2079 bytes

✗ the system prompt of `.` is stale: the template input … — run `vibe prompt build`
```
Target:
```
✗ prompt_stale  the system prompt of . is stale
  why   the template input vibevm/vibespecs/boot/SYSTEM-TEMPLATE.md changed since the prefix was generated
  fix   vibe prompt build
  see   spec://org.vibevm.core/vibevm/common/PROP-076

  SYSTEM.md         1209 bytes · 0adfc0c6c3cc
  SYSTEM.meta.json  1305 bytes · 0a767ccad297
  AGENT-LANE.md     2079 bytes · f9521d1165a9 · 2 segments
```
Renderer: `crates/vibe-cli/src/commands/prompt/check.rs` `print_text()` 50-80, `artifact_line()` 82-91, and the `bail!` at 41-47. The TTY has a blank line before the bail that the pipe lacks.

**A9. `vibe prompt types`; `vibe prompt types --check`** (#gutter #list #meta #refusal #trailer)
```
created     .claude/agents/vibe-worker.md
unavailable .claude/agents/vibe-executor.md  (`org.vibevm.world/working-rules` is not installed …)
✗ subagent types are not current: .claude/agents/vibe-worker.md (missing); run `vibe prompt types`
```
Target:
```
✓ .claude/agents/vibe-worker.md    [created]
○ .claude/agents/vibe-executor.md  [unavailable]
  org.vibevm.world/working-rules is not installed here, so this type has no body

✻ wrote 1 subagent type · .claude/agents/
```
The `--check` form ends with `✗ types_not_current  1 subagent type is not current` and `fix   vibe prompt types`.
Renderer: `crates/vibe-cli/src/commands/prompt/types.rs` ~80-100.

**A10. `vibe check` with a generated prompt committed to git (system_prompt finding)** (#refusal #inline #width #block)
```
✗ system_prompt  the generated system prompt is conflict: vibevm/vibespecs/boot/SYSTEM.md is tracked by git; … — run vibe prompt build
```
Target:
```
✗ system_prompt  vibevm/vibespecs/boot/SYSTEM.md is a generated artifact tracked by git
  fix   git rm --cached vibevm/vibespecs/boot/SYSTEM.md
  at    vibevm/vibespecs/boot/SYSTEM.md
```
The current remedy (`vibe prompt build`) is wrong: only `git rm` fixes this. It also duplicates the boot_directory finding (A11).
Renderer: `crates/vibe-check/src/checks/system_prompt.rs:152`.

**A11. `vibe check` (boot_directory finding for a tracked SYSTEM.md or AGENT-LANE.md)** (#width #refusal #inline)
```
✗ boot_directory  git tracks vibevm/vibespecs/boot/SYSTEM.md, a generated system-prompt artifact. It is a deterministic function … (one paragraph)
```
Target:
```
✗ boot_directory  git tracks the generated artifact vibevm/vibespecs/boot/SYSTEM.md
  why   it is derived from committed inputs, so a tracked copy can go stale and be believed
  fix   git rm --cached vibevm/vibespecs/boot/SYSTEM.md
  at    vibevm/vibespecs/boot/SYSTEM.md
```
Renderer: `crates/vibe-check/src/checks/boot_directory/tracked_prompt.rs` 40-50.

**A12. `vibe user override init|status|disable|enable|bind --alias myov`** (#block #meta #trailer #gutter)
```
override initialized: myov — /data/…/project-overrides/ws33twTQ3OcvHL46VME71YwQ33otQ7HS
```
The same line prints for every action. After `disable` it still says "initialized".
Target. For disable:
```
✻ override myov disabled · /data/…/project-overrides/ws33…
```
For bind:
```
✻ bound this project to override myov · …
```
For status:
```
✓ override myov  initialized · /data/…/ws33…  [disabled]
```
When unbound:
```
○ override  unbound
```
Renderer: `crates/vibe-cli/src/commands/user_override.rs` 393-401. `report.enabled` and `action` are never rendered.

**A13. `vibe tree --layers --plain` and piped** (#heading #meta #block #list)
```
layer project — enabled — available
project: /data/…/proj
STATIC.md: (none)
packages: 0   roots: 0
columns: load  T=transitive  C=condition  S=in STATIC.md
```
The legend repeats per layer, and there is a trailing blank line.
Target:
```
── project layer ──────────────────────────────────────────────────────────────

  enabled · available · /data/…/proj
  STATIC.md (none) · 0 packages · 0 roots

── personal layer ─────────────────────────────────────────────────────────────
…
  columns: load  T=transitive  C=condition  S=in STATIC.md
```
The legend prints once.
Renderer: `crates/vibe-cli/src/commands/tree/layers.rs`. The TUI (`tree/tui/layers.rs`) says `Layer project (…)`.

#### inconsistent

**A14. `vibe agent fake -p hi` in a project that has not opted in** (#gutter #collapse #coverage #inline #meta)
```
system prompt: not generated — this project has not opted in (no `vibevm/vibespecs/boot/SYSTEM-TEMPLATE.md`)
note: this project has not opted in to a system prompt — starting `fake` unchanged; the agent reads its boot lane from disk
```
Target:
```
○ system prompt  not opted in · no vibevm/vibespecs/boot/SYSTEM-TEMPLATE.md · fake starts unchanged
```
Renderer: `prompt/build.rs` `summary_line()` 82-85 via `agent/launch.rs` 165; the duplicate note is at `launch.rs` 219-222.

**A15. `vibe install --offline --quiet`** (#coverage)
```
vibe install: vibe.lock unchanged — nothing to re-resolve (1 node up to date)
system prompt: rebuilt → ./vibevm/vibespecs/boot/SYSTEM.md (1211 bytes), lane → …
```
Target: one line.
```
vibe install: vibe.lock unchanged — nothing to re-resolve (1 node up to date) · system prompt rebuilt
```
Renderer: `prompt/build.rs` `Snapshot::summary()` 162-189, which is not gated on quiet.

**A16. `note:` lines in `vibe agent fake|fakehermes|fakepi` and `prompt flags --harness claude|hermes|pi`** (#coverage #gutter #inline #width #palette)
```
note: `--exclude-dynamic-system-prompt-sections` moves cwd, env info, …
note: subagent type `.claude/agents/vibe-worker.md` created
note: `[system_prompt.harness.hermes] delivery = "read"`, so the harness starts unchanged …
```
Target:
```
✓ subagent type  created · .claude/agents/vibe-worker.md
  --exclude-dynamic-system-prompt-sections keeps the slot cacheable: cwd, env and git status move to the first message
  hermes reads its boot files itself · delivery read
```
Renderer: `agent/launch.rs` 296, 333-340; `agent/launch/agent_types.rs` 25, 30-31, 61-75; `prompt/flags.rs` 145.

**A17. `vibe agent remove myag` when no definitions are left** (#refusal #inline)
```
✗ agent_unknown  agent `myag` is neither defined in agents.toml nor a built-in preset; known:
  fix   name a listed agent, see vibe agent list and vibe agent presets
        vibe agent list
        vibe agent presets
```
The `known:` list is empty, and the fix sentence repeats the two commands drawn under it.
Target:
```
✗ agent_unknown  agent myag is not defined in agents.toml
  why   no agent is defined there
  fix   vibe agent list
        vibe agent presets
  see   spec://org.vibevm.core/vibevm/common/PROP-064#selection
```
Renderer: the `vibe_app` `AgentError::Unknown` message.

**A18. `vibe agent add myag --preset claude` while the launcher list says `claude`** (#meta #inline)
```
✗ agent_definition_invalid  agent `myag` cannot be used: preset `claude` is not built in; presets: claude-code, codex, …
```
Target: one identifier per harness (see P14). Until then:
```
✗ agent_definition_invalid  preset claude is not built in · did you mean claude-code?
```
Renderer: `commands/agent.rs` launcher rows versus the `vibe_app` preset table.

**A19. `vibe prompt check` when equal, or when the project has not opted in** (#gutter #collapse #meta)
```
system prompt: equal — `.`
system prompt: equal — `.` has not opted in (no authored `vibevm/vibespecs/boot/SYSTEM-TEMPLATE.md`)
```
Target:
```
✓ system prompt  equal · .
  SYSTEM.md  1209 bytes · 0adfc0c6c3cc …
```
Not opted in:
```
○ system prompt  not opted in · no vibevm/vibespecs/boot/SYSTEM-TEMPLATE.md
```
Renderer: `prompt/check.rs` `print_text()` 51-64.

**A20. `vibe prompt prepare`; `vibe prompt capture`** (#gutter #list #meta #inline)
```
system prompt: prepared `.` — band P 1214 bytes, band U 2 file(s), band G 0 file(s), 0 unresolved
  P SYSTEM.md — 1214 bytes
system prompt: envelope for `.` — 3 instruction block(s) in the instruction role, 0 tool(s) before_instructions, …
```
Target:
```
✓ system prompt  prepared . · 0 unresolved · breakpoints 1214, 3001
  P  SYSTEM.md                          1214 bytes
  U  vibevm/vibespecs/boot/00-core.md   1487 bytes
```
The capture form adds `· offset N` to each row.
Renderer: `crates/vibe-cli/src/commands/prompt/prepare.rs` 61-95; `prompt/capture.rs` 117-170.

**A21. `vibe check` with findings, on a 100-column TTY and piped** (#heading #width #trailer #coverage #palette #block)
```
── 3 findings in /data/…/p2 ──────────────  (80 columns on a 100-column TTY)
3 errors, 0 warnings, 0 info

✗ vibe check: 3 errors (0 warnings)
vibe check: clean — every check passed against /data/…/p2
```
On the TTY, the warning headline loses its warn role after the accent reset on the code.
Target:
```
── 3 findings in /data/…/p2 ────────────────────── (to column 100)
…
✗ 3 errors · 0 warnings · 0 info
```
When clean:
```
✓ clean · every check passed · /data/…/p2
```
Piped output also needs the blank line after the progress row.
Renderer: `crates/vibe-cli/src/commands/check.rs`.

**A22. `vibe user status`; `vibe user init`** (#gutter #block #trailer #inline #meta)
```
the user project at /data/…/user-project is absent; run `vibe user init` to create it
initialized the user project at /data/…/user-project
```
Target. Status when absent:
```
○ user project  absent · /data/…/user-project
  vibe user init
```
Init:
```
✻ initialized the user project · /data/…/user-project
```
Init again:
```
✻ user project already initialized · …
```
Renderer: `crates/vibe-cli/src/commands/user.rs` 190-206.

**A23. `vibe user override bind --alias nope`** (#refusal #inline)
```
✗ override alias does not exist; initialize it explicitly
```
Target:
```
✗ override_alias_unknown  override alias nope does not exist
  fix   vibe user override init --alias nope
  see   spec://org.vibevm.core/vibevm/common/PROP-074
```
Renderer: `user_override.rs` ~300-310. Also "bound override project is unavailable" at 404.

**A24. `vibe user enable|disable`; `vibe tree --layers` naming and the TUI legend** (#meta #trailer #width)
```
personal layer enabled for this project
(tree) layer user — enabled — available
(TUI) Layers: Up/Down select · … · PgUp/PgDn scro
```
Target:
```
✻ personal layer enabled · proj
```
The tree should say `personal layer` too. The TUI legend should be cut with `…`.
Renderer: `user_override.rs` `set_user_enabled()` 461-465; `tree/layers.rs`; `tree/tui/layers.rs`.

#### minor

**A25. `vibe prompt flags --harness hermes|pi`: a stray empty first line** (#block)
Renderer: `prompt/flags.rs` 143, which prints an empty `shell_line`.
Target: `  pi reads its boot files itself · delivery read · no flags to pass`.

**A26. `vibe prompt path --part system` when stale** (#coverage #refusal #inline)
```
/data/…/SYSTEM.md
warning: `/data/…/SYSTEM.md` is stale (the template input … changed …) — run `vibe prompt build`
```
Target:
```
/data/…/SYSTEM.md
! SYSTEM.md is stale: the template input changed since the prefix was generated
  vibe prompt build
```
`--help` promises size, hash and freshness, but only the path prints.
Renderer: `prompt/path.rs` 33, 48-55.

**A27. Codex, OpenCode and Qwen version notices** (#refusal #inline #palette)
```
warning:   reason: this machine's Codex is 1 and vibe verified the launch carrier on 0.167.0 only. …
✗ this machine's opencode is 2.2.7 and no prompt-base set for that version is on it. an OpenCode agent's `system` REPLACES …
```
Target:
```
✗ prompt_base_missing  no prompt-base set for opencode 2.2.7 is on this machine
  why   an OpenCode agent's system replaces the harness's own prompt, so vibe needs that version's base
  fix   vibe install -g org.vibevm.opencode/opencode
```
An unparsable `--version` answer should be named as such.
Renderer: `crates/vibe-cli/src/commands/prompt/harness_version.rs` 160-170, 338.

### 3.2 Keyring, AI connections and bindings, trust, download headers

#### ugly

**K1. `vibe secrets list` and `secrets details`, at any width (three raw findings merged)** (#principle #list #heading #width #meta #plain)
```
Local keyring — store revision 5
┌───────────────────────────────┬───────┬─────────┬──────────────────────────────┬─────────────────┐
│ 2bf3accb-631e-4901-8e8b-d367b │ third │ api-key │ 810b4901-4e06-49f0-a10e-021c │ stored (hidden) │
│ 0da7861                       │       │         │ 53825291                     │                 │
```
The item id and revision are cut, and the user must paste them into `--expect-current`.
Target:
```
── local keyring · store revision 5 ───────────────────────────────────────────

  2bf3accb-631e-4901-8e8b-d367b0da7861  third  (api-key)  [value hidden]
      revision 810b4901-4e06-49f0-a10e-021c53825291
```
Renderer: `crates/vibe-cli/src/commands/secrets/human.rs` `items()` via `output/language/table.rs` (`Table::render_at`, `wrap_hard`).

**K2. `vibe secrets create|edit|rotate|remove --yes`** (#trailer #meta)
Create, edit and rotate reprint the keyring table. Remove prints only what is left and never says that `cc0ec34e…` was removed.
Target:
```
✻ created keyring item demo · cc0ec34e-5ec4-4875-8fc0-5a7aeb6a54b8 · store revision 1
✻ renamed cc0ec34e-… to renamed · store revision 3
✻ rotated the value of cc0ec34e-… · revision 9c4a8089-… · store revision 4
✻ removed cc0ec34e-… (renamed) · retained bytes not erased · store revision 5
```
Renderer: `crates/vibe-cli/src/commands/secrets.rs` `execute()`, which calls `render()`.

**K3. `vibe ai connections list|details|add|remove`, `ai connections default show|set|clear`, `ai bindings show|set`** (#coverage #list #meta #trailer #heading)
```
{
  "protocol": "vibe-ai-connections/1",
  "ok": true,
  "store_revision": 1,
  "items": { "91d2af49-…": { "current_revision": …, "secret_ref": …, "metadata": {…} } }
}
```
`default` and `bindings` print the same kind of document.
Target. List:
```
── ai connections · store revision 1 ──────────────────────────────────────────

  91d2af49-00b3-42d4-a589-56f2e4478fd2  x  (openai-chat-completions)  https://api.example.invalid · model m
      key 2bf3accb-… · revision 3a2aabf3-…
```
Empty list:
```
  No AI connections. Add one with
  vibe ai connections add --label <label> --endpoint <url> …
```
Writes end with a trailer:
```
✻ added connection x · 91d2af49-… · store revision 1
✻ default connection set to x (91d2af49-…) · store revision 2
✻ bound qwen to connection 91d2af49-… · store revision 4
```
Show forms:
```
✓ default connection  x · 91d2af49-… · store revision 2
  qwen  connection 91d2af49-… · metadata-only · store revision 4  [compatible]
      openai-chat-completions · stored-selection-only · Qwen 0.27.2 Linux proxy fixture
```
Renderer: `crates/vibe-cli/src/commands/ai.rs` `run()` lines 116, 140, 197.

**K4. `vibe ai setup` (attended after choosing qwen; `--agent pi --mode inherit-default </dev/null`; `--from-agent-alias fake`)** (#coverage #heading #list #width #question #trailer)
```
Selected metadata targets: {"qwen":"qwen"}
Unselected bindings preserved: [{"harness":"claude",…}, …]   (one ~900-column line)
Selected launcher alias and preset: {"fake":"qwen"}   (alias run: printed twice)
{ "protocol": "vibe-ai-setup/1", "applied": false, "preview": {…} }
? Apply exactly this metadata selection? …
{ "protocol": "vibe-ai-setup/1", "ok": true, "applied": true, … }
```
Target:
```
── ai setup plan · store revision 8 ───────────────────────────────────────────

  qwen      (qwen)  native → inherit-default · connection 8de5a668-…
  claude    unchanged · native  [unsupported]
  pi        unchanged · native  [compatible]

✓ Apply exactly this metadata selection?  yes

✻ bound 1 agent to the default connection · store revision 9
```
When not a TTY:
```
✻ previewed 1 binding · nothing written · apply with
  vibe ai setup --agent pi --mode inherit-default --apply-preview ai-setup/1:sha256:…
```
Renderer: `crates/vibe-cli/src/commands/ai/setup.rs` `run()` 131-150, 169.

**K5. `vibe ai setup --native-settings --agent pi [--agent qwen]`; `--set-default <id> --scope default-only`** (#coverage #question #list #trailer #refusal)
```
{ "protocol": "vibe-ai-native-settings/1", "applied": false, "preview": { "agent": "pi", "destination": "HOME/.pi/agent/models.json", … } }
Incompatible agents keep native authentication. Separate native files are not one atomic transaction.
```
Target:
```
? Write connection Default into native settings
  pi    ~/.pi/agent/models.json  [ready]
  qwen  ~/.qwen/settings.json    [ready]
  connection 8de5a668-… · https://api.example.invalid · model m
  ! separate native files are not written as one transaction
```
When not a TTY:
```
✻ previewed native settings for pi, qwen · nothing written · apply with
  vibe ai setup --native-settings … --apply-preview …
```
Renderer: `ai/setup/native_settings.rs` `run_adapter()` 122/147; `native_settings/set.rs` 185-192/238; `setup.rs` `default_scope()` 190/215.

**K6. `vibe install` of an untrusted package: the trust question** (#question #list #inline #palette)
```
  contribution: judged (script) Write the hook order marker
  contribution: maybe (script) Optional step that only runs with git present
? Run 2 installation contributions of `org.example/hooked@0.1.0` (group `org.example` is not trusted)? (y/n) › no
```
Target:
```
? Run 2 installation contributions of org.example/hooked@0.1.0?
  judged  (script)  Write the hook order marker                    needs command:sh
  maybe   (script)  Optional step that only runs with git present  when command_present git · optional
  ! group org.example is not trusted
✗ trust org.example  declined
```
Renderer: `crates/vibe-cli/src/commands/install/trust.rs` `question()` and the `judgment()` confirm closure.

**K7. `vibe install` of an untrusted package: the spinner redraws over the open question** (#question #block #fold)
```
? Run 2 installation contributions … › no⠸ Installing packages · 1s    ⠼ Installing packages · 1s …
```
Keystrokes were lost and had to be resent.
Target: no spinner frame while the question is open. The panel resumes after the `✓`/`✗` answer line.
Renderer: `install/trust.rs` `judgment()`. The `SlotConsentAsk` closure must run `prompts::confirm` inside `ctx.suspend_progress` (P9).

**K8. `vibe install` of an untrusted package, trust declined; also the `--json` envelope** (#refusal #inline #width #meta)
```
✗ `org.example/hooked@0.1.0` declares installation contributions and its group `org.example` is not
  trusted to run them: … (judged (script) …; maybe (script) …)
  fix   add org.example to trusted_groups in <settings>/agents.toml — and check … — or rerun with --assume-yes   (184 columns)
  see   REQ spec://org.vibevm.core/vibevm/common/PROP-065#ordinary-trust
```
Target:
```
✗ group_untrusted  org.example/hooked@0.1.0 may not run its 2 installation contributions
  why   group org.example is not trusted and the contributions were declined; nothing was run
  fix   add org.example to trusted_groups in /data/…/settings/agents.toml
        vibe install org.example/hooked@=0.1.0 --assume-yes
  see   spec://org.vibevm.core/vibevm/common/PROP-065#ordinary-trust
```
Renderer: `crates/vibe-install/src/error.rs:74`. The `<settings>` placeholder must become the real path.

**K9. `vibe ai setup --from-agent-alias fake` with a malformed agents.toml** (#refusal #gutter #width)
```
✗ `/data/…/agents.toml` is not a valid agent registry: TOML
  parse error at line 3, column 11
  |
3 | command =
  "/data/…/bin/fake"
  |
  ^^^^^^^^^^…
invalid type: string …, expected a sequence
```
Target:
```
✗ agents_invalid  /data/…/settings/agents.toml is not a valid agent registry
  why   line 3, column 11: command must be a list of strings, not a string
  fix   correct the file, or remove it and select a preset
        vibe agent use PRESET
  see   spec://org.vibevm.core/vibevm/common/PROP-064#agent-definition
```
Renderer: the `vibe-app` `AgentsConfig::load` error (it embeds the raw toml diagnostic) and P2.

#### inconsistent

**K10. `vibe secrets list --plain`; `TERM=dumb LC_ALL=C … --plain`** (#plain #gutter)
It still draws the Unicode box and ` — `.
Target: the ASCII set.
```
-- local keyring * store revision 7 ----
  <id>  third  (api-key)  [value hidden]
```
Renderer: `secrets/human.rs` `items()` (hard-coded ` — `); `table.rs` takes its glyph set from stderr only.

**K11. `vibe secrets list --quiet`; `vibe ai connections default show --quiet`** (#coverage)
They print the full table and the full JSON.
Target:
```
vibe secrets: 2 items · store revision 5
vibe ai: no default connection · store revision 3
```
Renderer: `secrets.rs` `render()`; `ai.rs` `run()`. Neither checks `ctx.is_quiet()`.

**K12. `vibe secrets remove <gone-id> … --quiet`** (#refusal)
```
✗ keyring item not found (violates spec://…#TS-USER-KEYRING; fix: list the keyring …)
```
Target: `✗ keyring_item_not_found  keyring item not found`.
Renderer: the quiet refusal path for `vibe_secrets::Error` (no code).

**K13. Keyring refusals: stale token; secrets/ at 0755; `details not-an-id`** (#refusal #inline)
```
✗ keyring revision changed; refresh metadata and retry
  fix   read the current revisions again and repeat the change against them
✗ private keyring storage is unavailable or failed protection checks
  fix   make the user settings directory and its secrets/ tree real directories that only …
```
Target:
```
✗ keyring_stale  the keyring changed since revision 1 was read
  why   store revision is now 2
  fix   vibe secrets list
  see   spec://org.vibevm.core/vibevm/common/PROP-000#TS-USER-KEYRING

✗ keyring_unprotected  private keyring storage failed its protection checks
  why   /data/…/settings/secrets is mode 0755; only its owner may access it
  fix   chmod 700 /data/…/settings/secrets
```
Renderer: the `vibe-secrets` `Error` Display texts.

**K14. Bare `bail!` refusals in secrets and ai** (#refusal #inline)
```
✗ --value-stdin requires non-terminal input
✗ logical removal requires explicit --yes consent; retained bytes are not erased
✗ clearing default connection requires explicit --yes
✗ connection unbinding requires explicit --yes; …
✗ binding mode requires exactly its applicable connection argument
✗ setup requires explicit --agent selection outside an attended terminal   (also for --from-agent-alias, which needs --mode)
✗ native settings require an explicit --connection
✗ protected input file unavailable, unsafe or oversized
✗ protected input must not be empty
```
Target, for example:
```
✗ consent_required  removing keyring item cc0ec34e-… needs --yes
  why   removal is logical; the retained bytes are not erased
  fix   vibe secrets remove cc0ec34e-… --expect-store 4 --expect-current 9c4a8089-… --yes
  see   spec://org.vibevm.core/vibevm/common/PROP-000#TS-USER-KEYRING
```
And for the alias case:
```
✗ setup_unattended  vibe ai setup for alias fake needs a binding mode outside an attended terminal
  fix   vibe ai setup --from-agent-alias fake --mode inherit-default
```
Renderer: `secrets.rs` `input()`/`execute()`; `ai.rs` `run()`; `ai/setup.rs` `run()`; `setup/native_settings.rs` `run_adapter()`.

**K15. `ai bindings set claude …`; `ai connections remove <bound id> --yes`; a replayed `bindings set`** (#refusal #inline)
```
✗ invalid nonsecret connection metadata
  fix   give a bounded label and model, a supported API kind and harness, …
✗ keyring item has live consumer references
✗ keyring revision changed; refresh metadata and retry   (for the connection store)
```
Target:
```
✗ binding_unsupported  claude cannot be bound to a connection
  why   claude's native settings have no OpenAI-compatible endpoint (capability unsupported)
  fix   vibe ai bindings show claude

✗ connection_in_use  connection 91d2af49-… is bound by qwen
  fix   vibe ai bindings set qwen --mode native --expect-store 4
```
A stale connection store must say "connection store", not "keyring".
Renderer: `ai.rs` `run()`, which passes `vibe-connections` errors through verbatim.

**K16. `vibe ai setup` attended onboarding** (#meta #question #block #inline)
```
No default AI connection exists.
? Create a default AI connection now? …
Default AI connection created: Default — 8de5a668-… — https://api.example.invalid
Default AI connection: Default — 8de5a668-… — https://api.example.invalid
? Reuse this default connection? (y/n)
```
Target:
```
? Create a default AI connection now?
  no default AI connection exists
✓ created default connection Default · 8de5a668-… · https://api.example.invalid
? Reuse the default connection?
  Default · 8de5a668-… · https://api.example.invalid
```
Renderer: `ai/setup/onboarding.rs` `ensure_default()` / `reuse_or_replace()` 246-308; `setup.rs:106` ("Claude connection setup skipped: …"); `setup/install.rs:421` ("Agent package {agent}: {outcome}").

**K17. `vibe ai setup`: the column of collapsed answers** (#list #question)
```
? Endpoint URL () › https://api.example.invalid✓ Endpoint URL  https://api.example.invalid
✓ API kind   openai-chat-completions
✓ Default model  m
```
Target: answer names padded to one column. An empty default is not drawn: `? Endpoint URL ›`.
Renderer: `crates/vibe-cli/src/output/prompts/ask.rs` `text()`/`confirm()` (dialoguer's own report) versus `prompts.rs` `answer()`/`answer_name()`.

**K18. Escape-able selectors: `ai setup --native-settings`, the `vibe secrets` Remove question, `--set-default` scope review** (#gutter #question #palette #coverage)
```
? Explicit native settings write — Escape keeps state ›
› Keep native settings unchanged
```
After Escape, the prompt stays on screen and nothing collapses. Other selectors use `❯`.
Target:
```
? Write connection Default into pi's native settings ›
❯ Keep native settings unchanged
```
On Escape it collapses to:
```
○ Write connection Default into pi's native settings  kept unchanged
```
Renderer: `prompts/ask.rs` `choose_opt_interruptible()` (hand-written `›`, no accent, no ASCII set). The prompt strings are in `native_settings.rs:128`, `set.rs:199`, `setup.rs:196`, `secrets.rs:212`.

**K19. agents.toml `trusted_groups = ["org.example.*", "**"]`** (#refusal #inline #width)
```
✗ trusted_groups_invalid  `/data/…/agents.toml` carries a trust entry vibe cannot read: `**` is not a trusted-group entry: `**` is not a pattern — …
  fix   correct the entry — each one is a group … in trusted_groups / untrusted_groups
        write the subtree once, as org.example.*
```
Target:
```
✗ trusted_groups_invalid  ** in trusted_groups is neither a group nor a subtree
  why   a subtree (org.example.*) already covers every depth below its root
  fix   replace ** in /data/…/settings/agents.toml with a group (org.example) or a subtree (org.example.*)
  see   spec://org.vibevm.core/vibevm/common/PROP-065#ordinary-trust
```
Renderer: the `vibe-core` `TrustLists` parse error via `vibe_app::effective_trust`.

**K20. `vibe install -g … --download-header-file` refusals** (#refusal #inline)
```
✗ the download header file `/data/…/headers` could not be read: No
  such file or directory (os error 2)
✗ `/data/…/headers` line 1 has no valid HTTP header name
  fix   name the header with letters, digits and !#$%&'*+-.^_|~ only
```
The backtick stripper deletes the legal `` ` `` from the character set.
Target:
```
✗ download_headers_unreadable  the download header file cannot be read
  why   /data/…/headers does not exist
  fix   point --download-header-file at a readable UTF-8 file of Name: value lines

✗ download_header_invalid  line 1 of the download header file has no valid HTTP header name
  fix   name the header with letters, digits and !#$%&'*+-.^_`|~ only
```
Renderer: `crates/vibe-core/src/download_headers.rs` `DownloadHeaderError`. Also: the stripper in `refusal_of` must not remove a quoted literal backtick.

#### minor

**K21. `vibe secrets` interactive menu** (#question #list #coverage)
```
  third (2bf3accb-…)  2bf3accb-…
✓ Local keyring — select item; Escape returns  third (2bf3accb-…) (2bf3accb-…)
No registered consumers at this observation; removal rechecks under lock.
? Remove third (2bf3accb-…)? Private bytes remain; Escape keeps item ›
```
Target:
```
? Keyring item ›
❯ Create item
  third  (api-key)  2bf3accb-…
✓ Keyring item  third
✓ Action        Remove item
? Remove third?
  2bf3accb-… · no registered consumers · private bytes remain
```
The removal refusal (`Item is used; … Consumer IDs: [json]`) becomes a `✗` block that lists the consumers.
Renderer: `secrets.rs` `interactive()` 205-313.

**K22. `vibe secrets references <id>`** (#heading #list)
```
Consumers of 2bf3accb-…:
  ai:91d2af49-…
No registered consumers reference cc0ec34e-….
```
Target:
```
── consumers of 2bf3accb-… ──────────
  ai:91d2af49-…  (ai connection)  x
```
Renderer: `secrets/human.rs` `references()`.

### 3.3 Network, site profile, self

#### ugly

**N1. `vibe dl <url> --headers`** (#block #gutter #heading #palette)
```
HTTP/1.0 200 OK
┌────────────────┬───────────────────────────────┐
│ Header         │ Value                         │
│ server         │ SimpleHTTP/0.6 Python/3.14.4  │
```
Target:
```
── response head · HTTP/1.0 200 OK ────────────────────────────────────────────

  server          SimpleHTTP/0.6 Python/3.14.4
  content-type    text/plain
  content-length  6
```
Renderer: `crates/vibe-cli/src/commands/dl/render.rs` `headers_text()`.

**N2. `vibe dl --test-proxy` with `[proxy] mode = "explicit"`** (#block #width #meta #refusal)
It draws a 189-column box at 100 columns, and the same failure is said three times.
Target:
```
✓ config           mode explicit · user config · extra_ca …/ca.pem
✓ no_proxy         gmail.com is not bypassed
✓ route            https://gmail.com/ via http://127.0.0.1:9
✗ proxy reachable  connection refused · 0s

✗ dl_proxy_problem  1 of 4 checks failed: proxy reachable
  why   connecting to the proxy http://127.0.0.1:9: Connection refused (os error 111)
  fix   check that the proxy runs and listens on that port
  see   spec://org.vibevm.core/vibevm/common/PROP-068#dl
```
Renderer: `dl/render.rs` `check_table()` / `check_lines()`, called from `dl/test_proxy.rs` `run()`.

**N3. `vibe dl <url> <dest>` piped, and `--show --plain`: an orphan child row** (#children #plain #heading #list)
```
✓ response  HTTP/1.0 200 OK · 0 ms

✓ └ Downloading f.txt · 0s
✓ transfer  f.txt · 0s
```
Target:
```
✓ route     http://127.0.0.1:18080/f.txt · mode direct · default
✓ dns       127.0.0.1 · 0s
✓ connect   connected · 0s
✓ response  HTTP/1.0 200 OK · 0s
✓ transfer  f.txt · 6 B · 0s

✻ downloaded /data/…/out/g.txt · 6 B · 0s
```
Renderer: `crates/vibe-cli/src/commands/dl.rs` (`task_transferring` plus `transfer::begin`, whose `TransferRecord` child the plain renderer writes).

**N4. `vibe dl <url> --show` on a TTY: the body is glued into the spinner line** (#block #fold)
```
⠙ transfer  f.txt   0 B of 6 B · 0 B/s · 0s        hello
```
Target: the phase rows finish, then a blank line, then the body.
Renderer: `crates/vibe-cli/src/commands/dl/write.rs` `write_stdout()`, which writes without `ctx.suspend_progress`.

**N5. `vibe dl <url> <dir>/`: the trailer is about 180 columns** (#width #trailer)
```
✻ downloaded /data/…/out/f.txt · 6 B · sha256 5891b5b5…6be03 · 0s
```
Target:
```
✻ downloaded /data/…/out/f.txt · 6 B · 0s
  sha256 5891b5b522d5df086d0ff0b110fbd9d21bb4fc7163af34d08286a2e846f6be03
```
Renderer: `dl/render.rs` `done()`.

**N6. `vibe dl --test-proxy` with a malformed `[proxy]` table in config.toml** (#refusal #block #palette #inline)
```
! user-level config could not be read: `/data/…/config.toml` is malformed: unknown field `url`, …
in `proxy` at line 4, column 1 (violates …; fix: …)
! remap layer skipped: … (same text)
✗ reading `[proxy]` from the user configuration: …
  why   unknown field `url`, …
in `proxy` at line 4, column 1
```
The first `!` is uncoloured; the second is yellow.
Target:
```
✗ config_malformed  ~/…/settings/config.toml is not valid TOML for vibe
  why   unknown field url in [proxy] at line 4, column 1; expected mode, https, http, no_proxy, pac,
        upstream, px_args, px_path, px_port, ca_file or revocation
  fix   repair the TOML at the reported location
  see   spec://org.vibevm.core/vibevm/VIBEVM-SPEC#configuration-sources-in-precedence-order
```
Renderer: `crates/vibe-cli/src/composition.rs:132`; `composition/remap.rs:360`; `dl.rs:377`.

**N7. `vibe tool px status`; `vibe self px status`** (#gutter #block #width #inline #coverage)
```
no px is installed in `/home/…/.vibe/opt/vibevm/tools/px`; `vibe self px install` reads `px-0.11.0-…tar.gz` from the release source or drop, and `--from …` takes a px of your own
```
This is about 230 columns. `self px status` adds `✓ px · 0s` and prints over its own spinner.
Target:
```
○ px  not installed · px 0.11.0 · ~/.vibe/opt/vibevm/tools/px
  asset  px-0.11.0-x86_64-unknown-linux-gnu.tar.gz
  install from the release source or drop, or from your own archive:
  vibe self px install
  vibe self px install --from <archive|directory|executable>
```
Renderer: `crates/vibe-cli/src/commands/vvm/bundle/px_lane.rs`, the status branch. The installed branch has `reports:`, `read from:` and similar rows.

**N8. `vibe self source show|set|reset`** (#gutter #heading #trailer #inline)
```
release source: localdir /data/…/drop
  from  [self] in /data/…/config.toml
  remap https://github.com/…/download → /data/…/drop (local layer; `vibe remap explain` shows it)
```
`set` and `reset` print this same text, with no word that anything was written.
Target:
```
✓ release source  localdir /data/…/drop
  from   [self] in ~/…/settings/config.toml
  remap  https://github.com/vibevm/vibevm/releases/download → /data/…/drop · local layer
  vibe remap explain

✻ release source set to localdir · /data/…/settings/config.toml
```
Renderer: `crates/vibe-cli/src/commands/vvm/bundle/release_source_view.rs` `show()`, `set()`, `store()`.

**N9. `vibe self releases`** (#gutter #meta #heading #palette)
```
releases at localdir /data/…/drop ([self] in /data/…/config.toml)
  1.0.13
* 1.0.12  (active, running)
  1.0.11  (installed)
```
Target:
```
── releases at localdir /data/…/drop ────────────── [self] in config.toml

  1.0.13
  1.0.12  [active]  [running]
  1.0.11  [installed]
```
Renderer: `release_source_view.rs` `run_releases_cmd()`.

**N10. `vibe artifacts where [org.vibevm.node/node]`** (#heading #list #meta #width #inline #block)
```
vibe releases: localdir /data/… ([self] in /data/…/config.toml)
  put each release's files into `<drop>/v<version>/`, e.g. `/data/…/drop/v1.0.12`:
package payloads: no drop — set `[artifacts] packages = "<dir>"` in ~/.vibe/config.toml
org.vibevm.node/node [linux-x64] node `node-v26.13.1-linux-x64.tar.gz` sha256 5186…: no-drop   (11 rows, ≈170 columns)
```
Target:
```
── vibe releases · localdir /data/…/drop ──────────────────────────────────────

  v1.0.12/DISTRIBUTIONS.json
  v1.0.12/vibevm-1.0.12-x86_64-unknown-linux-gnu.zip
  a bare vibevm-<version>-<target>.zip at the top is accepted too

! package payloads have no drop: set [artifacts] packages = "<dir>" in config.toml

── inputs of org.vibevm.node/node ─────────────────────────────────────────────

  linux-x64    node-v26.13.1-linux-x64.tar.gz    sha256 518674de…  [no drop]
```
Also add a blank line after the progress rows, and use lower-case progress headlines.
Renderer: `crates/vibe-cli/src/commands/artifacts.rs`.

**N11. `vibe self apply <site.toml> --dry-run | --diff`; `vibe self apply --show`** (#gutter #heading #list #meta #inline #width)
```
site profile `corp` would be applied (from /data/…/site.toml, sha256 c6d1ff6669e2)
install root: /data/…/iroot ($VIBEVM_INSTALL_ROOT)
registries, highest first:
  vibespecs-gitverse gitverse  default  https://gitverse.ru/vibespecs
proxy mode: none (from default)
next: … `vibe update --sources-only`
```
Target:
```
○ site profile corp  would be applied · sha256 c6d1ff6669e2 · /data/…/site.toml
  create  ~/…/settings/site-profile.toml

── effective settings ─────────────────────────────────────────────────────────

  install root     /data/…/iroot · $VIBEVM_INSTALL_ROOT
  release source   localdir /data/…/site/releases · site profile
  never contacted  github, gitverse
  proxy mode       none · default
  PATH             /data/…/iroot/opt/bin  [would skip]

── registries, highest first ──────────────────────────────────────────────────

  vibespecs           github    https://github.com/vibespecs   [default]
  vibespecs-gitverse  gitverse  https://gitverse.ru/vibespecs  [default]

  then, in each project resolved before this profile:
  vibe update --sources-only
```
Renderer: `crates/vibe-cli/src/commands/vvm/site/report.rs` `text()`, `effective_text()` (`{:<16}`), `where_text()`, `path_text()`.

**N12. `vibe self apply <site.toml> --no-fix-path --offline` (real apply)** (#trailer #list #width #block)
```
! `vibe-index` is not beside the imported payload in `…/bin`, so …
✓ Verifying local import payload · 0s
○ Installing px · skipped: no `px-0.11.0-…tar.gz` beside the binary; …   (≈150 columns)
✓ created  /data/…/versions/tag/1.0.12/1
imported tag:1.0.12#1
site profile `corp` applied (from …)
imported the running vibe … as tag:1.0.12#1
next: …   (no trailer)
```
Target:
```
✓ verify   local import payload · 0s
○ px       skipped: no px-0.11.0-x86_64-unknown-linux-gnu.tar.gz beside the binary
✓ copy     import payload · 0s
✓ record   imported instance tag:1.0.12#1 · 0s
✓ profile  corp written to ~/…/settings/site-profile.toml

✻ applied site profile corp · 5 steps · 1s · /data/…/settings/site-profile.receipt.toml
```
Renderer: `vvm/site/apply.rs`; `vvm/site/report.rs` `emit()`/`text()`/`px_text()`; `vvm/site/steps.rs`.

**N13. `vibe self doctor [--network]`** (#inline #gutter #heading #children #trailer #coverage #width)
```
✓ └ Checking build tools · 0s
✓ Checking self installation · 1s

vibe self doctor
  durable environment target: /data/…/.bashrc (Some(Bash)); observation Missing, managed block Absent, PATH entry Missing; …
  info git 2.53.0 (optional for binary instance)
  skip cargo not found (not required by binary instance)
  ok   active tag:1.0.12 #7
  -    no embedded registry …
all good.
```
`--network` prints exactly the same.
Target:
```
── self installation ──────────────────────────────────────────────────────────

○ durable environment  ~/.bashrc · bash  [PATH entry missing] [managed block absent]
✓ git                  2.53.0 · optional for a binary instance
○ cargo                not found · not required by a binary instance
✓ active               tag:1.0.12#7
✓ network trust        system verifier · 121 certificates · 1 extra CA from …/ca.pem
✓ network tls          https://gmail.com/ answered 301 over verified TLS

✻ doctor found no problems · 9 checks · 1s
```
Renderer: `crates/vibe-cli/src/commands/vvm/doctor.rs:288-293`, plus `doctor_layout.rs`, `doctor_paths.rs`, `doctor_network.rs`, `doctor_environment.rs`. `--network` must add its rows.

#### inconsistent

**N14. `vibe dl --test-proxy | cat` and `--plain`** (#plain #meta #gutter)
```
proxy reachable: fail — connecting to the proxy …; cause dl_connect_failed; fix: check that …
```
Target: drop this line. The `✗ proxy reachable` row and the refusal carry it, as on the TTY.
Renderer: `dl/render.rs` `check_lines()`.

**N15. `vibe dl https://example.com/ …`: the TLS row and the route row** (#meta #heading #list #block)
```
✓ route     https://example.com/ direct · mode direct (default)
✓ TLS       TLS 1.3 · trusted by system · CN=example.com · 53 ms
```
Target:
```
✓ route     https://example.com/ · mode direct · default  [direct]
✓ tls       TLS 1.3 · CN=example.com · 0s  [trusted by system]
```
Renderer: `dl/render.rs` `hop_rows()` (`row("TLS")`, `row("CONNECT")`, `format!("{} direct")`).

**N16. `vibe dl`: time is spelt `0 ms` on the phase rows but `0s` on the transfer row and the trailer** (#meta)
Target: one spelling per command (`0s`), or amend #meta to allow `51ms`, used everywhere.
Renderer: `dl/render.rs` `ms()`.

**N17. `vibe dl http://127.0.0.1:1/x <dest>`** (#refusal #inline #collapse)
```
✗ connect  connection refused

✗ dl_connect_failed  connecting to 127.0.0.1:1: Connection refused (os error 111)
  fix   check that the server (or the proxy) runs and listens on that port   (painted accent)
```
Target:
```
✗ connect  connection refused · 0s

✗ dl_connect_failed  could not connect to 127.0.0.1:1
  why   Connection refused (os error 111)
  fix   check that the server (or the proxy) runs and listens on that port
  see   spec://org.vibevm.core/vibevm/common/PROP-068#dl
```
Renderer: `dl.rs` (`DlError::class`); `dl/render.rs` `probe_rows()`/`print_rows()`.

**N18. `vibe dl … --show` with `[tls] extra_ca` set to a missing file or a garbage file** (#refusal #width #inline)
```
✗ dl_usage  could not read the extra certificate `/data/…/missing.pem`: No such file or directory (os error 2)
✗ dl_usage  the extra certificate `/data/…/garbage.pem` holds no certificate
```
Target:
```
✗ tls_extra_ca_unreadable  extra certificate /data/…/missing.pem cannot be read
  why   No such file or directory (os error 2) · [tls] extra_ca in ~/…/settings/config.toml
  fix   point [tls] extra_ca at a readable certificate file or a directory of *.pem / *.crt / *.cer
```
Renderer: `dl.rs`, where trust loading is mapped to the code `dl_usage`.

**N19. `vibe dl --test-proxy`: the config and no_proxy rows** (#meta #inline)
```
✓ config    mode explicit (user config) · user config · extra_ca …
✓ no_proxy  `gmail.com` is not bypassed
```
Target:
```
✓ config    mode explicit · user config · extra_ca …/ca.pem
✓ no_proxy  gmail.com is not bypassed
```
Renderer: `dl/test_proxy.rs` `run()` / `table_origin()` / `probe_checks()`.

**N20. `vibe tool px exec -- true`** (#refusal #inline)
```
✗ `[proxy]` configures no proxy, so there is nothing to lend
  fix   set [proxy] mode = "px" …, or pass --allow-direct to run the command with no proxy
```
Target:
```
✗ px_no_proxy  [proxy] configures no proxy, so there is nothing to lend
  fix   set [proxy] mode = "px" with pac or upstream in /data/…/settings/config.toml or the site profile
        vibe tool px exec --allow-direct -- true
  see   spec://org.vibevm.core/vibevm/common/PROP-068#proxy-tool
```
Renderer: `crates/vibe-cli/src/commands/tool/px.rs:176`.

**N21. `vibe self apply bad-site.toml --dry-run`** (#refusal #block #width)
```
✗ `/data/…/bad-site.toml` is not a valid site profile: unknown variant `on`, …
in `proxy.mode` at line 9, column 8
  why   (same text again)
  fix   repair the TOML at the reported location — the tables are schema, name, … [ai]
```
The table list in the fix omits `[tls]`, although `[tls]` is accepted.
Target:
```
✗ site_profile_invalid  /data/…/bad-site.toml is not a valid site profile
  why   proxy.mode at line 9, column 8: unknown variant on; expected explicit, px or none
  fix   repair the TOML at the reported location
  see   spec://org.vibevm.core/vibevm/common/PROP-019#site-profile
```
Renderer: `crates/vibe-core/src/site_profile.rs:202`.

#### minor

**N22. `vibe dl --quiet`** (#refusal #coverage)
On a refusal it prints the code twice plus the `violates …` tail. On success it prints nothing, although `--help` promises one summary line.
Target:
```
✗ dl_connect_failed  connecting to 127.0.0.1:1: Connection refused (os error 111)
vibe dl: downloaded /data/…/out/q.txt · 6 B
```
Renderer: `dl/render.rs` `done()`, which returns early on quiet, and the quiet error path in `dl.rs`.

**N23. `vibe dl <url> --plain` with no DEST** (#refusal)
The fix line repeats the command as prose and again as a bare command.
Target:
```
✗ dl_usage  a destination is required
  fix   vibe dl <url> <dest>
        vibe dl <url> --show
  see   spec://org.vibevm.core/vibevm/common/PROP-068#dl
```
Renderer: `dl.rs` (`DlError::local("dl_usage", …)`) and `refusal_of` (P2).

**N24. Bare `vibe self source`** (#refusal)
`✗ cannot resolve the exact source tree for this execution` has no code and no see.
Target:
```
✗ source_tree_unresolved  …
  see   spec://org.vibevm.core/vibevm/common/PROP-019#provenance
```
Renderer: `crates/vibe-cli/src/commands/vvm/error.rs:66`.

**N25. `LANG=C LC_ALL=C TERM=dumb … --plain` (dl, doctor)** (#gutter #plain)
The output still uses `✓ └`.
Target: the ASCII set, e.g. `+ route …`.
Renderer: glyph detection in `output/language/glyphs.rs` `GlyphSet::detect()`, used by `dl/render.rs` `print_rows()` and the progress rows.

**N26. Any command with a stale `$VIBEVM_HOME`** (#meta #width #inline)
```
! $VIBEVM_HOME is stale (env=/fast/tmp/…/branch/main/1); the running version is /home/…/tag/1.0.12/7 — open a new shell or run eval "$(vibe self env)"
```
This is about 200 columns.
Target:
```
! $VIBEVM_HOME is stale: /fast/tmp/…/branch/main/1, running ~/.vibe/opt/vibevm/versions/tag/1.0.12/7
  eval "$(vibe self env)"
```
Renderer: `crates/vibe-cli/src/main.rs:97`.

### 3.4 Registries, mirrors, search, show, kit

#### ugly

**R1. `vibe registry list` (this merges the network audit's three-layer finding)** (#heading #list #meta #palette #inline #coverage)
```
Registries (2; declared order)
  1. corp (primary)
     type:    localdir
     scope:   user
     url:     file:///…/reg
     org:
     host:    (local directory) (adapter: localdir)
     mirrors:
       - of=`mine` priority=5 url=file:///mirror/mine

vibe registry list: 2 registries, 0 mirrors, 0 overrides.
```
Target:
```
── registries · declared order ────────────────────────────────────────────────

  1  corp    localdir  file:///…/reg     · user · fqdn · ref main  [primary]
  2  mine    localdir  file:///home/me/registry · 1 mirror          [user]
     └ mirror  file:///mirror/mine · priority 5
  3  team    localdir  file:///…/site/registry                     [site]
  2 registries · 0 mirrors · 0 overrides
```
The last line is a dim hint. The `vibe registry list:` summary is for `--quiet` only.
Renderer: `crates/vibe-cli/src/commands/registry/config/list.rs` `run_list`.

**R2. `vibe registry add`; `vibe registry remove registry corp4`** (#block #gutter #meta #inline #trailer)
```
  Added `[[registry]]` `corp2` (type localdir, scope project) → file:///…/gitreg (publish: localdir)

vibe registry add: `corp2` registered in `/data/…/proj/vibe.toml` (1 total registry).
```
Target:
```
✓ added registry corp2 · localdir · project · publish localdir
  file:///data/…/gitreg

✻ registered corp2 · 1 registry in the project layer · /data/…/proj/vibe.toml
```
Remove ends with `✻ removed corp4 · 3 registries remain · …/vibe.toml`.
Renderer: `registry/config/add.rs:168-176`; `config/remove.rs:97-102,154-158`.

**R3. `vibe registry test`** (#heading #list #meta #gutter #palette)
```
Registry test
  corp4   file:///…/reg2    → unknown    (auth=none) — registry returned an unclassified failure
vibe registry test: 4/5 reachable
[exit 0]
```
Target:
```
── registry test ──────────────────────────────────────────────────────────────

✓ corp2   file:///…/gitreg  · reachable · auth none · index absent
✗ corp4   file:///…/reg2    · unknown · auth none · registry returned an unclassified failure
  4 of 5 reachable
```
The command should exit 1 when any registry fails.
Renderer: `registry/config/test.rs:250-279`.

**R4. `vibe registry test`; `vibe registry alias corp4 list`: a tracing WARN reaches stderr** (#gutter #palette #refusal #coverage)
```
2026-11-23T08:21:49.703705Z  WARN registry clone candidate failed url=file:///…/reg2 error=remote repository … (violates …; fix: …)
```
Target: nothing, because the `✗` block already says it. Under `-v`, show `! registry corp4 · clone candidate failed · file:///…/reg2 not found`.
Renderer: the `tracing` WARN from `vibe-registry` through the default subscriber in vibe-cli (P13).

**R5. `vibe registry alias corp add|list|remove`** (#block #gutter #list #inline #trailer)
```
✓ Writing the alias table · 13s
`qwen` now means org.vibevm.qwen/qwen-code in corp
qwen -> org.vibevm.qwen/qwen-code
withdrew the alias `qwen` from corp
```
Target:
```
✓ Writing the alias table · 13s

✻ qwen now means org.vibevm.qwen/qwen-code · registry corp · 13s
```
The list:
```
  node  org.vibevm.node/node-runtime
  qwen  org.vibevm.qwen/qwen-code
```
Remove: `✻ withdrew qwen · registry corp · 5s`. Use `→` as search does, not `->`.
Renderer: `crates/vibe-cli/src/commands/registry/alias.rs:300-321` `render`.

**R6. `vibe registry alias` refusals: remove a name not issued; `nosuch list`; `gh list`; add without `--replace`** (#refusal #inline #width)
```
✗ registry `corp` issues no short name `qwen` — `vibe registry alias corp list` shows the ones it does
✗ registry `gh` is a `github` registry — an alias table lives in a directory-layout registry's own `_index/aliases.toml`, … edit that one with `vibe-index alias`.
```
Target:
```
✗ alias_not_issued  registry corp issues no short name qwen
  fix   vibe registry alias corp list
  see   spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-008#short-name

✗ alias_table_unsupported  registry gh is a github registry and carries no alias table
  why   only monorepo and localdir registries keep _index/aliases.toml; a per-package registry keeps its index in a separate checkout
  fix   vibe-index alias
```
Renderer: `alias.rs` `bail!` messages.

**R7. `vibe registry alias corp add Bad_Name org.x/y`** (#refusal #inline)
```
✗ the alias table of registry `corp` would not stand:
  `Bad_Name` is not a legal package name (invalid package name `Bad_Name` — must be kebab-case (lowercase …)
  why   ) — an alias is typed exactly where a package name is typed, …
  fix   rename to kebab-case
```
Target:
```
✗ invalid_alias  Bad_Name is not a legal package name
  why   an alias is typed where a package name is typed, so it obeys the same grammar: lowercase letters, digits and inner single hyphens
  fix   vibe registry alias corp add bad-name org.x/y
  see   spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-008#pkgref
```
Renderer: `alias.rs` and `refusal_of` (nested parentheses, P2).

**R8. `vibe registry alias corp4 list` (a monorepo URL that is not a git repository)** (#refusal #inline #gutter #palette)
```
✗ capturing the mirror of registry `corp4` failed
  registry: corp4 — `file:///…/reg2`
  cause:    git exited with status 128 and vibe could not classify why
  fix:      read git's own output below; …
  why
git said:
  fatal: '…/reg2' does not appear to be a git repository
  fix   act on the cause and fix named above
```
Target:
```
✗ registry_unreachable  could not open registry corp4 to read its alias table
  why   git exited 128: /data/…/reg2 does not appear to be a git repository
  fix   vibe registry test
        vibe dl --test-proxy
  see   spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-002#failure-discriminator
```
Renderer: `crates/vibe-cli/src/commands/registry/layout_root.rs` `open` (via `alias.rs:111`). An alias read must not be called "capturing the mirror".

**R9. `vibe install qwen` with an issued alias, attended; also `vibe app versions node`, `app describe node`, `install -g node --plan-only` (this merges the apps audit's line printed twice)** (#block #gutter #plain #coverage #meta #width)
```
● Installing packages · 0s                         qwen → org.vibevm.qwen/qwen-code (alias in registry corp)
node → org.vibevm.node/node (alias in registry /data/…/registry)
node → org.vibevm.node/node (alias in registry /data/…/registry)
```
Target: printed once, before the panel, as a dim decision line.
```
  qwen → org.vibevm.qwen/qwen-code · alias in registry corp
```
Renderer: `crates/vibe-cli/src/commands/short_name.rs:243` (raw `eprintln!`) and `commands/app/short_name.rs:254` `ctx.decision`. `install -g` calls both: `personal.rs:210` and `app/global.rs:283`.

**R10. `vibe install qwen-code --unattended` (a bare name that no registry issues)** (#refusal #block #inline #meta)
```
✗ the short name `qwen-code` is not issued by any consulted registry; give the full name.
A short name exists only when a registry's own alias table issues it — …
consulted: corp, mirror
packages named `qwen-code`, none of them chosen for you — copy one in full: org.vibevm.qwen/qwen-code
e.g. `vibe install org.vibevm.qwen/qwen-code`.
```
All five lines are red; four of them start at column 0.
Target:
```
✗ short_name_not_issued  no consulted registry issues the short name qwen-code
  why   a short name exists only when a registry's alias table issues it; being named qwen-code grants a package nothing
  consulted  corp · mirror
  fix   vibe install org.vibevm.qwen/qwen-code
  see   spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-008#short-name
```
Renderer: `short_name.rs:176-210` `render_not_issued` and `:151` `render_collision`; `app/short_name/render.rs` has the same shape.

**R11. `vibe registry mirror corp --into mirror [--dry-run]`: the heading** (#heading #inline #width #plain)
```
Mirroring registry `corp` (file:///…/reg) → localdir `mirror` (/data/…/mirror) [dry-run]
```
Target:
```
── mirror corp into mirror · dry run ──────────────────────────────────────────
```
The full paths go in the trailer. The pipe needs the same blank line as the TTY.
Renderer: `registry/mirror.rs:100`; `target.rs:56-98`.

**R12. `vibe registry mirror corp --into mirror` (first and second run)** (#list #gutter #meta #trailer)
```
  org.vibevm.node/node-runtime@1.0.0 copied
vibe registry mirror: 3 copied, 0 updated, 0 unchanged, 0 snapshot(s) left as they are, 0 alarm(s), 0 unavailable; 3 fact(s) recorded.
```
Target:
```
✓ org.vibevm.node/node-runtime@1.0.0  copied
✓ org.vibevm.qwen/qwen-code@1.0.0     copied

✻ mirrored corp into mirror · 3 copied · 3 facts recorded · 5 steps · 4s · /data/…/mirror
```
On a re-run: `✻ mirror is current · 3 unchanged · …`. Zero counts are left out. An alarm row is `✗` in the alert role.
Renderer: `registry/mirror/render.rs` `render` and `action_word`.

**R13. `vibe registry mirror … --config mirror.toml --prune --dry-run`** (#heading #list #meta #inline)
```
  Selecting from `--config`
  --prune: 2 thing(s) to remove
    version org.vibevm.node/node-runtime@1.0.0 — no longer selected by `[select]` (org.vibevm.node/node-runtime/v1.0.0)
```
Target:
```
✓ Reading the target registry · 0s · selection from mirror.toml

── prune plan · 2 to remove ───────────────────────────────────────────────────

○ version  org.vibevm.node/node-runtime@1.0.0  no longer selected by [select] · org.vibevm.node/node-runtime/v1.0.0
```
Renderer: `mirror/prune.rs:357,418-431,455`; `mirror.rs:459`.

**R14. `vibe registry mirror gh --into mirror --dry-run` (gh is excluded by the source policy)** (#refusal)
```
✗ excluded HTTP endpoint https://raw.githubusercontent.com
  fix   use an admitted HTTP endpoint or a separately supported transport capability
```
Target: refuse before the run starts.
```
✗ source_policy_excluded  registry gh is disabled by the source policy [hosting github]
  why   mirroring it would read https://raw.githubusercontent.com, which exclude_hosting forbids
  fix   vibe registry list
  see   spec://org.vibevm.core/vibevm/common/PROP-073#SOURCE-POLICY
```
Renderer: `mirror/source.rs` / `org_api.rs` (no early `policy.excludes_endpoint` check).

**R15. `vibe search node`** (#heading #list #width #meta #inline)
```
query     : node
registries: 2 searched, 0 unreachable, 0 without index URL
  searched: corp, mirror

KIND    NAME            LATEST  SCORE  SOURCE  REGISTRY  DESCRIPTION
app     node-runtime    1.0.0   1      index   corp      A test application package …   (135 columns)
```
Target:
```
── search node · 2 registries searched ────────────────────────────────────────

  app  org.vibevm.node/node-runtime  1.0.0  A test application package for node-runtime · corp · score 1
  searched corp · mirror
```
Renderer: `crates/vibe-cli/src/commands/search/human.rs:20-95` (hard-coded widths, and the name without its group).

**R16. `vibe show config`** (#heading #list #meta #width #inline). This merges the network audit's finding.
```
Project: proj2 0.0.1 (/data/…/proj2)
Registries (2; primary first):
  1. corp (primary)
     url:    file:///…
     source: ~/.vibe/registry.toml
Mirrors (1):
  - of=`mine` priority=5 url=file:///mirror/mine (source: ~/.vibe/registry.toml)
Environment:
  VIBEVM_PUBLISH_TOKEN_GITVERSE  [source: default]
    Publish token for … (150-column description)
User config: /data/…/config.toml  (loaded)
Site profile: /data/…/site-profile.toml  (applied: corp)
```
`source` says `~/.vibe/registry.toml` even when VIBE_SETTINGS points elsewhere. There are no `[tls]`, `[proxy]` or `[self]` rows.
Target:
```
── configuration · proj2 0.0.1 ────────────────────────────────────────────────

── registries · primary first ─────────────────────────────────────────────────
  1  corp  file:///…/reg · ref main · fqdn · ~/…/settings/registry.toml  [primary]
     └ mirror  file:///mirror/mine · priority 5

── layers ─────────────────────────────────────────────────────────────────────
  user config   /data/…/settings/config.toml        [loaded]
  site profile  corp · /data/…/site-profile.toml    [applied]
  tls extra_ca  /data/…/ca.pem                      [user]
  proxy mode    none                                [default]

── environment ────────────────────────────────────────────────────────────────
  VIBEVM_PUBLISH_TOKEN_GITVERSE  unset  [default]
```
Empty sections are left out. Descriptions appear only under `-v`.
Renderer: `crates/vibe-cli/src/commands/show/config.rs` (363, 381, 403, 415-453) and `show/config/layers.rs`.

**R17. `vibe show configuration-data` (and the configuration-preview success path, from code)** (#coverage #list #plain)
```
{ "protocol": "vibe-package-configuration-data/1", "ok": true, "packages": [] }
```
Target:
```
○ no retained configuration data in this project
```
With data:
```
── configuration data ─────────────────────
  org.x/pkg@1.2.0
  └ port     8080
```
Renderer: `show/configuration_data.rs:56`; `show/configuration_preview.rs:57,88,192`.

**R18. `vibe kit init --file`; `vibe kit validate --file [--structure-only]`** (#block #gutter #trailer #heading #inline)
```
Created commented kit recipe; demonstration paths and hashes are not verified inputs.
Kit recipe structure valid; input availability and readiness NOT checked.
```
Target:
```
✓ created kit recipe /data/…/kit.toml
  demonstration paths and placeholder hashes; edit them, then:
  vibe kit validate --file /data/…/kit.toml
✓ kit recipe structure is valid
  ! inputs not checked
```
The init comment says `--file vibe-kit.toml` whatever `--file` was given.
Renderer: `crates/vibe-cli/src/commands/kit.rs:53,71,94`; `kit/build.rs:147`.

**R19. `vibe kit validate|build|init` refusals** (#refusal #palette #inline)
```
✗ kit input ancestor missing
✗ kit bundle input hash mismatch
✗ kit output parent must be current-user owned with mode 0700
```
On an attended TTY the `✗` is not in the alert role.
Target:
```
✗ kit_input_missing  the bundle input inputs/vibevm-1.0.12-…zip does not exist
  why   kit recipe paths are relative to /data/…
  fix   vibe kit validate --file kit.toml --structure-only

✗ kit_output_unsafe  output parent /data/… must be owned by you with mode 0700
  fix   chmod 700 /data/…
```
Renderer: `kit.rs:60-92,201`; `kit/build.rs:36`.

**R20. `vibe install org.acme/x --unattended` with a broken git registry** (#refusal #width #inline)
```
✗ violates REQ spec://…/PROP-009#INSTALL-CONSUMER-CONSTRAINTS: violates REQ spec://…/PROP-002#solver: source metadata is incomplete for ["org.acme/x"]; … fix surface: … (repeated)
```
Target:
```
✗ registry_unreachable  could not read registry brokengit while resolving org.acme/x
  why   git ls-remote file:///nonexistent/gitreg exited 128; with its metadata missing no version of org.acme/x can be chosen
  fix   vibe registry test
  see   spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-002#solver
```
The registry that failed must be named.
Renderer: the solver error chain from `vibe-workspace` (PROP-009) read by `refusal_of` (P2). The same shape appears in I8.

#### inconsistent

**R21. `vibe registry list --scope site` when empty** (#inline #width #block)
`No `[[registry]]` entries in the site profile (none applied). Use `--registry <path>` …`
Target:
```
○ no registries in the site profile · none applied
  vibe registry add <name> <url>
```
Renderer: `config/list.rs` `run_list`, empty branch.

**R22. `vibe registry add` with a duplicate name, and `--scope site`** (#refusal #inline)
Target:
```
✗ registry_exists  a registry named corp3 already exists in the project layer
  fix   vibe registry remove registry corp3

✗ scope_read_only  the site layer is not editable here
  why   the site profile is applied as a whole
  fix   vibe self apply <file>
```
Renderer: `config/add.rs`; `config/scope.rs`.

**R23. `vibe registry test` with a missing localdir and a missing git URL** (#refusal #meta)
```
  broken     file:///nonexistent/reg     → unknown    … unclassified failure
  brokengit  file:///nonexistent/gitreg  → reachable  (auth=none)
```
`vibe install` knows the root does not exist, and the missing git URL is shown as reachable.
Target:
```
✗ broken     file:///nonexistent/reg     · missing · registry root /nonexistent/reg does not exist
✗ brokengit  file:///nonexistent/gitreg  · unreachable · git ls-remote exit 128
```
Renderer: `config/test.rs` (probe classification).

**R24. `vibe registry alias corp list` when empty; `--quiet`** (#list #plain)
An empty table prints nothing. `--quiet` prints every row.
Target:
```
○ registry corp issues no short names
  vibe registry alias corp add <alias> <group>/<name>
```
Quiet: `vibe registry alias: 1 alias in corp`.
Renderer: `alias.rs:318-320` (the row loop sits outside the `!is_quiet` guard).

**R25. `vibe registry mirror` warns that the alias `node` was not carried, but the same run copies its target** (#refusal #meta #inline)
```
! the alias `node` was not carried — this mirror does not hold `org.vibevm.node/node-runtime`
  org.vibevm.node/node-runtime@1.0.0 copied
```
Target: no warning, because the run copies the target. A real warning reads `! alias node not carried · mirror holds no org.vibevm.node/node-runtime`.
Renderer: `registry/mirror.rs:215-240`, which checks against the target as it was before the copy.

**R26. `vibe registry mirror … --prune --unattended`; `… --package X --prune --dry-run`** (#refusal #inline #width)
Target:
```
✗ prune_consent_required  the plan above removes 2 things, and this run has nobody to ask
  fix   vibe registry mirror corp --into mirror --config mirror.toml --prune --yes
        vibe registry mirror corp --into mirror --config mirror.toml --prune --dry-run

✗ prune_needs_selection  --prune needs a declared selection
  why   --package and --group are a per-run override and are never recorded
  fix   vibe registry mirror corp --into mirror --config mirror.toml --prune
```
Renderer: `mirror/prune.rs:370-376`; `mirror/selection.rs`.

**R27. `vibe registry mirror https://github.com/vibevm --into mirror`** (#refusal #inline #width)
```
✗ no `[[registry]]` named `https://github.com/vibevm` in `vibe.toml`, … configured: corp, mirror
  fix   name a configured registry, or add one with vibe registry add
        vibe registry add
```
Target:
```
✗ registry_not_found  no registry named https://github.com/vibevm
  why   configured: corp · mirror
  fix   vibe registry add <name> https://github.com/vibevm
```
Renderer: `mirror/source.rs`.

**R28. `vibe registry mirror --keep-history` (judged from code)** (#refusal #coverage #meta)
`ctx.step("warning: the history of {repo} is {size} bytes, above the …-byte limit; …")`
Target: `! history of <repo> is 142.3 MB, above the 100 MiB limit · bundle not stored`.
Renderer: `mirror/history.rs:152`.

**R29. `vibe registry mirror` with `[[template]]` rows (judged from code)** (#list #children #meta)
`template {pkg}@{rev}: {n} version(s) selected … — …` and `payloads: … byte(s) …`
Target:
```
✓ template org.x/tpl@r3  12 versions selected · 1.0.0 … 1.11.0 · 2 to snapshot · 10 already there
  └ channel stable  1.11.0
  └ payloads  14 inputs · 3 in the drop · 41.2 MB to fetch · 58.0 MB in all
```
Renderer: `mirror/payloads/report.rs:126-201`.

**R30. `vibe search node`: the short-names block** (#heading #inline #width)
```
short names these registries issue (type these bare; every other hit needs its
qualified `<group>/<name>`):
  node → node-runtime
```
Target:
```
── short names ──────────────────────────────────────────
  node  org.vibevm.node/node-runtime · corp
  type these bare; every other hit needs its group/name
```
Renderer: `search/human.rs:96-106` (hard-wrapped at 80 by two `println!`).

**R31. `vibe show configuration-preview org.vibevm.qwen/qwen-code`** (#refusal #width #inline)
```
✗ package `…` configuration is not supported by this operation: ambient source layer is present … (spec://…#EFFECT-CONSUMERS; fix: …)
```
Target:
```
✗ configuration_unsupported  configuration preview of org.vibevm.qwen/qwen-code is not available here
  why   an ambient source layer is present or cannot be proven absent
  fix   use an operation that supports this configuration input
  see   spec://org.vibevm.core/vibevm/common/PROP-069#EFFECT-CONSUMERS
```
Renderer: `show/configuration_preview.rs` (the tail lacks `violates`).

#### minor

**R32. `vibe registry sync -g`** (#heading #block #plain)
`Refreshing the registry cache of /data/…/settings` is a prose line. The pipe and the TTY have different spacing. No skip rows or trailer are shown.
Target: a rule, `○ corp · skipped: a local directory registry is read in place`, then `✻ refreshed 0 registries · 1 step · 0s`.
Renderer: `registry/sync_home.rs:85`.

**R33. The progress root shows a generic "Command X · still running" label (`registry alias … add`, `prompt build --plain`). This merges the agents audit's minor finding.** (#plain #block #trailer)
```
● Command registry · still running · 15s
● Command prompt build · still running · 15s
```
Target: the root task carries the command's own headline (`● Writing the alias table · 15s`). On a TTY the spinner redraws in place; "still running" appears only in the redirected stream.
Renderer: the progress root task in `output/progress` (opened by `alias.rs:115` `layout_root`, and by the `prompt/build.rs` `run()` wrapper).

**R34. `vibe search zzzz`** (#block #list)
The full header plus `(no matches)`.
Target: `○ no package matches zzzz · searched corp · mirror`.
Renderer: `search/human.rs:59-71`.

**R35. `vibe show effective`** (#inline #plain)
The `vibe show effective: 3 sections, project `…`` summary goes to stdout after the document.
Target: stdout holds only the document. The summary is a dim stderr hint: `3 sections · /data/…/proj2`.
Renderer: `show/effective.rs`.

**R36. `vibe install x` with a missing localdir registry** (#refusal #inline)
```
✗ registry root `/nonexistent/reg` does not exist or is not a directory
```
Target:
```
✗ registry_missing  registry broken has no directory at /nonexistent/reg
  why   a localdir registry is read in place, and its root does not exist
  fix   vibe registry list
        vibe registry remove registry broken
```
Renderer: the localdir open error in `vibe-registry`.

**R37. clap usage errors (`vibe kit init /path`, `vibe registry remove corp4`)** (#refusal #palette #gutter)
The usage error uses clap's own bold red `error:` and `Usage:`.
Target:
```
✗ usage  unexpected argument /data/…/kit.toml
  fix   vibe kit init --file /data/…/kit.toml
  see   vibe kit init --help
```
Renderer: clap's default error formatter (`cli/kit.rs`, `cli/registry.rs`). Map clap `Styles` onto the five roles, at least.

### 3.5 Apps, versions, activation

#### ugly

**V1. `vibe app extras add node lodash` (no `--ecosystem`, the slot is not installed)** (#refusal #inline)
```
✗ the slot `node`'s ecosystems could not be read (slot `node` has no installed provider
  why   ); name one with `--ecosystem ID`
  fix   check vibe app list for the installed slots
```
Target:
```
✗ unknown_slot  slot node has no installed provider, so its ecosystems cannot be read
  why   vibe app extras add picks the ecosystem from the installed version when --ecosystem is not given
  fix   vibe app extras add node lodash --ecosystem npm
        vibe app list
  see   spec://org.vibevm.core/vibevm/common/PROP-059#alternatives
```
Renderer: `crates/vibe-cli/src/commands/app/extras/settings.rs:169` and `refusal_of` (nested parentheses, P2).

**V2. `vibe app versions org.vibevm.node/node` (TTY, pipe and `--plain` identical)** (#block #gutter #list #heading #meta #palette #inline #width)
```
org.vibevm.node/node: 406 version(s)
  26.13.0 (template) [lts, lts/lithium]
  … and 386 more (`--all` shows every one)
package `org.vibevm.node/node` · default (none) · versions select newest
```
Target:
```
── versions of org.vibevm.node/node ───────────────────────── 406 · newest first
  26.13.0  template   lts, lts/lithium
  24.22.2  overrides  lts, lts/krypton
  22.23.4  template   lts, lts/jod      [installed (default)] [in drop]
  (386 more; --all shows every one)

package org.vibevm.node/node · default none · versions select newest
```
There is no trailer: this is a listing.
Renderer: `crates/vibe-cli/src/commands/app/versions.rs` `print` 431-451, `row_line` 462-477, `trailer` 504-539.

**V3. `vibe app versions … --offline` and every refusal of this command** (#refusal #width #inline #meta)
```
✗ version_domain_unreadable  the version domain of `org.vibevm.node/node` could not be read: template_cache_missing: … at `/data/…/versions.json` and the offline posture forbids fetching it
  fix   correct the registry configuration, or run vibe app versions --installed …
        vibe app versions --installed
        run vibe app versions org.vibevm.node/node once with network access, then retry offline
        vibe app versions org.vibevm.node/node
```
Target:
```
✗ version_domain_unreadable  the version domain of org.vibevm.node/node could not be read
  why   template_cache_missing: no cached version list at ~/…/templates/org.vibevm.node/node/versions.json, and
        --offline forbids fetching it
  fix   vibe app versions org.vibevm.node/node
        vibe app versions --installed
  see   spec://org.vibevm.core/vibevm/common/PROP-075#TEMPLATE-CACHE
```
Renderer: `output/lines.rs` `refusal_of` / `fix_lines` (P2); the error text is in `app/versions.rs`.

**V4. `vibe app start node --unattended`** (#refusal #width #inline)
```
✗ the short name `node` is not installed — no package of that name is in this home's application index. This command acts only on … (≈330 columns)
```
Target:
```
✗ not_installed  the short name node is not installed in this home
  why   vibe app start acts only on installed applications, and this home's index has no package named node
  fix   vibe app start <group>/node
        vibe install -g <group>/node
  see   spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-008#short-name
```
Renderer: `crates/vibe-cli/src/commands/app/short_name/render.rs` `render_not_found`.

**V5. `vibe hook bash|zsh|fish|pwsh --yes` (also re-run, `--plain`, `--quiet`)** (#trailer #inline #width #coverage)
```
vibe hook: bash block written into `/data/…/home/.bashrc`; open a new shell or source it to apply now
```
A re-run with an identical block still says "written".
Target:
```
✻ hook written for bash · 0s · /data/…/home/.bashrc
  open a new shell, or source the file to apply it now
```
Re-run: `✻ hook unchanged for bash · 0s · …`.
Renderer: `crates/vibe-cli/src/commands/hook.rs:91-96`. `vibe_app::ensure_block` (`vibe-app/src/environment/blocks.rs:127`) must return whether anything changed.

**V6. `vibe app extras add|drop|import --ecosystem npm`** (#trailer #meta #inline #width #coverage)
```
vibe app extras add: 1 new in `[slot.node.extras.npm] add` (1 in all), in /data/…/config.toml
  the version you have now is unchanged; run vibe app extras apply node to put the list into it
```
`import` prints the same `vibe app extras add:` line.
Target:
```
✻ added 1 item to node's npm list · 1 in all · 0s · /data/…/settings/config.toml
  the version you have now is unchanged; to put the list into it:
  vibe app extras apply node
```
`import` says "imported 2 items"; `drop` says "declined corepack".
Renderer: `app/extras/settings.rs` `edit()` 121-130, import at 84.

**V7. `vibe app extras list node` (judged from code)** (#list #gutter #meta #heading #trailer #coverage #inline)
```
  {name} ({id})
    [x] {item} — {name} ({id})
    yours {add…}
  note: {notice}
✻ vibe app extras list: slot `node` at 22.23.4, 1 ecosystem(s) · 0s
```
Target:
```
── extras of node 22.23.4 ───────────────────────────────────── npm
✓ corepack   Corepack  recommended  [chosen]
○ yarn       Yarn      recommended  [not chosen]
✗ pnpm       pnpm      recommended  [dropped]
  lodash     ·         yours
  final list  corepack lodash
```
There is no trailer, because this is a listing.
Renderer: `crates/vibe-cli/src/commands/app/extras.rs` `report_listing` 351-418.

**V8. `vibe app extras apply|remove|self-upgrade node` (judged from code)** (#collapse #gutter #trailer #palette #meta)
```
  npm — failed
    <reason>
    log <path>
    retry vibe app extras apply node
✻ vibe app extras: slot `node` some ecosystem work did not finish; … · 3s   (ok role on failure)
```
Target:
```
✗ npm  install the extras · 3s · exit 1 · log ~/.vibe/cache/…/extras.log
  <reason>
  vibe app extras apply node

✻ extras of node partly applied · 1 failed · 3s · log ~/.vibe/cache/app-runs/…/   (alert role)
```
Renderer: `extras.rs` `report_run` 420-466; also `extras.rs:309`.

**V9. `vibe app migrate node FROM TO` (judged from code)** (#collapse #gutter #trailer #palette #inline #coverage)
```
  settings — not carried (import failed)
✻ vibe app migrate: slot `node` 22.23.4 → 24.22.2, some state was not carried · 4s
vibe app migrate: `X` declares no migration entry, so there is nothing to carry
```
Target:
```
✓ npmrc     carry ~/.npmrc · 1s
✗ settings  carry the global packages · 3s · import failed · log ~/…/import.log
  vibe app migrate node 22.23.4 24.22.2 --only settings

✻ migrated node 22.23.4 → 24.22.2 partly · 1 not carried · 4s · /…/work/   (alert role)
```
"Nothing declared" becomes a dim hint. The offer on install puts its command on its own accent line.
Renderer: `crates/vibe-cli/src/commands/app/migrate.rs` `report` 159-202, `nothing_declared` 152-156, the summary at 38, `offer` 206-227.

**V10. `vibe app describe node` (TTY identical to `--plain`)** (#heading #list #children #meta #palette #inline)
```
org.vibevm.node/node@26.13.0 — application `node`, 7 installer option(s)
  linux-x64 — Node.js 26.13.0 (linux/x86_64), result owned, portable true
    step 1. node (archive): Download and unpack …
    launcher node (command): bin/node
```
Target:
```
── org.vibevm.node/node@26.13.0 · slot node · 7 installer options ────────────
  linux-x64    Node.js 26.13.0  linux/x86_64  · result owned · portable
    └ 1. node  (archive)  Download and unpack the Node.js 26.13.0 runtime
    └ launchers  node, npm, npx → bin/node
```
Renderer: `crates/vibe-cli/src/commands/app/describe.rs` `print_outline` 124-175.

#### inconsistent

**V11. `vibe app versions node lts`: nested parentheses in the origin** (#list #meta)
`24.22.2 (published (overrides template)) [lts, lts/krypton]`
Target: `24.22.2  overrides  lts, lts/krypton`. Each row has one origin word, in a measured column.
Renderer: `versions.rs` `row_line` and `origin_label`.

**V12. `vibe app versions org.example/none`** (#refusal)
It prints `org.example/none: 0 version(s)` and exits 0.
Target:
```
✗ unknown_package  org.example/none is in no registry this run reads
  fix   vibe search none
  see   spec://org.vibevm.core/vibevm/common/PROP-075#VERSIONS-LIST-OUTPUT
```
Exit non-zero.
Renderer: `versions.rs` `print` 431-451.

**V13. `unknown_slot` from `app exec node@22`, `app alternatives node`, `app extras list|apply|remove|self-upgrade`, `app migrate`** (#refusal #inline)
```
✗ unknown_slot  slot `node` has no installed provider
  fix   check vibe app list for the installed slots
        vibe app list
```
Target:
```
✗ not_installed  node is not installed in this home
  why   vibe app exec runs an installed version; no installation provides the slot node
  fix   vibe install -g node@22
        vibe app list
  see   spec://org.vibevm.core/vibevm/common/PROP-059#alternatives
```
Three wordings now cover the same state. Use one.
Renderer: the `vibe_app` slot-lookup error. Callers: `app/exec.rs`, `extras.rs`, `migrate.rs`, `app.rs:451`.

**V14. `vibe app env --use node=22.23.4` (stderr)** (#refusal #inline #coverage)
`vibe app env: slot `node` wants `22.23.4`, which is not installed; run `vibe install -g <package>``
Target:
```
! node wants 22.23.4, which is not installed
  vibe install -g node@22.23.4
```
Renderer: `crates/vibe-cli/src/commands/app/env.rs:71-79` and `notices()` 400-430.

**V15. `vibe app env --write-version-file` when not installed** (#refusal #inline)
`✗ --write-version-file has no version to write: slot `node` is not_installed`
Target:
```
✗ not_installed  --write-version-file has no version to write: node is not installed
  fix   vibe install -g node@22.23.4
  see   spec://org.vibevm.core/vibevm/common/PROP-075#VERSION-FILE-WRITE
```
Renderer: `env.rs` `write_version_file` 95-132.

**V16. `vibe shell --use node=22`, attended, node not installed** (#refusal #coverage)
Nothing is printed, and the shell starts without node.
Target: the same notice as V14, followed by `the shell starts without it`.
Renderer: `crates/vibe-cli/src/commands/shell/mod.rs` `run`, which never calls `env::notices`.

**V17. `vibe hook fish </dev/null | cat` (no `--yes`, not a terminal)** (#refusal #block)
```

✗ reading the hook consent answer: IO error: not a terminal
```
Target:
```
✗ consent_required  vibe hook fish would write a managed block into ~/.config/fish/config.fish, and this run has nobody to ask
  fix   vibe hook fish --yes
        vibe hook fish --print
  see   spec://org.vibevm.core/vibevm/common/PROP-075#ACTIVATION-HOOK
```
There is no stray blank line.
Renderer: `hook.rs:58`, which checks only `ctx.is_unattended()` and not whether stdin is a terminal.

#### minor

**V18. `vibe app versions node --in-drop` with an empty drop** (#list #inline)
Target:
```
── versions of org.vibevm.node/node in the drop ──── 0
  (the drop /data/…/drop holds no payload of this package for linux/x86_64)
```
Renderer: `versions.rs` `print`; `versions/drop.rs`.

**V19. `vibe app versions --quiet`** (#coverage)
It prints two lines.
Target: one line, `org.vibevm.node/node: 406 versions · default none · versions select newest`.
Renderer: `versions.rs` `print`.

**V20. `vibe app env --write-version-file`, success (from code)** (#trailer #inline #coverage)
`vibe app env: wrote X to PATH` via `eprintln!`.
Target: `✓ wrote 22.23.4 to .nvmrc · /data/…/proj/.nvmrc`, on stderr so stdout stays eval-clean.
Renderer: `env.rs:70-76`; `app/version_file.rs` `report`.

**V21. `vibe shell` with no terminal, or with `--json` / `--unattended`** (#refusal)
Target:
```
✗ not_a_terminal  vibe shell needs stdin and stdout attached to a terminal
  fix   eval "$(vibe app env --use node=22)"
  see   spec://org.vibevm.core/vibevm/common/PROP-059#shell-command
```
Renderer: `shell/mod.rs:26-31`.

**V22. `vibe hook bash`, attended** (#question #inline #trailer)
```
? write the vibe version hook into `/data/…/.bashrc`? (y/n) › yes
✓ vibe hook  writing the block
```
Target:
```
? write the vibe version hook into ~/.bashrc  (y/n) › yes
✓ hook  write into ~/.bashrc

✻ hook written for bash · 0s · …
```
Renderer: `hook.rs:70-84`.

**V23. `vibe hook cmd --yes`** (#refusal #inline)
Target:
```
✗ unsupported_shell  cmd has no prompt hook; vibe hook takes bash, zsh, fish or pwsh
  fix   vibe shell
```
Renderer: `hook.rs:34-39`.

**V24. `vibe app list [-g]` on an empty home** (#heading #meta #inline #list)
`0 installed application(s)`, then `commands: …` and `new installations: … (library `install-root`)`.
Target:
```
  no applications installed

── places ────────────────
  commands           ~/.vibe/opt/bin
  new installations  ~/.vibe/opt/apps · library install-root
```
Renderer: `app/views.rs` `print_list:20`, `places()` 52-100.

**V25. `vibe app collection create|list`** (#heading #list #meta #trailer)
`1 collection(s) in /data/…/settings at revision 1`. Create reprints the listing.
Target: create ends `✻ created collection tools · revision 1 · 0s`. List is a rule plus rows.
Renderer: `app/catalog.rs:202`.

**V26. Bare `vibe install -g node` decided by a version file (from code)** (#inline #refusal #meta)
`! `/data/…/.nvmrc` asks for `22`, so `org.vibevm.node/node@22` is what this install resolves`
Target: a decision line, not a warning: `  .nvmrc asks for 22 · org.vibevm.node/node@22 · ~/…/nvm/.nvmrc`.
Renderer: `app/version_file.rs` `install_spelling:89`. Use `ctx.decision` instead of `ctx.diagnostic`.

**V27. `vibe app versions` notices; `vibe app outdated` / `vibe app report`** (#coverage #list #meta)
`eprintln!("vibe app versions: {notice}")`; `println!("  {}: {} → {latest} ({status}: {reason}){hidden}")`.
Target: `ctx.diagnostic` for notices. Outdated becomes a rule plus rows: `org.vibevm.node/node  22.23.4 → 24.22.2  [outdated]`.
Renderer: `versions.rs:446`; `app/report.rs` `render_outdated` 200-230.

### 3.6 Install, update, reinstall, init, transfers, remap

#### ugly

**I1. Slot plan rows in `vibe install … --assume-yes|--unattended`. This merges the keys audit's finding.** (#list #meta #inline #width #heading #gutter)
```
  will run `org.vibevm.fixture/x#greet@slot(org.vibevm.fixture/x@1.0.0)` — Greet the project — point
=slot:post-install, handler=script, provider=org.vibevm.fixture/x target=… tier=dependency
  skip (when `command_present = "pandoc-nope"` does not hold) `…#docs-only@slot(o
rg.vibevm.fixture/x@1.0.0)` — …
      when: command_present = "pandoc-nope"
      missing: command:nosuchtool
```
Target:
```
── plan for org.vibevm.fixture/x@1.0.0 · slot:post-install ────────────────────

  1.  greet          (script)  Greet the project                 needs command:sh
  2.  docs-only      (script)  Copy the docs when pandoc exists  [skip] · when command_present = "pandoc-nope" does not hold
  3.  optional-tool  (script)  Use an optional tool              [skip] · optional, unmet need command:nosuchtool
```
Metadata that does not fit drops to a dim line under the title column.
Renderer: `crates/vibe-cli/src/commands/lifecycle/slot.rs` `surface_plan` (lines 76-104); the same shape is in `lifecycle/plan.rs` `render_ritual:54` and `lifecycle/observer.rs` `render_cli_outcome`.

**I2. Per-contribution outcome lines (install, update)** (#collapse #list #gutter #meta #inline)
```
✓ └ greet  Greet the project · 0s · 1 line
  skip `org.example/x#docs-only@slot(org.example/x@1.0.0)` — provider=org.example/x target=…
post ran for lib
  ok `org.example/lib#greet@slot(org.example/lib@2.0.0)` — provider=… target=…
```
Target:
```
✓ └ greet          Greet the project · 0s · 1 line
○ └ docs-only      Copy the docs when pandoc exists · skipped: when command_present = "pandoc-nope" does not hold
○ └ optional-tool  Use an optional tool · skipped: unmet need command:nosuchtool
```
Child output (`post ran for lib`) is folded under its row with `│`.
Renderer: `lifecycle/slot.rs` `emit_transition_outcome`, reached from `install/observer.rs` `outcome`.

**I3. `vibe install org.example/slow --stop-file …` (stopped mid-run)** (#trailer #collapse #refusal #coverage)
```
○ └ Recording installation state · stopped
✗ └ wait  Wait a while · 2s · log …/wait.log
✗ Installing packages · 6s · package installation failed
[exit 130]
```
There is no line about the stop or the rollback.
Target:
```
○ └ wait  Wait a while · stopped after 2s · log /data/…/logs/wait.log

✻ stopped at wait · rolled back, nothing installed · 5s · log /data/…/install-steps/org.example/slow/1.0.0/…/
```
Renderer: `crates/vibe-cli/src/composition/outcome.rs` `finish` (JSON only on an acknowledged cancel); the stopped glyph is in `output/progress/rows.rs`.

**I4. `vibe install … --assume-yes`: the trailer** (#trailer #meta #width)
```
✻ materialised 1 package into vibedeps/ · regenerated boot for 1 node(s) · 3 lifecycle contribution(
s) selected, 3 executed, 1 ok, 0 fresh, 0 lifecycle notice(s) · 12s

✓ Installing packages · 12s
```
The text is cut mid-word on the TTY, the root row comes after the trailer, there is no log path, and "executed" counts the skipped rows.
Target:
```
✓ Installing packages · 12s

✻ installed org.vibevm.fixture/x@1.0.0 · 1 package · 1 boot node · 1 contribution ran · 2 skipped · 12s
  · log /data/…/install-steps/org.vibevm.fixture/x/1.0.0/…/
```
Renderer: `crates/vibe-cli/src/commands/install/report.rs` `ritual_meta` / `ritual_suffix` (`replacen(", ", " · ", 1)`); `install/direct.rs` `run_observed`, which calls `overall.finish()` after `render_finalized`.

**I5. `vibe install … --plan-only`** (#heading #list #meta #children #gutter)
```
Resolving 1 root package…
✓ Discovering versions for org.example/x · 0s
✓ Discovering versions for org.example/x · 0s

Preview: 1 selected packages
  org.example/x@1.0.0 — corp
```
The plan omits remaps, hostings and slot contributions, which the JSON carries.
Target:
```
✓ Discovering versions for org.example/x · 0s
✓ Discovering source candidates for org.example/x · 0s
✓ Resolving dependencies · 0s

── plan for 1 package ─────────────────────────────────────────────────────────

  org.example/x  1.0.0  corp  (file, excluded: github)
  1.  greet  (script)  Greet the project
  …
```
Renderer: `crates/vibe-cli/src/commands/install/preview.rs` `run_with_selected`.

**I6. `vibe install org.example/needy --assume-yes` (unmet need)** (#refusal #width #trailer)
```
── materialising 1 package into vibedeps/ ─────

✗ contribution `must` of `org.example/needy@1.0.0` at `slot:post-install` needs
  `command:nosuchtool`, which this host does not provide, so nothing was installed
  fix   provide command:nosuchtool, or declare the contribution optional = true so an unmet need ski
ps it
  see   REQ spec://…/PROP-065#needs
```
Target:
```
✗ slot_need_unmet  contribution must of org.example/needy@1.0.0 at slot:post-install needs
  command:nosuchtool, which this host does not provide; nothing was installed
  fix   provide command:nosuchtool, or declare the contribution optional = true so an unmet
        need skips it
  see   spec://org.vibevm.core/vibevm/common/PROP-065#needs

✻ failed at planning · nothing installed · 0s
```
Renderer: `crates/vibe-install/src/error.rs` (`SlotNeedUnmet` has no code); `refusal_of` (P2); `install/report.rs` draws "materialising" before the refusal.

**I7. `vibe install org.example/legacy` (a package with a `[hooks]` table)** (#refusal #width #inline)
```
✗ violates REQ spec://…/PROP-009#INSTALL-CONSUMER-CONSTRAINTS: violates REQ spec://…/PROP-002#solver: source metadata is incomplete for ["org.example/legacy"]; …
```
The real cause, a retired `[hooks]` table, never shows.
Target:
```
✗ retired_hooks_table  org.example/legacy@1.0.0 declares a [hooks] table, which is no longer part of the manifest grammar
  why   the [hooks] runner was removed; each script is now an [[extension]] contribution
  fix   replace [hooks] with one [[extension]] per script: point = "slot:post-install", …
  see   spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-020#LEGACY-HOOKS-REMOVED
```
Renderer: `refusal_of` (P2). The retired-hooks error in `crates/vibe-core/src/error.rs` must reach the reader through the registry path.

**I8. `vibe update org.example/lib --assume-yes` (1.0.0 → 2.0.0)** (#list #gutter #fold #heading #trailer #meta)
```
Re-resolving 1 package…
closure diff:
  ~ org.example/lib 1.0.0 -> 2.0.0
post ran for lib
✓ Discovering versions for org.example/lib · 0s   (×3, after the callbacks)
✓ created  org.example/lib 1.0.0 -> 2.0.0
✻ updated 1 package · 1 version bump · 12 steps · 2s
```
Target:
```
✓ Resolving selected package closure · 0s
✓ └ Selecting org.example/lib · 0s
…
✓ └ greet  Greet the project · 0s · 1 line

── closure diff ───────────────────────────────────────────────────────────────

  ~ org.example/lib  1.0.0 → 2.0.0

✻ updated org.example/lib 1.0.0 → 2.0.0 · 1 package · 9 steps · 2s
```
Renderer: `crates/vibe-cli/src/commands/update/draft.rs:210` (`ctx.created(bump)`); `update/scoped.rs:295`; `install/closure_diff.rs`.

**I9. `vibe reinstall [--force]`, and the agents audit's stale-template case** (#trailer #heading #block #inline #coverage #refusal #gutter)
```

Reinstall --force — re-fetch 1 package from source:
  flow:lib@2.0.0
…
Reinstalled — regenerated boot artifacts for 1 node from a fresh fetch.
(stale template, piped:)
system prompt: unchanged → ./vibevm/vibespecs/boot/SYSTEM.md
✗ no TTY available for confirmation; re-run with `--assume-yes` to reinstall non-interactively
```
Target:
```
── reinstall --force · re-fetch 1 package ─────────────────────────────────────

  org.example/lib@2.0.0

✓ └ Refetching org.example/lib · 0s
✓ Refetching locked packages · 0s
✓ Materialising locked packages and regenerating boot · 1s
✓ system prompt  rebuilt · SYSTEM.md 1213 bytes · AGENT-LANE.md 2091 bytes

✻ reinstalled 1 package from a fresh fetch · 1 boot node · 3 steps · 1s
```
With no TTY:
```
✗ confirmation_required  no TTY is available to confirm the reinstall
  fix   vibe reinstall --assume-yes
```
Do not print "unchanged" before the refusal: nothing has run yet.
Renderer: `crates/vibe-cli/src/commands/reinstall/force.rs:97,429`; `reinstall/regenerate.rs:81`; `reinstall/draft.rs:175-176`; `prompt/build.rs` `Snapshot::summary()`.

**I10. `vibe transfers watch`** (#gutter #meta #list #collapse)
```
2026-11-23T08:34:58.638Z started 337887:1 20.0 MB 0 B/s
2026-11-23T08:34:58.638Z finished 337887:1 20.0 MB
```
Target:
```
● http://127.0.0.1:18765/big.bin  other · 0 B of 20.0 MB · started 08:34:58
✓ http://127.0.0.1:18765/big.bin  other · 20.0 MB · 0s · 20.0 MB written
```
Renderer: `crates/vibe-cli/src/commands/transfers/view.rs` `event`. It never reads `disk_written_bytes`.

**I11. `vibe remap preview` (the refusal, and the success path from code)** (#coverage #refusal #list)
```
✗ remap preview requires explicit offline operation
(success) println!("{}", serde_json::to_string_pretty(&result)?);
```
Target:
```
✗ offline_required  remap preview reads only a verified local offer
  fix   vibe remap preview org.example/nothing --input in.toml --offline
```
Success:
```
── preview of org.corp/intranet@1.2.0 · local owned offer ───
  content   sha256:…
```
Renderer: `crates/vibe-cli/src/commands/remap/preview.rs` `run`.

**I12. `vibe update --package-configuration-review` (judged from code)** (#refusal #inline #width)
`package configuration review {state}; proposal {id}: {package} {from} -> {to}, …; added {added:?}, removed {removed:?}; …`
Target:
```
✗ package_configuration_review_required  org.example/lib 1.0.0 → 2.0.0 changes configuration group storage
  why   member sqlite → postgres for consumer ./vibe.toml; added org.example/pg; removed org.example/sqlite
  fix   vibe update org.example/lib --package-configuration-review <id>
  see   spec://org.vibevm.core/vibevm/common/PROP-069#DEFAULT-CONSENT
```
Renderer: `crates/vibe-cli/src/commands/update/review.rs` `ReviewError`.

#### inconsistent

**I13. Root heading and duplicate progress rows in any install. This merges the registries audit's `--plain` finding.** (#gutter #list #children #meta #plain #collapse)
```
Resolving 1 root package…
✓ └ Discovering versions for org.vibevm.fixture/x · 0s   (×2..×4)
✓ └ Reading Git metadata · 0s   (×32, HTTP registry)
✗ └ Discovering versions for org.acme/x · 0s · version discovery failed   (×2)
  2 root, 1 transitive — 3 packages total
```
Target: each block once, the parent before its children, and the failing block names its registry.
```
✓ └ Discovering versions for org.example/web · 0s · 4 git reads
✓ └ Resolving dependencies · 4s · 2 roots · 1 transitive · 3 packages
✗ Checking registry remote revision · brokengit · 0s · exit 128
```
Renderer: `install/events.rs` (`ResolvingRoots` via `ctx.heading`, `GraphSolved` with ` — `); `output/progress/rows.rs`; `command_progress.rs`.

**I14. `vibe install org.example/x` with no TTY and no `--assume-yes`** (#refusal #inline #heading)
```
── materialising 1 package into vibedeps/ ───
✗ no TTY available for confirmation; re-run with `--assume-yes` to apply this plan non-interactively
```
Target:
```
── plan for 1 package ───
  org.example/x  1.0.0  corp

✗ confirmation_required  this plan needs a yes, and this run has nobody to ask
  fix   vibe install org.example/x --assume-yes
```
Renderer: `install/confirm.rs:143`; `install/report.rs:70`.

**I15. `vibe update` with no change; `--all`; `--sources-only`** (#trailer #meta #list)
```
  closure unchanged (1 packages)
✻ updated 1 package · 0 version bumps · 11 steps · 2s
✻ re-resolved 1 package · 7 steps · 1s
```
Target:
```
✻ up to date · 1 package re-resolved · nothing moved · 2s
✻ sources refreshed · 1 package · nothing moved · 1s
```
Renderer: `update/draft.rs` `success_line`; `update/scoped/apply.rs`.

**I16. `vibe update` / `vibe reinstall` parked for the agent (from code)** (#trailer #inline #coverage)
`vibe update: parked for the hosting agent — {} task(s) await it; resume with `{}``. The backup lines also print at column 0.
Target:
```
✻ parked at agent tasks · 2 tasks await the hosting agent · resume with
  vibe update org.example/lib --resume
```
Use `language::block::parked_trailer`.
Renderer: `update/draft.rs`; `reinstall/draft.rs:157`.

**I17. `vibe init package org.demo/app1 --kind app`** (#heading #inline #trailer #meta)
```
Creating package `org.demo/app1` in `/data/…/ia1`
○ kept     CLAUDE.md · regenerated
  next: install packages with vibe install <group>/<name> …
✻ initialized package org.demo/app1 · 16 files created · 0 kept · 5s
```
Target:
```
── creating package org.demo/app1 (app, recipe) in …/ia1 ───
✓ updated  CLAUDE.md · regenerated
  edit the package manifest next
  vibevm/vibepacks/org.demo/app1/v0.1.0/vibe.toml

✻ initialized package org.demo/app1 · 11 files created · 5 regenerated · 5s · /data/…/ia1
```
Renderer: `crates/vibe-cli/src/commands/init/package.rs:152`; `init/helpers.rs` `report` (dedupe and counts).

**I18. `vibe init` refusals: prebuilt without a digest; `--link static` on a root; `--kind remap --link static`** (#refusal #inline)
```
✗ violates REQ spec://…/PROP-059#declaration: source/prebuilt requires --app-source-sha256; …; fix surface: init --app-* authoring inputs
✗ `--link` sets the boot snippet of a nested package, and a root declaration writes none
```
Target:
```
✗ app_source_digest_required  a source or prebuilt installer needs the input's SHA-256
  fix   vibe init package org.demo/app4 --kind app --app-install-way prebuilt --app-source-sha256 <64-hex>
  see   spec://org.vibevm.core/vibevm/common/PROP-059#declaration

✗ link_on_root  --link sets the boot snippet of a nested package, and a root declaration writes none
  fix   vibe init package <group>/<name> --link static|dynamic
```
Renderer: `init/app.rs`; `init/root_role.rs`; `refusal_of` (P2).

**I19. The install step log line** (#inline #meta #collapse #width)
`  log of `org.vibevm.fixture/x#greet@slot(…)`: /data/…/logs/greet.log`. On failure it prints twice.
Target: `✓ └ greet  Greet the project · 0s · 1 line · log …/logs/greet.log`.
Renderer: `install/observer.rs:278,303`.

**I20. `vibe install --verbose`** (#fold #plain #children #meta)
```
    Discovering versions for org.example/lib: checking local registry corp (file:///…/reg)
    Discovering versions for org.example/lib: 2 version(s) available
✓ └ Discovering versions for org.example/lib · 0s
```
Target:
```
✓ └ Discovering versions for org.example/lib · 0s · 2 versions
    │ checking local registry corp (file:///…/reg)
```
Renderer: `output/progress.rs:368`; `output/progress/plain.rs:101`.

**I21. Recommends: `--no-recommends` and the closure diff** (#inline #heading #list #refusal)
```
! `org.vibevm.fixture/recommender` recommends `…/companion`, which is not installed — declined by --no-recommends
closure diff:
  + org.vibevm.fixture/companion@1.0.0 (weak-chain)
  Recommended and installed: `…/companion` (by `…/recommender`), `…/companion` (by `…/unsatisfiable`)
```
The second attribution is wrong: unsatisfiable asked for `^9.0.0`.
Target:
```
! org.vibevm.fixture/companion not installed · recommended by org.vibevm.fixture/recommender · declined by --no-recommends

── closure diff ──────
  + org.vibevm.fixture/companion@1.0.0  recommended by org.vibevm.fixture/recommender  [weak-chain]
  suggested, not installed: org.vibevm.fixture/hint
```
Renderer: `install/events.rs` (`RecommendationSkipped`); `install/closure_diff.rs:228`.

**I22. Piped or `--plain` install versus TTY: block spacing** (#plain #block)
Piped output has no blank line between the package list and the next progress row.
Target: the same order and spacing as the TTY.
Renderer: `output/panel.rs`; `output/progress/rows.rs` (the plain writer does not call `language::page::before`).

**I23. `vibe remap explain <url>`** (#list #meta #heading #block)
```
0 matching row(s); chosen https://…
── any fetch ───
     origin  https://…
  no remap row matches this fetch
  chosen  https://…
```
Target:
```
── explain any fetch ───
  origin  https://github.com/org/repo/archive/v1.tar.gz
  digest  none declared
  policy  allow
  rows    no remap row matches this fetch
  chosen  https://github.com/org/repo/archive/v1.tar.gz
```
Renderer: `crates/vibe-cli/src/commands/remap.rs:147`; `remap/render.rs:123-137` (two left edges, at columns 5 and 2).

#### minor

**I24. `vibe init --unattended`: the full path in the rule, and "next:" hints** (#meta #inline #trailer)
Target: shorten the path in the rule. The trailer carries the full path. The hint's command goes on its own accent line.
Renderer: `init/mod.rs:244`; `init/helpers.rs` `report`.

**I25. Interactive `vibe init`: the identity hint** (#inline #question)
1.0.12 (binary f8a413124) prints a Russian hint under an English prompt. The source keeps backticks. An empty default draws `()`.
Target: English, no backticks, `? Group (reverse-DNS) ›`.
Renderer: `init/prompts.rs` `identity_introduction` (fixed after e13772fcc for the language; backticks remain).

**I26. `vibe install -g org.example/tool --plan-only`** (#block #plain #list)
`Selecting version` appears ×4. `recommends  org.example/helper (org.example/helper@1.0.0)` repeats the key. With `--no-recommends` the line disappears.
Target:
```
  recommends  org.example/helper@1.0.0  [planned]
  recommends  org.example/helper@1.0.0  [declined by --no-recommends]
```
Renderer: `app/plan_text.rs:126-141`; `command_progress.rs`.

**I27. `vibe transfers`; `vibe transfers history`** (#list #heading #meta)
`1 transfer(s) in the history` appears above the rule. The empty case says `0 active transfer(s) · 0 in the history`.
Target: `── history · 1 transfer ───`. Empty: `  no transfers in the history`.
Renderer: `transfers/view.rs` `listing`.

**I28. `vibe remap bind-source` (the refusal, and the success path from code)** (#refusal #trailer #inline)
Target:
```
✗ remap_not_held  org.example/nothing is not a held project remap
  fix   vibe remap list
```
Success: `✻ verified source binding for org.example/corp-mirror · recorded, not adopted or activated · 1s · vibe.lock`.
Renderer: `remap/bind_source.rs:27,88`.

**I29. The trailer step count depends on which rows were registered, and counts duplicate sub-rows (34)** (#trailer)
Target: count the finished blocks the reader saw.
Renderer: `output/lines.rs` `trailer_text_at` via `renderer.run_summary()`.

## 4. Commands not exercised, and why

**Agents and prompts**
- `vibe tree --layers -g`: no `-g` flag exists in 1.0.12. Judged through the project form.
- `vibe prompt path system|lane` (positional): rejected. `--part` was exercised.
- `vibe tree --layers` TUI interaction: only the first frame was captured, because `q` did not exit under `script(1)`. The TUI is exempt from PROP-067 (#coverage). Only the legend and naming were judged.
- A successful Codex/OpenCode/Qwen launch: the shim answers `--version` with "shim got 1 args", so the launch took the soft path. Judged from `launch.rs` and `flags.rs`.
- Hermes native-selection warnings: need a real Hermes. Judged from `launch.rs:146-201`.

**Keys and trust**
- The untrusted install refusal under `--unattended`: `--unattended` implies `--assume-yes` for the trust gate. It was judged from the attended decline and from `--json`.
- A world-readable download-header-file refusal: this does not exist in 1.0.12. A 0644 file is accepted silently. This is an observation, not a rendering finding.
- Empty-file and control-character header refusals: judged from `download_headers.rs`.
- The `ai setup` install offer answered yes: it would run a real `vibe install -g`. Judged from `setup/install.rs`.
- Applying native settings, and the `NativeSettingsSetFailure` path: they would write to HOME/.pi and HOME/.qwen. Only the previews were run.
- The `ai setup` replace-default path: keystrokes were lost to the progress reader (see K7). Judged from `onboarding.rs`.

**Network and self**
- `vibe dl -v` (TLS chain): judged from `render.rs` `hop_rows`.
- extra_ca shown as the trust source: this needs a local TLS server signed by a throwaway CA. The row shape is the same as N15.
- `--test-proxy` through px, and `px status` when installed: installing px is forbidden. Judged from `test_proxy.rs` and `px_lane.rs`.
- `self releases` against GitHub: the localdir drop was enough.
- `self install|update|import|remove|gc` and `px install`: excluded by the safety rules.

**Registries**
- Mirror with `[[template]]` / `[payloads]`, and `--keep-history`: need fixtures. Judged from code (R28, R29).
- Mirror from a GitHub org URL: a URL is refused, and github is excluded by the closed policy.
- The `show configuration-preview` success path and `--interactive`: refused in the sandbox. Judged from code (R17).
- A successful `kit build`: needs a real dist bundle and a 0700 output parent.
- `registry sync -g` and `search` against the built-in registries: network.

**Apps**
- `app extras list|apply|remove|self-upgrade` and `app migrate`, success and failure: need an installed slot, and installing writes under the real `~/.vibe/opt`. Judged from code (V7–V9).
- `install -g node` decided by a version file: fires only when node is already installed. Judged from `version_file.rs` (V26).
- Recommends companions in `install -g node`: the node fixture declares none.
- `--in-drop` with a populated drop: no drop layout was built.
- `app env --write-version-file` success: needs an installed slot (V20).
- `app start` in the foreground: nothing is installed.

**Install**
- `update --package-configuration-review`: needs a configuration-group fixture. Judged from `review.rs` (I12).
- The `remap preview` and `remap bind-source` success paths: need held remap fixtures (I11, I28).
- `update` / `reinstall` parked for the agent: no agent fixture (I16).
- `update` / `reinstall` with `--stop-file`: the runs were too short. They share `composition/outcome.rs` with I3.
- The Ctrl-C "Stop the operation?" question: excluded by the task.
- Disk-write events in `transfers watch`: never reached the human line. The code never reads the field (I10).

## 5. Proposed fix entries

Each entry covers one renderer area and at most about 500 changed lines, tests included.
Do them in this order: F1 and F2 first, because most refusal findings depend on them.
Each entry names an observable outcome and one test. Test names are proposals.

| # | renderer area (files) | findings | observable outcome | test |
|---|---|---|---|---|
| F1 | `output/lines.rs` `refusal_of`, `fix_lines`; `language/block.rs` `Block::render_at` | P2; V1, V3, R7, R20, I7, I18, N23, A17 | Nested parentheses parse. `violates REQ …; fix surface:` becomes `see` plus `why`. No `REQ ` in `see`. Each fix command appears once. The headline and values wrap at the viewport. Multi-line causes are indented under `why`. | `refusal_of_reads_nested_parens_and_req_chain` |
| F2 | ProgressStream glyph set and plain spacing: `output/progress/*`, `output/panel.rs`, `language/glyphs.rs` | P10, P11 glyphs; I13, I20, I22, I29, N25, R33 | Finished duplicates collapse. Parents print before children. Plain output has the TTY's blank lines. A dumb terminal gets ASCII. Verbose details fold with `│`. The root shows the command's headline. | `plain_stream_matches_tty_block_order` |
| F3 | `vibe-secrets` and `vibe-connections` error codes, and their Display text | K12, K13, K15, part of K14 | Every keyring and connection refusal starts with a code and has `why`/`fix`/`see`. A stale connection store is named as such. | `keyring_refusals_carry_code_and_fix` |
| F4 | `commands/secrets.rs`, `secrets/human.rs` (drop `Table`) | K1, K2, K10, K11, K21, K22, rest of K14 | The list is a rule plus rows, and ids are never cut. Each write ends with a `✻` trailer. Quiet prints one line. Plain prints ASCII. | `secrets_list_never_cuts_identifiers` |
| F5 | `commands/ai.rs` connections, default, bindings | K3, K11 (ai) | Human mode draws rows and trailers. JSON prints only with `--json`. | `ai_connections_human_mode_prints_no_json` |
| F6 | `commands/ai/setup.rs`, `setup/onboarding.rs`, `setup/native_settings*.rs` | K4, K5, K16 | The setup plan is a list under a rule. A preview ends with a trailer that holds the apply command. Nothing prints as JSON or as a 900-column line. | `ai_setup_preview_renders_plan_and_apply_command` |
| F7 | `output/prompts/ask.rs` (selectors, confirm, text) | K17, K18, V22 | One answer column. `❯` in the accent role, with an ASCII set. Escape collapses to `○ … kept unchanged`. No `()` for an empty default. | `interruptible_select_collapses_on_escape` |
| F8 | `commands/install/trust.rs`, `vibe-install/src/error.rs` (trust and slot-need codes) | K6, K7, K8, I6 | The trust question lists contributions as rows. No spinner draws while a question is open. `group_untrusted` and `slot_need_unmet` refusals have codes and real paths. | `trust_question_suspends_progress` |
| F9 | `commands/lifecycle/slot.rs`, `lifecycle/plan.rs`, `lifecycle/observer.rs` | I1, I2 | Slot plan and outcome rows are measured lists: name, handler, title, then dim metadata. No ` — `, no `key=value`, no backticked ids. | `slot_plan_rows_fit_viewport` |
| F10 | `commands/install/report.rs`, `direct.rs`, `preview.rs`, `events.rs`, `closure_diff.rs`, `observer.rs`, `confirm.rs` | I4, I5, I14, I19, I21, A3, A15 | The root row finishes before the trailer. The trailer is last, with a log path. `--plan-only` shows a rule, rows and slot steps. The closure diff is under a rule with `→`. Confirmation refusal is `confirmation_required`. | `install_trailer_is_last_line` |
| F11 | `composition/outcome.rs`, stopped-row glyph in `output/progress/rows.rs` | I3 | A stopped run prints `○ … stopped after Ns` and `✻ stopped at <step> · rolled back …`, then exits 130. | `stop_file_run_prints_stop_trailer` |
| F12 | `commands/update/draft.rs`, `scoped.rs`, `review.rs`; `commands/reinstall/*` | I8, I9, I12, I15, I16 | Bumps are rows, not "created". The trailer names what moved, or "up to date". Parked runs use `parked_trailer`. The reinstall heading is a rule and it ends with `✻`. The review refusal has a code. | `update_noop_says_up_to_date` |
| F13 | `commands/prompt/build.rs`, `check.rs`, `prepare.rs`, `capture.rs`, `types.rs`, `path.rs`, `flags.rs` | A2, A4, A8, A9, A14, A19, A20, A25, A26 | One system-prompt summary renderer: a step row inside other commands, a trailer standalone. `check` stale is `prompt_stale`. Artifacts are measured rows. Flags notes are dim hints. | `system_prompt_summary_has_one_spelling` |
| F14 | `commands/agent/launch.rs`, `launch/agent_types.rs`, `prompt/harness_version.rs` | A1, A16, A27 | Soft launch prints one `!` line plus a command. Notes become hints or step rows. `prompt_base_missing` has a code. | `soft_launch_prints_single_warning` |
| F15 | `commands/agent.rs`, `agent/launchers.rs`, `vibe-app` agent errors and preset names | A5, A6, A7, A17, A18, K9, K19 | Trust and launchers sit under rules as measured rows. Add, use and remove end with a trailer. Launcher, kind, agents.toml and trust-entry refusals have codes. Preset names match launcher names. | `agent_list_renders_trust_and_launcher_sections` |
| F16 | `vibe-check` `system_prompt.rs`, `boot_directory/tracked_prompt.rs`, `commands/check.rs` | A10, A11, A21 | A tracked artifact gives one finding, fixed by `git rm --cached`. Rules span the viewport. The closing line is `✗ 3 errors · …` or `✓ clean · …`. | `check_tracked_prompt_reports_once_with_git_rm` |
| F17 | `commands/user.rs`, `user_override.rs`, `tree/layers.rs`, `tree/tui/layers.rs` | A12, A13, A22, A23, A24 | Each override action prints its own trailer, and status shows `[disabled]`. Layers have rule sections named project, personal and override. The legend prints once and is cut at the width. | `override_disable_reports_disabled` |
| F18 | `commands/dl.rs`, `dl/render.rs`, `dl/write.rs`, `dl/test_proxy.rs` | N1–N5, N14–N19, N22, N23 | No box tables. `--show` writes the body after the rows. No orphan `└`. Lower-case `tls` row. One time spelling. Trailer within the width. `--quiet` success prints one line. | `dl_show_body_not_glued_to_progress` |
| F19 | `composition.rs`, `composition/remap.rs`, `main.rs:97`, the tracing subscriber setup | N6, N26, R4 | A malformed config gives one `config_malformed` refusal (or one `!` line when not fatal). The stale `VIBEVM_HOME` warning is short. No tracing WARN in human mode. | `malformed_config_reports_once` |
| F20 | `vvm/bundle/release_source_view.rs`, `px_lane.rs`, `commands/artifacts.rs`, `tool/px.rs`, `vvm/error.rs` | N7–N10, N20, N24 | Source, releases, px status and artifacts render as blocks or rows under rules. Set and reset end with a trailer. px and source refusals have codes. | `self_source_set_prints_trailer` |
| F21 | `vvm/site/report.rs`, `apply.rs`, `steps.rs`, `vibe-core/site_profile.rs` | N11, N12, N21 | The dry-run is a block plus `effective settings` and `registries` sections. Apply ends with `✻ applied site profile …`. `site_profile_invalid` lists `[tls]`. | `self_apply_dry_run_renders_sections` |
| F22 | `vvm/doctor*.rs` | N13 | Glyph rows under a rule. No Debug values. `--network` adds its rows. It ends with `✻ doctor found …`. | `doctor_rows_have_no_debug_values` |
| F23 | `registry/config/list.rs`, `add.rs`, `remove.rs`, `scope.rs`, `test.rs`; `show/config.rs`, `show/config/layers.rs` | R1, R2, R3, R16, R21, R22, R23 | List, show config and test print measured rows under rules. Add and remove end with a trailer. Test exits 1 on failure and classifies missing roots. | `registry_list_renders_measured_rows` |
| F24 | `registry/alias.rs`, `layout_root.rs`, `commands/short_name.rs`, `app/short_name/render.rs` | R5–R10, R24, V4 | Alias writes end with a trailer. The list uses columns and `→`. Alias and short-name refusals have codes. The alias decision prints once, not over the spinner. | `alias_decision_prints_once_outside_panel` |
| F25 | `registry/mirror.rs`, `mirror/render.rs`, `prune.rs`, `selection.rs`, `source.rs`, `history.rs`, `payloads/report.rs` | R11–R14, R25–R29 | A rule heading. `✓` rows per package. A `✻ mirrored …` trailer. The prune plan under a rule. An early `source_policy_excluded`. No spurious alias warning. | `mirror_rerun_says_current` |
| F26 | `search/human.rs` | R15, R30, R34 | Results are measured rows with group/name, within the viewport. Short names sit under a rule. One-line "no matches". | `search_rows_fit_viewport` |
| F27 | `show/configuration_data.rs`, `configuration_preview.rs`, `show/effective.rs`, `remap/preview.rs`, `remap.rs`, `remap/render.rs`, `remap/bind_source.rs` | R17, R31, R35, I11, I23, I28 | No JSON in human mode. One left edge in `explain`. Bind-source ends with `✻`. Remap and configuration refusals have codes. | `remap_preview_human_mode_prints_no_json` |
| F28 | `commands/kit.rs`, `kit/build.rs` | R18, R19 | Kit init and validate print a `✓` block with hints. Kit refusals have codes, paths and fixes, in the alert role. | `kit_refusal_names_input_path` |
| F29 | `app/versions.rs`, `versions/drop.rs`, `app/describe.rs`, `app/views.rs`, `app/catalog.rs`, `app/report.rs` | V2, V11, V12, V18, V19, V24, V25, V27 | Versions and describe are measured lists under rules. An unknown package is refused. Quiet prints one line. Collection create ends with a trailer. | `app_versions_unknown_package_is_refused` |
| F30 | `app/env.rs`, `shell/mod.rs`, `hook.rs`, `app/version_file.rs`, `vibe-app` `ensure_block` | V5, V14–V17, V20–V23, V26 | Hook prints `✻ hook written|unchanged`. env and shell print the same not-installed notice. No-TTY hook gives `consent_required`. A version-file choice is a decision line. | `hook_rerun_reports_unchanged` |
| F31 | `app/extras.rs`, `extras/settings.rs`, `app/migrate.rs`, the `vibe_app` slot error | V1 (code), V6–V9, V13 | Extras and migrate rows use glyphs. The trailer is in the alert role when anything failed. Edits end with `✻ added …`. One `not_installed` wording. | `extras_failed_run_has_alert_trailer` |
| F32 | `transfers/view.rs` | I10, I27 | Watch lines show the URL, a glyph and `· written`. History has a rule heading. | `transfers_watch_shows_url_and_written_bytes` |
| F33 | `init/package.rs`, `init/mod.rs`, `init/helpers.rs`, `init/prompts.rs`, `init/app.rs`, `init/root_role.rs` | I17, I18, I24, I25 | A rule heading. Correct kept/regenerated counts. A trailer with the path. Hint commands on their own line. Init refusals have codes. | `init_package_counts_regenerated_files` |
| F34 | `vibe-core/download_headers.rs`, backtick stripping in `refusal_of` | K20 | Header refusals have codes. The literal `` ` `` survives in the character set. | `download_header_refusal_keeps_backtick_char` |
| F35 | clap `Styles` and error rendering in `cli/*` | R37 | Usage errors use the five roles and the `✗ usage` refusal shape. | `clap_usage_error_uses_refusal_shape` |

F1, F2 and F10 touch shared code. Review their snapshot tests across all commands before merging.
