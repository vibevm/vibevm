//! Bilingual (EN / RU) contextual help mini-articles for interactive `vibe init`.

use crate::commands::tg_i18n::{UiLang, current_lang};

/// Interactive wizard field identifier for contextual `[F1]` help.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum InitField {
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

    const ALL_FIELDS: [InitField; 11] = [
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
