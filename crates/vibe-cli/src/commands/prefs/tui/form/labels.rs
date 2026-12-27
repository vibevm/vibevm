#![deny(unsafe_code)]

use crate::commands::tg_i18n::UiLang;

/// The one-line descriptor for a layer (mirrors the role-marker wording, short).
pub(super) fn layer_descriptor(layer: vibe_settings::loader::Layer, lang: UiLang) -> &'static str {
    match layer {
        vibe_settings::loader::Layer::L1 => lang.tr("user-machine", "пользователь"),
        vibe_settings::loader::Layer::L2 => lang.tr("repo-shared", "репозиторий"),
        vibe_settings::loader::Layer::L3 => lang.tr("user-project", "пользователь проекта"),
    }
}

/// The last segment of a dotted path (the field's short label).
pub(super) fn short_label(path: &str, lang: UiLang) -> &str {
    use crate::commands::tree::tui::settings::ui_prefs::{
        EDITOR_MINIMAP_STYLE, EDITOR_MINIMAP_VISIBLE, EDITOR_MINIMAP_WIDTH, EDITOR_PREFER_EXTERNAL,
        KEYBOARD_CUSTOM_SHIFT_DIGITS, KEYBOARD_HINT_DISMISSED, KEYBOARD_LAYOUTS,
    };
    match path {
        "vibe.ui.language" => return lang.tr("Interface language", "Язык интерфейса"),
        super::PRESET => return lang.tr("Appearance preset", "Набор оформления"),
        "vibe.editor.shell.ribbon" => return lang.tr("Ribbon", "Лента"),
        "vibe.editor.shell.ruler" => return lang.tr("Ruler", "Линейка"),
        "vibe.editor.shell.status-bar" => return lang.tr("Status bar", "Строка состояния"),
        "vibe.editor.shell.keytips" => return lang.tr("Key tips", "Подсказки клавиш"),
        "vibe.editor.shell.icons" => return lang.tr("Icons", "Значки"),
        "vibe.editor.shell.ambiguous-width" => {
            return lang.tr("Ambiguous width", "Неоднозначная ширина");
        }
        "vibe.editor.shell.macos-option-as-alt" => {
            return lang.tr("Option as Alt on macOS", "Option как Alt на macOS");
        }
        "vibe.editor.page.padding-left" => return lang.tr("Left margin", "Поле слева"),
        "vibe.editor.page.padding-right" => return lang.tr("Right margin", "Поле справа"),
        "vibe.editor.page.padding-top" => return lang.tr("Top margin", "Поле сверху"),
        "vibe.editor.page.padding-bottom" => return lang.tr("Bottom margin", "Поле снизу"),
        "vibe.editor.page.heading-rhythm" => return lang.tr("Heading rhythm", "Ритм заголовков"),
        "vibe.editor.page.paragraph-spacing" => {
            return lang.tr("Paragraph spacing", "Интервал между блоками");
        }
        "vibe.editor.page.scroll-off" => {
            return lang.tr("Scroll margin (rows)", "Запас прокрутки по вертикали");
        }
        "vibe.editor.page.scroll-off-horizontal" => {
            return lang.tr("Scroll margin (columns)", "Запас прокрутки по горизонтали");
        }
        "agents.editor.word_wrap" | "vibe.editor.page.soft-wrap" => {
            return lang.tr("Soft wrap", "Перенос по словам");
        }
        "vibe.editor.page.special-chars" => {
            return lang.tr("Special characters", "Непечатаемые знаки");
        }
        "vibe.editor.page.compact" => return lang.tr("Compact view", "Компактный вид"),
        "vibe.editor.page.size-lock" => {
            return lang.tr("Lock sheet sizes", "Закрепить размеры листа");
        }
        "vibe.editor.page.code-width" => return lang.tr("Code width", "Ширина кода"),
        "vibe.editor.page.sheet-left-offset" => return lang.tr("Left edge", "Левый край"),
        "vibe.editor.page.sheet-right-offset" => return lang.tr("Right edge", "Правый край"),
        "vibe.tree.palette" => return lang.tr("palette", "палитра"),
        KEYBOARD_LAYOUTS => return lang.tr("Keyboard layouts", "Раскладки клавиатуры"),
        KEYBOARD_CUSTOM_SHIFT_DIGITS => {
            return lang.tr("Custom Shift+digit symbols", "Свои символы Shift+цифр");
        }
        KEYBOARD_HINT_DISMISSED => {
            return lang.tr("Hide layout hint", "Скрыть подсказку раскладки");
        }
        super::DIFF_EXTERNAL_TOOL => return lang.tr("External diff tool", "Программа сравнения"),
        EDITOR_MINIMAP_STYLE => return lang.tr("Minimap style", "Стиль мини-карты"),
        EDITOR_MINIMAP_WIDTH => return lang.tr("Minimap width", "Ширина мини-карты"),
        EDITOR_MINIMAP_VISIBLE => return lang.tr("Show minimap", "Показывать мини-карту"),
        EDITOR_PREFER_EXTERNAL => {
            return lang.tr("Prefer external editor", "Внешний редактор по умолчанию");
        }
        "vibe.editor.width" => return lang.tr("Editor width mode", "Ширина листа"),
        "vibe.editor.zen-focus-dim" => {
            return lang.tr(
                "Dim outside current paragraph in Zen",
                "Приглушать текст вне текущего абзаца в дзен-режиме",
            );
        }
        "vibe.editor.column-width" => {
            return lang.tr("Editor column width", "Ширина текста");
        }
        _ => {}
    }
    path.rsplit('.').next().unwrap_or(path)
}

