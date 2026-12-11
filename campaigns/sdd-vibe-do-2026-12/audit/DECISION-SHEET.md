# Mode 1 Decision Sheet (Product Freeze Gate) — `sdd-vibe-do-2026-12`

All 3 independent Mode 1 read-only audits (`Scout 1`, `Scout 2`, `Cold System & UX Skeptic`) completed against baseline `23cc5e649d8cb984c26f38eeecdb392bac09e54b`. 18 technical/hygiene findings are settled by code evidence in `audit/TRIAGE.md`. Only **3 product UX decisions (`M1-D1..M1-D3`)** require owner confirmation before freezing `CONTRACT.md` and entering Mode 2 / Mode 3:

## `M1-D1` — Переключение кампаний: ветка на месте (`git switch`) в одном чате vs отдельный `vibe wt` worktree
- **Факт из кода (`SK-07`):** Подпроцесс `vibe wt switch --create campaign/...`, вызванный агентом изнутри активного чата, создаёт соседнюю директорию на диске, но физически не может сменить `CWD` уже запущенной сессии агента (из-за чего следующие правки агента попали бы в старую папку на `main`).
- **Вариант A *(Рекомендуется / Advice)*:** В скилле кампаний (`steward-campaign`, вызываемом через `/vibe`, `/vos`, `/vsk`) поддержать оба режима честно:
  1. **По умолчанию внутри одного чата** — переключать ветку **на месте** (`git switch -c campaign/<slug>` от `main` после проверки чистоты дерева) + создавать выделенный `quickplan`-контекст этой ветки (и базовый trunk-контекст для `main`, чтобы `main` и кампании никогда не смешивались).
  2. **По явному запросу «в отдельном worktree / параллельном чате»** — создавать соседний слот через `vibe wt switch --create` и выдавать пользователю готовый путь для открытия второй параллельной сессии агента.
- **Вариант B:** Всегда требовать отдельный worktree `vibe wt` на каждую кампанию (тогда при переключении кампании пользователь всегда открывает новый чат в новой папке).

## `M1-D2` — Автоподключение SDD-пакетов в `vibe init` и целевые папки автопроекции скиллов при `vibe install`
- **Факт из кода (`SK-01`, Scout 1 §3):** Сейчас `vibe install` вообще не проецирует скиллы (требуется ручной `vibe skill install`). Проекция сразу во все 6 агентных форматов создала бы в каждом проекте 5 скрытых папок (`.agents/`, `.claude/`, `.opencode/`, `.qwen/`, `.pi/`), тогда как **`.agents/skills/`** покрывает сразу Antigravity, Codex и OpenCode, а **`.claude/skills/`** — Claude Code. Кроме того, все офлайн-тесты CLI запускаются с `VIBE_NO_DEFAULT_REGISTRY=1` / `--no-registry`.
- **Вариант A *(Рекомендуется / Advice)*:**
  1. `vibe init` автоматически прописывает `org.vibevm.sdd/{vibesdd|vibeopenspec|vibespeckit}` + `org.vibevm.sdd/bounded` (и `[recommends]` подтягивает `quickplan`), когда реестр активен (не передан `--no-registry` / `--no-sdd-flow` и не выставлен тестовый `VIBE_NO_DEFAULT_REGISTRY=1`, если не указан явный `--registry`). Все существующие офлайн-тесты остаются на 100% зелёными.
  2. `vibe install` автоматически создаёт стартовый `principles.xml` (bootstrap) и проецирует скиллы установленных SDD-пакетов в **`.agents/skills/` и `.claude/skills/`** (а в `.qwen/` или `.pi/` — только если эти папки уже присутствуют в репозитории).
- **Вариант B:** Не проецировать скиллы автоматически при `vibe install`, оставив ручной шаг `vibe skill install`.

## `M1-D3` — Адаптивность `/vibe-build` и `vibe specmap --check --with-change` в проектах без `specmap.toml` (и не-Rust проектах)
- **Факт из кода (`SK-02`, `SK-09`):** Базовый `vibe init` не создаёт `specmap.toml` (он появляется при подключении языкового AI-Native стека), поэтому безусловное требование `specmark` и `specmap --with-change` уронило бы первый же `/vibe-build` в чистом или полиглотном проекте.
- **Вариант A *(Рекомендуется / Advice)*:** Сделать трассировку кода адаптивной:
  - если `specmap.toml` есть в проекте — `vibe specmap --check --with-change <ID>` валидирует новые `specmark`-якоря по открытому ченжу в памяти (для всех 3 диалектов, не требуя пересборки `specmap.json` на диске до `fold`);
  - если `specmap.toml` отсутствует — `vibe specmap --check [--with-change <ID>]` штатно завершается с `0` (`skipped: no specmap.toml`), а `/vibe-build` и `*-do` проверяют тесты проекта и `vibe change check`, не выдумывая синтаксис `#[specmark::spec]` там, где стек не подключён.
- **Вариант B:** Требовать создания `specmap.toml` в каждом VibeSDD-проекте при `vibe init`.
