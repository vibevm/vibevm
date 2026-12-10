//! Bilingual (EN / RU) contextual help mini-articles for interactive `vibe init`.

use crate::commands::tg_i18n::{UiLang, current_lang};

/// Interactive wizard field identifier for contextual `[F1]` help.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum InitField {
    Location,
    ProcessMode,
    StealthSpecs,
    StealthCwdRole,
    SourceDir,
    VibeDirChoice,
    VibeDir,
    StealthAlias,
    StealthMaterialize,
    CommitDeps,
    Group,
    Name,
    Role,
    Version,
    Author,
    License,
    Description,
    Format,
    SpecFormat,
    Materialization,
    Kind,
}

/// Active UI language (`vibe.ui.language`, defaulting to English).
pub(super) fn ui_lang() -> UiLang {
    current_lang()
}

/// Header banner shown at the start of the interactive `vibe init` wizard.
pub(super) fn intro_banner(lang: UiLang) -> &'static str {
    lang.tr(
        "Your project or package is identified as <group>/<name> (e.g. org.acme/billing-api). Press [F1] (or Alt+?, or ? on lists) on any prompt to show or hide help with examples.",
        "Проект или пакет адресуется как <group>/<name> (например, org.acme/billing-api). Нажмите [F1] (или Alt+?, а в списках также ?) на любом вопросе, чтобы открыть или скрыть справку с примерами.",
    )
}

/// Short localized prompt label for each wizard field.
pub(super) fn label(field: InitField, package: bool, lang: UiLang) -> &'static str {
    match field {
        InitField::ProcessMode => lang.tr("Project process", "Процесс проекта"),
        InitField::StealthSpecs => {
            lang.tr("Dialect file placement", "Расположение файлов диалекта")
        }
        InitField::Location => lang.tr(
            "Storage mode (normal / stealth)",
            "Режим хранения (обычный / stealth)",
        ),
        InitField::StealthCwdRole => {
            lang.tr("Role of current directory", "Что находится в текущей папке")
        }
        InitField::SourceDir => lang.tr(
            "Source repository directory",
            "Папка с исходниками (Git-репозиторий)",
        ),
        InitField::VibeDirChoice => {
            lang.tr("Where to store the Vibe project", "Где хранить Vibe-проект")
        }
        InitField::VibeDir => lang.tr("External Vibe project directory", "Папка для Vibe-проекта"),
        InitField::StealthAlias => lang.tr(
            "Stealth binding alias (optional)",
            "Псевдоним stealth-связки (необязательно)",
        ),
        InitField::StealthMaterialize => lang.tr(
            "Install local git-excluded redirects?",
            "Создать локальные git-excluded редиректы?",
        ),
        InitField::CommitDeps => lang.tr(
            "Commit materialized vibedeps/ in Git?",
            "Хранить материализованные vibedeps/ в Git?",
        ),
        InitField::Group => lang.tr("Group (reverse-DNS)", "Группа (reverse-DNS)"),
        InitField::Name if package => lang.tr("Package name", "Имя пакета"),
        InitField::Name => lang.tr("Name within the group", "Имя внутри группы"),
        InitField::Role => lang.tr("Root declaration", "Тип корня (project / package)"),
        InitField::Version => lang.tr("Version", "Версия"),
        InitField::Author => lang.tr("Author", "Автор"),
        InitField::License => lang.tr("License", "Лицензия"),
        InitField::Description => lang.tr("Description", "Описание"),
        InitField::Format => lang.tr("Node compilation format", "Формат компиляции узла (format)"),
        InitField::SpecFormat => lang.tr(
            "Spec format (vibedeps)",
            "Формат спецификаций (spec_format)",
        ),
        InitField::Materialization => {
            lang.tr("Materialization", "Материализация (materialization)")
        }
        InitField::Kind => lang.tr("Package kind", "Вид пакета (kind)"),
    }
}