/// The last segment of a dotted path for a diagnostic (mirrors `short_label` —
/// the inline warning prefixes with the short key name so the user sees which
/// field is in error at a glance).
pub(super) fn message_key(path: &str) -> &str {
    path.rsplit('.').next().unwrap_or(path)
}

pub(super) fn option_label<'a>(key: &str, option: &'a str, lang: UiLang) -> &'a str {
    use crate::commands::tree::tui::settings::ui_prefs::*;
    if key == "vibe.ui.language" {
        match option {
            "system" => lang.tr("System default", "как в системе"),
            "en" => lang.tr("English", "английский"),
            "zh" => lang.tr("Simplified Chinese", "китайский (упрощённый)"),
            "zh-Hant" => lang.tr("Traditional Chinese", "китайский (традиционный)"),
            "ko" => lang.tr("Korean", "корейский"),
            "ja" => lang.tr("Japanese", "японский"),
            "es" => lang.tr("Spanish", "испанский"),
            "fr" => lang.tr("French", "французский"),
            "pt" => lang.tr("Portuguese", "португальский"),
            "ru" => lang.tr("Russian", "русский"),
            "tr" => lang.tr("Turkish", "турецкий"),
            "de" => lang.tr("German", "немецкий"),
            _ => option,
        }
    } else if key == "vibe.editor.page.heading-rhythm" {
        match option {
            "even" => lang.tr("Even", "Ровный"),
            "by-level" => lang.tr("By level", "По уровням"),
            _ => option,
        }
    } else if key == DEFAULT_MODE {
        super::appearance::startup(option, lang)
    } else if key == "vibe.tree.tier" {
        match option {
            "auto" => lang.tr("auto (detect)", "авто"),
            "0" => lang.tr("0 · Mono", "0 · Монохром"),
            "1" => lang.tr("1 · ANSI 16", "1 · 16 цветов"),
            "2" => lang.tr("2 · 256-color", "2 · 256 цветов"),
            "3" => lang.tr("3 · Truecolor", "3 · 16 млн цветов"),
            other => other,
        }
    } else if lang == UiLang::Ru {
        match (key, option) {
            (super::PRESET, "Minimum") => "Минимум",
            (super::PRESET, "Keyboard") => "Клавиатура",
            (super::PRESET, "Custom") => "Свой",
            ("vibe.editor.shell.ribbon", "full") => "полная",
            ("vibe.editor.shell.ribbon", "compact") => "компактная",
            ("vibe.editor.shell.ribbon", "tabs") => "только вкладки",
            ("vibe.editor.shell.ribbon", "hidden") => "скрыть",
            ("vibe.editor.shell.ruler", "off") => "выкл.",
            ("vibe.editor.shell.ruler", "thin") => "тонкая",
            ("vibe.editor.shell.ruler", "full") => "полная",
            ("vibe.editor.shell.status-bar", "word") => "как в Word",
            ("vibe.editor.shell.status-bar", "quiet") => "тихая",
            ("vibe.editor.shell.keytips", "on-entry") => "при входе",
            ("vibe.editor.shell.keytips", "tabs") => "на вкладках",
            ("vibe.editor.shell.keytips", "always") => "всегда",
            ("vibe.editor.shell.icons", "full") => "полные",
            ("vibe.editor.shell.icons", "simple") => "простые",
            ("vibe.editor.shell.ambiguous-width", "auto") => "авто",
            ("vibe.editor.shell.ambiguous-width", "narrow") => "узкая",
            ("vibe.editor.shell.ambiguous-width", "wide") => "широкая",
            ("vibe.editor.shell.macos-option-as-alt", "auto") => "авто",
            ("vibe.editor.shell.macos-option-as-alt", "yes") => "да",
            ("vibe.editor.shell.macos-option-as-alt", "no") => "нет",
            ("vibe.editor.page.special-chars", "off") => "выкл.",
            ("vibe.editor.page.special-chars", "important") => "важные",
            ("vibe.editor.page.special-chars", "all") => "все",
            ("vibe.tree.palette", id) => {
                crate::commands::tree::tui::theme::SyntaxTheme::from_id(id)
                    .map_or(id, |theme| theme.label(lang))
            }
            ("vibe.editor.width", "centered-column") => "по центру",
            ("vibe.editor.width", "fit-to-screen") => "по ширине окна",
            (EDITOR_MINIMAP_STYLE, "off") => "выкл.",
            (EDITOR_MINIMAP_STYLE, "overview") => "обзор",
            (EDITOR_MINIMAP_STYLE, "half-block") => "полублоки",
            (EDITOR_MINIMAP_STYLE, "braille") => "Брайль",
            (EDITOR_MINIMAP_WIDTH, "narrow") => "узкая",
            (EDITOR_MINIMAP_WIDTH, "normal") => "обычная",
            (EDITOR_MINIMAP_WIDTH, "wide") => "широкая",
            (MONOCHROME_ROLE, "accent") => "акцент",
            (MONOCHROME_ROLE, "vibe-orange") => "оранжевый Vibe",
            (MONOCHROME_ROLE, "love") => "малиновый",
            (MONOCHROME_ROLE, "gold") => "золотой",
            (MONOCHROME_ROLE, "foam") => "бирюзовый",
            (MONOCHROME_ROLE, "rose") => "розовый",
            (TREEMAP_METRIC, "descendants") => "число потомков",
            (TREEMAP_METRIC, "disk-bytes") => "размер на диске",
            (DEFAULT_VIEW, "auto") => "автоматически",
            (DEFAULT_VIEW, "list") => "список",
            (DEFAULT_VIEW, "bricks") => "плитки",
            (DEFAULT_VIEW, "treemap") => "карта дерева",
            ("vibe.tree.mode", "all") => "всё",
            ("vibe.tree.mode", "sub-tables") => "подтаблицы",
            ("vibe.tree.mode", "tabs") => "вкладки",
            ("vibe.tree.sort", "topological") => "по зависимостям",
            ("vibe.tree.sort", "alphabetical") => "по алфавиту",
            ("vibe.tree.shape", "members-as-roots") => "участники в корне",
            ("vibe.tree.shape", "load-type-forest") => "деревья по типу загрузки",
            ("vibe.tree.shape", "pruned-tree") => "сокращённое дерево",
            _ => option,
        }
    } else {
        match (key, option) {
            ("vibe.editor.shell.keytips", "on-entry") => "on entry",
            (EDITOR_MINIMAP_STYLE, "half-block") => "half block",
            ("vibe.editor.width", "centered-column") => "centered column",
            ("vibe.editor.width", "fit-to-screen") => "fit to screen",
            ("vibe.editor.shell.status-bar", "word") => "Word-style",
            ("vibe.editor.shell.ribbon", "tabs") => "tabs only",
            (MONOCHROME_ROLE, "vibe-orange") => "Vibe orange",
            (TREEMAP_METRIC, "disk-bytes") => "disk size",
            ("vibe.tree.mode", "sub-tables") => "subtables",
            ("vibe.tree.shape", "members-as-roots") => "members as roots",
            ("vibe.tree.shape", "load-type-forest") => "trees by load type",
            ("vibe.tree.shape", "pruned-tree") => "pruned tree",
            _ => option,
        }
    }
}

