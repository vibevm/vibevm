# Product Contract — `unified-wt-agent-2026-12`

Date: 2026-12-09
Baseline SHA: `23e1176df003f5ab66e1ed2837c8894677b892d4` (`main`)
Status: **FROZEN (Owner Selections Recorded, Architectural Gate Cleared 2026-12-09)**

---

## 1. Frozen Owner Selections (Verbatim)

Owner directives (2026-12-09):
- «1) с одной стороны в изолированном синтаксисе `vwt exec claude` выглядит хорошо. Но для единого синтаксиса тогда лучше `vwt agent claude`. И вся механика должна перетекать - включая кэш-стабильные префиксы и тому подобное»
- «2) с другой стороны, хочется чтобы была какая-то команда типа `vibe agent claude +wt`, (именно `+wt` кажется это выглядит красиво, хоть и необычно), чтобы если человеку захотелось запустить агента в worktree он просто дописал `+wt` и этого бы хватило»
- «давай `+wt` содзает с автоименем, `+wt <name>` использует вручную заданное имя, а `+wtui` показывает пикер, `+wt +merge` или `+remove` задают стратегию, по-умолчанию стратегия `+ask` с интерактивным красивым выбором из списка опций. В идеале, команды `vibe worktree` должны иметь одинаковый или максимально похожий набор опций.»
- «не удаляем молча. К опциям которые что-то "не удаляют молча" добавляем автоматический флаг. Если можно сделать команды `+remove/force` и `+merge/force` вообще идеально. Это странный синтаксис, но он удобен для набора с клавиатуры. Интересно, может ли так наш парсер аргументов. А внутри уже эти флаги можно разложить по разным переменным, например отдельное `force_remove` и `force_merge`»
- «сразу удаляем `exec`»
- «принимаю все твои советы» (`D1a-1`, `D1b-1`, `D2-A`, `D3-A`, `D4-A`)

| Fork | Frozen Selection | Normative Rule |
|---|---|---|
| **D1a (`force_remove`)** | **`D1a-1`** | Separate `force_remove: bool` (`+remove/force` / `--force-remove`). Plain `+remove` requires `run_owned`, exit 0, clean tree, branch integrated into pinned launch base (preflighted **before** staging), and guarded lock-holder clearance (`Some(RemovalControls)`). `+remove/force` removes a **run-created** worktree even if unmerged (retaining recovery branch ref and printing its OID, `force_delete = false`) OR dirty/untracked via `vibe-wt`'s snapshot backup ref (`refs/vwt-backup/...`, refusing if backup fails), and even on non-zero agent exit — **still refusing** SIGINT/aborted wait, primary/main worktree, pre-existing/borrowed worktrees, and active lock holders (`kill_holders = false`). |
| **D1b (`force_merge`)** | **`D1b-1`** | Separate `force_merge: bool` (`+merge/force` / `--force-merge`). Plain `+merge` requires `run_owned`, exit 0, clean source, clean fast-forward into pinned launch base via `run_merge(keep = true, rebase = false, squash = false)`, followed by independent guarded removal (`Some(RemovalControls)`). `+merge/force` permits `vibe-wt`'s backed-up `squash` / `rebase` (`refs/vwt-backup/...` created first) when diverged or dirty — **still refusing** merge conflicts, non-zero exit, dirty target path overlap, primary/borrowed source, and active lock holders. If merge succeeds but post-merge removal is refused, report **merged / retained** (never claim rollback). |
| **D2 (Ownership)** | **`D2-A`** | Track `dir_created` and `branch_created` separately (`run_owned = dir_created && branch_created`). Bare `+wt` allocates a unique petname (non-Jinja, bounded collision retry) and requires fresh `git worktree add -b`. For any primary or pre-existing/borrowed worktree: `+ask` defaults to **Keep** (offering clean Merge only when eligible), and explicit `+remove` / `+remove/force` **refuses before launch** with a clear diagnostic. |
| **D3 (`+` Grammar & `--`)** | **`D3-A`** | Launcher is always first (`vibe agent <launcher> ...`; `+wt claude` gives clear usage error `put the launcher first: vibe agent claude +wt`). `+` modifiers are parsed in the contiguous wrapper header before `--`; unknown `+foo` typos in that header are rejected with `-- +foo` escape guidance. Bare `+wt` consumes the immediate next token as `<name>` iff it is a valid single-word branch-safe name (doesn't start with `-`/`+`, no whitespace, valid Git branch ref); `+wt "fix the bug"` → auto petname + prompt `"fix the bug"`; `+wt -- fix` → auto petname + prompt `fix`; `+wt=<name>` always explicit. Plain `vibe agent` preserves legacy `--` passthrough; worktree mode (`+wt`/`+wtui`/`vibe wt agent`/`vwt agent`) consumes the first `--` as the Vibe/native boundary (`-- --` forwards literal `--`). Mutually exclusive targets, strategies, and force bits; exit strategy without a worktree target on plain `vibe agent` is refused. |
| **D4 (Symmetry & `exec` removal)** | **`D4-A`** | **Delete `vibe wt exec` / `WtCommand::Exec` / `wt_exec.rs` immediately** (migrating `agent_path` to `commands/agent/paths.rs`, updating `mcp_inventory_tests.rs`, `cli_wt_parity.rs`, `vibe-wt` picker hint, docs, and specs). `vibe wt agent <launcher>` (`vibe worktree agent`), standalone `vwt agent <launcher>` (delegating via sibling `vibe[.exe]` with `PATH` fallback and `VIBE_VWT_DELEGATED=1` one-hop loop guard, zero Cargo dependency on `vibe-cli`), and standalone/hosted `Ctrl-E` picker ALL accept both `+` shorthands and long flags (`--worktree`, `--on-exit`, `--force-merge`, `--force-remove`, `--use-prefix`, `--no-prefix`, `--agy-carrier`, `--no-store-access`, `--dry-run`, `--json`) and run ONE unified `vibe agent` launch engine (named launchers, full `PROP-076`, `use_prefix`, `agy` dual carriers, stealth overrides, external `vibedeps` store access). Default target for `vibe wt agent` without selector: current registered worktree (`+keep`). |

---

## 2. Closed Vocabulary

- Target modifiers: `+wt`, `+wt <name>`, `+wt=<name>`, `+wtui`, `--worktree <branch|path>`
- Exit strategy modifiers & enum `WorktreeExitStrategy`: `Ask` (`+ask`, default for `+wt`/`+wtui`, degrades safely to `Keep` on non-TTY / `--quiet` / unattended), `Keep` (`+keep`), `Merge` (`+merge`, `+merge/force`), `Remove` (`+remove`, `+remove/force`); symmetric flags `--on-exit ask|keep|merge|remove`, `--force-merge`, `--force-remove`
- Distinct boolean fields: `force_merge: bool`, `force_remove: bool`
- Host subcommand: `vibe wt agent` / `vibe worktree agent` (replacing deleted `vibe wt exec`)
- Standalone subcommand: `vwt agent` (sibling `vibe[.exe]` delegation with `VIBE_VWT_DELEGATED=1` loop guard)
- Spec anchor: `spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT`