/// Contextual mini-article displayed when the user presses `[F1]` on a prompt.
pub(super) fn article(field: InitField, lang: UiLang) -> &'static str {
    match field {
        InitField::ProcessMode => lang.tr(
            "Choose VibeSDD to author native specifications and track changes against them. Choose VibeVM Classic for boot and package management without adopting SDD. If your team uses OpenSpec proposals and deltas, or SpecKit feature specs and a constitution, select its dialect: keep authoring those files and use VibeVM Extensions to check them.",
            "VibeSDD — для собственных спецификаций VibeVM и учёта изменений. VibeVM Classic — для загрузки инструкций и пакетов без перехода на SDD. Если команда ведёт предложения и дельты в OpenSpec или описывает функции и конституцию в SpecKit, выберите этот диалект: формат файлов сохранится, а расширения VibeVM помогут их проверять.",
        ),
        InitField::StealthSpecs => lang.tr(
            "Isolated Stealth keeps authored specs with the private Vibe project. No dialect files appear in the source checkout, but linked worktrees share those private specs. Overlay Stealth adopts the team's files in the active checkout: edits follow its Git branch and can be committed. Each worktree has a separate generated mirror in the private Vibe directory. Never edit the mirror.",
            "Полный стелс хранит спецификации в отдельной папке Vibe. В исходниках нет файлов диалекта, но все рабочие деревья используют одни приватные спецификации. Стелс-надстройка сохраняет файлы команды в текущем рабочем дереве: изменения следуют за веткой и могут войти в коммит. Для каждого дерева Vibe строит отдельное зеркало в приватной папке. Не редактируйте зеркало вручную.",
        ),
        InitField::Location => lang.tr(
            "Chooses whether VibeVM files live inside your repository or out-of-tree (stealth).\n\n\
             - Normal (in-repo): writes `vibe.toml` and `vibevm/` right inside the project.\n\
               Pros: shared with the whole team via Git; zero local setup for teammates; works with any agent out of the box.\n\
               Cons: adds `vibe.toml` and `vibevm/` files to the repository.\n\n\
             - Stealth (out-of-tree): keeps the source Git repository 100% free of tracked VibeVM files and binds an external Vibe project via `~/.vibe/override-bindings.toml`.\n\
               Pros: zero noise in upstream/client repos; all linked worktrees of the repo automatically share the same binding.\n\
               Cons: local to your machine (unless you keep the Vibe project in a separate private Git repo).",
            "Определяет, будут ли файлы VibeVM храниться прямо в репозитории или вынесены наружу (stealth).\n\n\
             - Обычный (in-repo): создаёт `vibe.toml` и `vibevm/` прямо внутри проекта.\n\
               Плюсы: спеки и правила общие для всей команды через Git; коллегам ничего не нужно настраивать; работает с любыми агентами сразу после клонирования.\n\
               Минусы: добавляет `vibe.toml` и `vibevm/` в репозиторий.\n\n\
             - Stealth (out-of-tree): оставляет репозиторий с кодом полностью чистым (0 отслеживаемых файлов VibeVM), а Vibe-проект хранит отдельно и привязывает через `~/.vibe/override-bindings.toml`.\n\
               Плюсы: никакого шума в чужом/корпоративном репозитории; все worktree этого репозитория автоматически разделяют одну привязку.\n\
               Минусы: связка локальна для вашей машины (но сам Vibe-проект можно хранить в отдельном приватном Git-репозитории).",
        ),
        InitField::StealthCwdRole => lang.tr(
            "Tells the wizard what the directory you ran `vibe init` from represents.\n\n\
             You can run `vibe init` from anywhere and still override both paths in the next prompts — this only chooses smart defaults:\n\
             - Source repository: most common case (you ran `vibe init` inside your code repo).\n\
             - Vibe project directory: you ran `vibe init` inside a dedicated specs folder and will point it at a code repo elsewhere.\n\
             - Neither: enter both paths manually.",
            "Подсказывает мастеру, в какой именно папке вы сейчас запустили `vibe init`.\n\n\
             Запускать `vibe init` можно из любой папки на диске, а оба пути всё равно можно переопределить на следующих шагах — этот выбор лишь задаёт удобные значения по умолчанию:\n\
             - Папка с исходниками: самый частый случай (вы запустили `vibe init` внутри репозитория с кодом).\n\
             - Папка Vibe-проекта: вы находитесь в отдельной папке со спеками и сейчас укажете путь к репозиторию с кодом.\n\
             - Ни то, ни другое: ввести оба пути вручную.",
        ),
        InitField::SourceDir => lang.tr(
            "Path to the target Git repository containing your real source code (supports `~/`).\n\n\
             Why it matters: VibeVM binds stealth projects by the repository's canonical `--git-common-dir`, so switching branches never breaks the link and every linked worktree inherits the same stealth project automatically.\n\n\
             Example: `~/git/client-billing-api`.",
            "Путь к целевому Git-репозиторию с настоящими исходниками (поддерживается `~/`).\n\n\
             Почему это важно: VibeVM привязывает stealth-проект к каноническому `--git-common-dir`, поэтому переключение веток не ломает связку, а все linked worktrees этого репозитория автоматически подхватывают тот же stealth-проект.\n\n\
             Пример: `~/git/client-billing-api`.",
        ),
        InitField::VibeDirChoice => lang.tr(
            "Chooses where the stealth Vibe project (`vibe.toml` + `vibevm/`) physically lives:\n\n\
             - Managed slot (`~/.vibe/project-overrides/<id>/`): zero folder management — Vibe creates and owns the directory automatically.\n\
               Pros: fastest setup, nothing to organize.\n\
               Cons: opaque hex folder name; harder to version in Git or sync across machines.\n\n\
             - Custom directory (via `location.toml` pointer): store or adopt a Vibe project anywhere on disk (e.g. `~/git/my-specs/client-a`).\n\
               Pros: human-readable path; easy to commit in your own private specs repo and sync across machines.\n\
               Cons: you manage that folder yourself.",
            "Выбирает, где физически хранится stealth Vibe-проект (`vibe.toml` + `vibevm/`):\n\n\
             - Стандартный слот (`~/.vibe/project-overrides/<id>/`): Vibe сам создаёт и обслуживает папку.\n\
               Плюсы: моментальная настройка, не нужно придумывать путь.\n\
               Минусы: техническое имя папки из 32 hex-символов; неудобно версионировать в Git и переносить между машинами.\n\n\
             - Своя папка на диске (через указатель `location.toml`): хранить или привязать уже существующий Vibe-проект в любом месте (например, `~/git/my-specs/client-a`).\n\
               Плюсы: понятный путь; можно коммитить спеки в свой отдельный приватный Git-репозиторий.\n\
               Минусы: за существованием этой папки следите вы сами.",
        ),
        InitField::VibeDir => lang.tr(
            "Directory where the out-of-tree Vibe project (`vibe.toml` and `vibevm/`) will live (supports `~/`).\n\n\
             Why it matters: can be a new folder (Vibe will initialize it) or an existing Vibe `[project]` directory (Vibe will bind it without overwriting `vibe.toml`). Must stay outside the target source repository.\n\n\
             Examples: `~/git/my-stealth-specs/billing-api`, `/data/specs/client-a`.",
            "Папка на диске, где будет храниться внешний Vibe-проект (`vibe.toml` и `vibevm/`, поддерживается `~/`).\n\n\
             Почему это важно: можно указать новую папку (Vibe создаст проект там) или уже существующий Vibe `[project]` (Vibe привяжет его без перезаписи `vibe.toml`). Папка должна лежать вне целевого репозитория с исходниками.\n\n\
             Примеры: `~/git/my-stealth-specs/billing-api`, `/data/specs/client-a`.",
        ),
        InitField::StealthAlias => lang.tr(
            "Short human-readable name for this stealth binding in `~/.vibe/override-bindings.toml` (1-80 ASCII letters, digits, `-`, `_`; optional).\n\n\
             Why it matters: shown in `vibe user override status` and lets you attach another clone of the same repo via `vibe user override bind --alias <alias>`. Leave empty to auto-generate a hash-based alias.\n\n\
             Examples: `client-billing`, `work-api`.",
            "Короткое понятное имя для этой stealth-связки в `~/.vibe/override-bindings.toml` (латиница, цифры, `-`, `_`; необязательно).\n\n\
             Почему это важно: отображается в `vibe user override status` и позволяет легко привязать другой клон репозитория командой `vibe user override bind --alias <alias>`. Если оставить пустым — сгенерируется автоматически.\n\n\
             Примеры: `client-billing`, `work-api`.",
        ),
        InitField::StealthMaterialize => lang.tr(
            "Controls whether to write untracked local redirect files (`CLAUDE.local.md`, `AGENTS.md`, `GEMINI.md`, etc.) into the source worktree and exclude them via `.git/info/exclude`.\n\n\
             - No (default): keeps the source working tree 100% untouched. Use `vibe agent <launcher>` or `vibe wt agent <launcher>` to inject your stealth instructions automatically.\n\
             - Yes (`materialize-local`): helpful if you launch Claude/Codex/Gemini directly from the terminal without `vibe agent`. Tracked files and your own untracked files are never overwritten, and you can undo anytime with `vibe user override materialize-local --remove`.",
            "Определяет, нужно ли сразу создать локальные файлы-редиректы (`CLAUDE.local.md`, `AGENTS.md`, `GEMINI.md` и др.) в корне исходников и скрыть их через `.git/info/exclude`.\n\n\
             - Нет (по умолчанию): рабочее дерево исходников остаётся на 100% нетронутым; инструкции подгружаются автоматически при запуске через `vibe agent` или `vibe wt agent`.\n\
             - Да (`materialize-local`): полезно, если вы запускаете Claude/Codex/Gemini напрямую в терминале в обход `vibe agent`. Отслеживаемые Git и ваши личные файлы не перезаписываются, а убрать редиректы всегда можно через `vibe user override materialize-local --remove`.",
        ),
        InitField::CommitDeps => lang.tr(
            "Controls whether materialized dependency files in `vibevm/vibedeps/` are committed to Git or excluded via `.gitignore` (sets `[install] gitignore_deps = true` in `vibe.toml`).\n\n\
             - Yes — commit `vibedeps/` in Git (recommended):\n\
               Pros: anyone (and any AI agent) can clone the repo and immediately read every rule, spec, and boot lane EVEN WITHOUT VibeVM installed on their machine; 100% reproducible offline reviews.\n\
               Cons: dependency updates appear in Git diffs and add files to the repository.\n\n\
             - No — ignore `/vibevm/vibedeps/` in `.gitignore`:\n\
               Pros: smaller repo and cleaner PR diffs (only `vibe.toml` and `vibe.lock` are committed).\n\
               Cons: every teammate and CI runner must have VibeVM installed and run `vibe install` before agents can see dependency rules.",
            "Определяет, будут ли материализованные файлы зависимостей в `vibevm/vibedeps/` коммититься в Git или игнорироваться через `.gitignore` (записывает `[install] gitignore_deps = true` в `vibe.toml`).\n\n\
             - Да — хранить `vibedeps/` в Git (рекомендуется):\n\
               Плюсы: любой человек с любым AI-агентом может зайти в репозиторий и сразу полноценно работать по всем правилам и спекам, ДАЖЕ ЕСЛИ у него вообще не установлен VibeVM на компьютере; полная воспроизводимость офлайн.\n\
               Минусы: обновления зависимостей попадают в git diff и увеличивают число файлов в репозитории.\n\n\
             - Нет — добавить `/vibevm/vibedeps/` в `.gitignore`:\n\
               Плюсы: чистые PR-диффы и меньший размер репозитория (в Git лежат только `vibe.toml` и `vibe.lock`).\n\
               Минусы: каждому разработчику и в CI потребуется установленный VibeVM и запуск `vibe install`, иначе агенты не увидят зависимости.",
        ),
        InitField::Group => lang.tr(
            "Namespace of your organization or author in reverse-DNS form.\n\n\
             Why it matters: together with the name it forms the permanent coordinate `<group>/<name>`. Other projects will depend on it and cite its specs via `spec://<group>/<name>/...` (for example `spec://org.acme/billing-api/common/PROP-001`).\n\n\
             Examples: `org.acme`, `io.github.alice`, `local.my-team`.",
            "Пространство имён организации или автора в обратном DNS-формате.\n\n\
             Почему это важно: вместе с именем группа образует постоянный адрес `<group>/<name>`. По нему проект или пакет подключают в зависимостях, а на его спецификации ссылаются через `spec://<group>/<name>/...` (например, `spec://org.acme/billing-api/common/PROP-001`).\n\n\
             Примеры: `org.acme`, `ru.company.team`, `local.my-app`.",
        ),
        InitField::Name => lang.tr(
            "Short lowercase identifier inside the group (ASCII letters, digits, single hyphens).\n\n\
             Why it matters: combined with the group it creates the address `<group>/<name>` used in `vibe.toml`, `vibe.lock`, and `spec://` references — e.g. `org.acme/billing-api`.\n\n\
             Examples: `billing-api`, `rust-rules`, `my-app`.",
            "Короткое имя внутри группы (строчные латинские буквы, цифры и одиночные дефисы).\n\n\
             Почему это важно: вместе с группой имя формирует адрес `<group>/<name>`, по которому на узел будут ссылаться в `vibe.toml`, `vibe.lock` и `spec://`-ссылках — например, `org.acme/billing-api`.\n\n\
             Примеры: `billing-api`, `rust-rules`, `my-app`.",
        ),
        InitField::Role => lang.tr(
            "Declares the role of this repository root (`[project]` vs `[package]`). Both roles support the same consumer features, metadata, dependencies, and processes.\n\n\
             - project: an application or workspace root that is not published to a package registry.\n\
             - package: a reusable artifact (specs, flows, tools, MCP, docs, apps) that can be published and installed by other projects.",
            "Задаёт роль корня репозитория (`[project]` или `[package]`). Обе роли равноправны по возможностям, метаданным, зависимостям и процессам.\n\n\
             - project: обычный проект/приложение, которое не публикуется в реестр как пакет.\n\
             - package: переиспользуемый пакет (спеки, процессы, инструменты, MCP, доки), который можно опубликовать в реестр и подключать в других проектах.",
        ),
        InitField::Version => lang.tr(
            "Semantic version (`MAJOR.MINOR.PATCH`).\n\n\
             Why it matters: recorded in `vibe.lock` and used by consumers to pin compatible releases (`^0.1`, `=1.0.0`).\n\n\
             Examples: `0.1.0` (initial dev), `1.0.0` (stable).",
            "Семантическая версия в формате `MAJOR.MINOR.PATCH`.\n\n\
             Почему это важно: фиксируется в `vibe.lock`, по ней потребители задают ограничения совместимости (`^0.1`, `=1.0.0`) и отслеживают обновления.\n\n\
             Примеры: `0.1.0` (начальная разработка), `1.0.0` (стабильный релиз).",
        ),
        InitField::Author => lang.tr(
            "Author or team name recorded in `vibe.toml` (optional; pre-filled from `git config user.name`).\n\n\
             Examples: `Alice Smith`, `Platform Team`.",
            "Имя автора или команды для поля `authors` в `vibe.toml` (можно оставить пустым; по умолчанию берётся из `git config user.name`).\n\n\
             Примеры: `Ivan Petrov`, `Platform Team`.",
        ),
        InitField::License => lang.tr(
            "License identifier for this repository (SPDX id or custom name).\n\n\
             - Your own: move to row 1 and type any custom or SPDX license (e.g. `BSD-3-Clause`, `MPL-2.0`, `Commercial EULA`).\n\
             - Proprietary: closed-source / internal project.\n\
             - UPL-1.0: permissive open-source license with explicit patent grant (VibeVM default).\n\
             - Apache-2.0 / MIT: standard permissive open-source licenses.\n\
             - GPLv3: strong copyleft open-source license.",
            "Идентификатор лицензии проекта или пакета (SPDX или произвольное название).\n\n\
             - Своя: перейдите на первую строку и введите любое название лицензии (например, `BSD-3-Clause`, `MPL-2.0`, `Commercial EULA`).\n\
             - Proprietary: закрытый внутренний проект или коммерческий код.\n\
             - UPL-1.0: пермиссивная open-source лицензия с явным патентным грантом (по умолчанию в VibeVM).\n\
             - Apache-2.0 / MIT: популярные пермиссивные open-source лицензии.\n\
             - GPLv3: строгая копилефтная open-source лицензия.",
        ),
        InitField::Description => lang.tr(
            "One-line summary of what this project or package does (optional). Shown in search results, `vibe tree`, and catalog cards.\n\n\
             Example: `Billing service specifications and Rust coding rules`.",
            "Короткое однострочное описание: что делает проект/пакет и зачем он нужен (необязательно). Показывается в поиске, `vibe tree` и карточках каталога.\n\n\
             Пример: `Спецификации биллинга и правила разработки на Rust`.",
        ),
        InitField::Format => lang.tr(
            "VibeVM has three distinct format settings for three different stages: (1) `format` controls how this node's own specs are compiled into boot lanes; (2) `spec_format` controls whether installed dependencies in `vibedeps/` stay mixed or convert to Markdown/XML; (3) `materialization` controls how dependency files are placed on disk.\n\n\
             `format` (this prompt — node compilation mode):\n\
             - normal (recommended): enables `#use` / `#embed` / `#source` directives and tree-shaking so static boot lanes include only reachable contract slices.\n\
             - simple: concatenates files verbatim without directives — useful for plain legacy prompts.",
            "В VibeVM есть три разных настройки формата для трёх разных этапов: (1) `format` отвечает за компиляцию спецификаций самого узла в boot-лейн; (2) `spec_format` — за формат файлов зависимостей в `vibedeps/` (оставлять как есть или перегонять в Markdown/XML); (3) `materialization` — за способ размещения файлов на диске.\n\n\
             `format` (текущий выбор — режим компиляции спецификаций узла):\n\
             - normal (рекомендуется): включает директивы `#use` / `#embed` / `#source` и tree-shaking — в статический boot-лейн попадает только реально используемый контракт.\n\
             - simple: простая склейка файлов целиком «как есть» без директив — подходит для обычных готовых промптов.",
        ),
        InitField::SpecFormat => lang.tr(
            "VibeVM has three distinct format settings for three different stages: (1) `format` controls how this node's own specs are compiled; (2) `spec_format` controls the text format of dependencies materialized into `vibedeps/`; (3) `materialization` controls how files are placed on disk.\n\n\
             `spec_format` (this prompt — file format in `vibedeps/`):\n\
             - mixed (default): keep every dependency file verbatim in its authored format (XML stays XML, Markdown stays Markdown).\n\
             - markdown: convert XML spec documents to Markdown on install.\n\
             - xml: convert Markdown spec documents to XML on install.",
            "В VibeVM есть три разных настройки формата для трёх разных этапов: (1) `format` отвечает за компиляцию спецификаций узла; (2) `spec_format` — за текстовый формат зависимостей при установке в `vibedeps/`; (3) `materialization` — за способ размещения файлов на диске.\n\n\
             `spec_format` (текущий выбор — формат файлов в `vibedeps/`):\n\
             - mixed (по умолчанию): оставлять файлы зависимостей ровно в исходном формате (XML как XML, Markdown как Markdown).\n\
             - markdown: конвертировать XML-спецификации зависимостей в Markdown.\n\
             - xml: конвертировать Markdown-спецификации зависимостей в XML.",
        ),
        InitField::Materialization => lang.tr(
            "VibeVM has three distinct format settings for three different stages: (1) `format` controls node spec compilation; (2) `spec_format` controls XML/Markdown conversion in `vibedeps/`; (3) `materialization` controls how dependency files are stored on disk.\n\n\
             `materialization` (this prompt — disk placement in `vibedeps/`):\n\
             - copy (default): full standalone file copy into `vibedeps/` (cleanly vendored in Git).\n\
             - hardlink: hard-links files from the local cache to save disk space on large assets.\n\
             - in-place: clones the git repository directly into the slot (for giant repositories).",
            "В VibeVM есть три разных настройки формата для трёх разных этапов: (1) `format` отвечает за компиляцию спецификаций узла; (2) `spec_format` — за конвертацию XML/Markdown в `vibedeps/`; (3) `materialization` — за физическое размещение файлов на диске.\n\n\
             `materialization` (текущий выбор — способ размещения файлов в `vibedeps/`):\n\
             - copy (по умолчанию): полная независимая копия файлов в `vibedeps/` (удобно коммитить в Git).\n\
             - hardlink: жёсткие ссылки из локального кэша — экономит место на крупных файлах.\n\
             - in-place: прямой git-клон репозитория в слот (для очень больших репозиториев).",
        ),
        InitField::Kind => lang.tr(
            "Category describing what this package provides:\n\
             - tool: reusable rules, skills, or CLI utilities.\n\
             - flow: engineering workflow / development process (e.g. VibeSDD, OpenSpec).\n\
             - feat: reusable feature specification or component.\n\
             - stack: curated bundle of packages for a tech stack.\n\
             - lang: language-specific discipline and static checkers.\n\
             - mcp: packaged MCP server.\n\
             - doc: versioned documentation book.\n\
             - app: installable user application.\n\
             - remap: registry/mirror URL remapping rules.",
            "Категория, описывающая назначение пакета:\n\
             - tool: переиспользуемые правила, скиллы или утилиты.\n\
             - flow: процесс разработки / workflow (например, VibeSDD, OpenSpec).\n\
             - feat: спецификация или модуль конкретной фичи.\n\
             - stack: готовый набор пакетов под стек технологий.\n\
             - lang: языковой стек правил и статических проверок.\n\
             - mcp: пакет с MCP-сервером.\n\
             - doc: версионируемая документация.\n\
             - app: устанавливаемое приложение.\n\
             - remap: правила перенаправления реестров/зеркал.",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_FIELDS: [InitField; 21] = [
        InitField::Location,
        InitField::ProcessMode,
        InitField::StealthSpecs,
        InitField::StealthCwdRole,
        InitField::SourceDir,
        InitField::VibeDirChoice,
        InitField::VibeDir,
        InitField::StealthAlias,
        InitField::StealthMaterialize,
        InitField::CommitDeps,
        InitField::Group,
        InitField::Name,
        InitField::Role,
        InitField::Version,
        InitField::Author,
        InitField::License,
        InitField::Description,
        InitField::Format,
        InitField::SpecFormat,
        InitField::Materialization,
        InitField::Kind,
    ];

    #[test]
    fn every_field_has_bilingual_labels_and_articles() {
        for lang in [UiLang::En, UiLang::Ru] {
            let banner = intro_banner(lang);
            assert!(banner.contains("[F1]"));
            assert!(banner.contains("<group>/<name>"));
            for field in ALL_FIELDS {
                assert!(!label(field, false, lang).trim().is_empty());
                assert!(!label(field, true, lang).trim().is_empty());
                assert!(article(field, lang).len() > 40);
            }
        }
    }

    #[test]
    fn identity_articles_explain_coordinate_and_spec_urls() {
        for lang in [UiLang::En, UiLang::Ru] {
            for field in [InitField::Group, InitField::Name] {
                let text = article(field, lang);
                assert!(text.contains("<group>/<name>"));
                assert!(text.contains("spec://"));
            }
        }
    }

    #[test]
    fn all_three_format_articles_explain_the_three_format_axes() {
        for lang in [UiLang::En, UiLang::Ru] {
            for field in [
                InitField::Format,
                InitField::SpecFormat,
                InitField::Materialization,
            ] {
                let text = article(field, lang);
                assert!(text.contains("`format`"));
                assert!(text.contains("`spec_format`"));
                assert!(text.contains("`materialization`"));
            }
        }
    }
}
