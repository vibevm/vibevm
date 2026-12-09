# Vision — Unified Worktree Agent Engine (`vibe wt agent`, `vwt agent`, `vibe agent +wt`)

Campaign: `unified-wt-agent-2026-12`
Date: 2026-12-09
Baseline SHA: `23e1176df003f5ab66e1ed2837c8894677b892d4` (`main`)
Process: VibeSDD + Process Neon (Phase 0 Vision → Mode 1 Audit → Product Freeze & VibeSDD Change → Mode 2 Decompose & Gate F → Mode 3 Bounded Execution)

---

## 1. Owner Goal (Verbatim Directives, 2026-12-09)

1. **Unified agent launch engine across all surfaces:**
   > «1) с одной стороны в изолированном синтаксисе `vwt exec claude` выглядит хорошо. Но для единого синтаксиса тогда лучше `vwt agent claude`. И вся механика должна перетекать - включая кэш-стабильные префиксы и тому подобное»
   > «сразу удаляем `exec`»
2. **Ergonomic `+` modifier grammar for launching any agent in a worktree:**
   > «2) с другой стороны, хочется чтобы была какая-то команда типа `vibe agent claude +wt`, (именно `+wt` кажется это выглядит красиво, хоть и необычно), чтобы если человеку захотелось запустить агента в worktree он просто дописал `+wt` и этого бы хватило»
   > «давай `+wt` содзает с автоименем, `+wt <name>` использует вручную заданное имя, а `+wtui` показывает пикер, `+wt +merge` или `+remove` задают стратегию, по-умолчанию стратегия `+ask` с интерактивным красивым выбором из списка опций. В идеале, команды `vibe worktree` должны иметь одинаковый или максимально похожий набор опций.»
3. **Safe exit strategies + explicit `/force` modifiers:**
   > «не удаляем молча. К опциям которые что-то "не удаляют молча" добавляем автоматический флаг. Если можно сделать команды `+remove/force` и `+merge/force` вообще идеально. Это странный синтаксис, но он удобен для набора с клавиатуры. Интересно, может ли так наш парсер аргументов. А внутри уже эти флаги можно разложить по разным переменным, например отдельное `force_remove` и `force_merge`»

## 2. Target User Outcomes

1. **One single launch engine (`vibe agent`):**
   - Retire the split/simplified launcher in `wt_exec.rs` (`vibe wt exec` removed!).
   - Every launch surface — `vibe agent`, `vibe wt agent`, `vibe worktree agent`, `vwt agent` (delegating to sibling `vibe`), and the `Ctrl-E` picker — executes **one shared launch pipeline** carrying full `PROP-076` cache-stable prefix delivery across all 7 harnesses (`claude`, `codex`, `opencode`, `qwen`, `hermes`, `pi`, `agy`), named launchers from `agents.toml`, universal user-only `use_prefix`, `agy` dual carriers (`hook`/`agent`), Pi/Hermes native bootstrap, Claude `vibe-worker` + `--exclude-dynamic-system-prompt-sections`, Codex top-level profile, Qwen identity sampling, stealth overrides, external `vibedeps` store access (`--add-dir` / `--include-directories` / `VIBE_VIBEDEPS_STORE_ROOT`, `--no-store-access`), and `--dry-run` / `--dry-run --json`.
2. **Ergonomic `+` worktree modifiers (shared by `vibe agent` and `vibe wt agent` / `vwt agent`):**
   - Target selection:
     - `+wt` → create a new worktree with an auto-generated petname (`vibe-wt` petname generator), hydrate it, launch agent there.
     - `+wt <name>` / `+wt=<name>` → open or create worktree `<name>`, hydrate it, launch agent there.
     - `+wtui` → open interactive TUI worktree picker (with "+ create new worktree" option), launch agent in selected worktree.
   - Post-exit lifecycle strategy (default `+ask`):
     - `+ask` (default on interactive TTY; safe fallback to `+keep` on non-TTY / unattended / `--quiet`): styled interactive menu after agent exits (*Keep / Merge / Remove*).
     - `+keep`: keep the worktree without prompting (prints path + next-step hint).
     - `+merge`: merge branch into base & remove worktree ONLY when agent exited 0 and working tree/merge are clean; otherwise keep worktree and report clearly.
     - `+merge/force` (`force_merge = true`): explicit opt-in force override for merge path.
     - `+remove`: remove worktree ONLY when clean / safe (never silently delete dirty/unmerged work!); otherwise keep worktree and report clearly.
     - `+remove/force` (`force_remove = true`): explicit opt-in force removal (`--force`).
   - Equivalent `--worktree`, `--on-exit`, `--force-merge`, `--force-remove` flags in `vibe wt agent` / `vwt agent` so CLI options and `+` shorthands stay symmetric.
3. **Full retirement of `vibe wt exec`:**
   - Remove `WtCommand::Exec` (`vibe wt exec` / `vibe worktree exec`), replace with `WtCommand::Agent` (`vibe wt agent` / `vibe worktree agent`), add `vwt agent` forwarding in standalone `vibe-wt`, update Ctrl-E picker, MCP inventory, help, docs, and tests.

## 3. Out of Scope / Non-Goals

- Changing `PROP-076` prefix formats or `agy` carrier semantics (already completed in `agy-prefix-2026-12`).
- Modifying unrelated `vibe-wt` git plumbing (`promote`, `relocate`, `df`, `doctor`, `reap`) beyond calling `vibe-wt`'s existing `switch` / `merge` / `remove` / `picker` / `petname` APIs.
- Pushing or publishing without explicit owner request.