pub(super) fn page_description(form: &super::Form, lang: UiLang) -> &str {
    use super::super::settings::terminal_keys_description;
    if [UiLang::En, UiLang::Ru]
        .map(terminal_keys_description)
        .contains(&form.description.as_str())
    {
        terminal_keys_description(lang)
    } else {
        match form.fields.first().map(|f| f.key.as_str()) {
            Some("vibe.ui.language") => {
                lang.tr("Interface and hints.", "Язык интерфейса и подсказок.")
            }
            Some("vibe.editor.width") if lang == UiLang::Ru => "Лист по центру или по ширине окна.",
            Some("vibe.tree.palette") => lang.tr(
                "The colour palette (rose-pine, …).",
                "Цветовая палитра (Rosé Pine, …).",
            ),
            Some("vibe.tree.syntax-theme") => lang.tr(
                "Source editor syntax theme.",
                "Тема подсветки исходного кода.",
            ),
            Some("vibe.tree.tier") => lang.tr(
                "Colour depth: 0 mono to 3 Truecolor.",
                "Цвет: от 0 (моно) до 3 (Truecolor).",
            ),
            _ => &form.description,
        }
    }
}

#[test]
fn russian_selections_render_labels_and_save_wire_values() {
    use super::{
        Form, FormField, LayerPaths,
        control::{FieldControl, build_control},
        render::render_with_lang,
    };
    use crate::commands::tree::tui::{settings::build_schema, theme::Theme};
    use ratatui_core::{buffer::Buffer, layout::Rect};
    use vibe_settings::{
        loader::{Layer, LayeredRaw},
        resolver::resolve,
    };
    let schema = build_schema();
    let prefs = resolve(
        LayeredRaw::default(),
        &schema,
        toml::Table::new(),
        toml::Table::new(),
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("user.toml");
    let mut selections = 0;
    for key in schema.keys() {
        let meta = schema.get(key).unwrap().clone();
        let control = build_control(&meta, meta.default.as_ref());
        let FieldControl::Selection(selection) = &control else {
            continue;
        };
        selections += 1;
        let options = selection.options().to_vec();
        let baseline = control.current_value();
        let field = FormField {
            key: key.to_owned(),
            meta,
            control,
            baseline,
        };
        let paths = LayerPaths::new(
            file.clone(),
            dir.path().join("shared"),
            dir.path().join("project"),
        );
        let mut form = Form::for_test("", vec![field], Layer::L1, paths);
        let area = Rect::new(0, 0, 120, 40);
        let mut buf = Buffer::empty(area);
        render_with_lang(area, &mut buf, &form, &prefs, &Theme::default(), UiLang::Ru);
        let text: String = buf.content.iter().map(|c| c.symbol()).collect();
        for wire in options {
            let label = if key == "vibe.tree.syntax-theme" {
                crate::commands::tree::tui::theme::SyntaxTheme::from_id(&wire)
                    .unwrap()
                    .label(UiLang::Ru)
            } else {
                option_label(key, &wire, UiLang::Ru)
            };
            assert_ne!(label, wire, "{key}");
            assert!(text.contains(label), "{key}: {label} missing: {text}");
        }
        if key == "vibe.editor.width" {
            assert!(text.contains("Ширина листа"));
            assert_eq!(
                page_description(&form, UiLang::Ru),
                "Лист по центру или по ширине окна."
            );
            form.fields[0].control.step_next();
            form.apply(&schema).unwrap();
            let saved = std::fs::read_to_string(&file)
                .unwrap()
                .parse::<toml::Table>()
                .unwrap();
            assert_eq!(
                saved["vibe"]["editor"]["width"].as_str(),
                Some("fit-to-screen")
            );
        }
    }
    assert_eq!(selections, 22);
}
