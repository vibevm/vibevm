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
        "vibe.tree.palette" => return lang.tr("palette", "палитра"),
        KEYBOARD_LAYOUTS => return lang.tr("Keyboard layouts", "Раскладки клавиатуры"),
        KEYBOARD_CUSTOM_SHIFT_DIGITS => {
            return lang.tr("Custom Shift+digit symbols", "Свои символы Shift+цифр");
        }
        KEYBOARD_HINT_DISMISSED => {
            return lang.tr("Hide layout hint", "Скрыть подсказку раскладки");
        }
        super::DIFF_EXTERNAL_TOOL => return lang.tr("External diff tool", "Программа сравнения"),
        EDITOR_MINIMAP_STYLE => return lang.tr("Minimap style", "Стиль минимапа"),
        EDITOR_MINIMAP_WIDTH => return lang.tr("Minimap width", "Ширина минимапа"),
        EDITOR_MINIMAP_VISIBLE => return lang.tr("Show minimap", "Показывать минимап"),
        EDITOR_PREFER_EXTERNAL => {
            return lang.tr("Prefer external editor", "Внешний редактор по умолчанию");
        }
        "vibe.editor.width" => return lang.tr("Editor width mode", "Режим ширины редактора"),
        "vibe.editor.zen-focus-dim" => {
            return lang.tr(
                "Dim outside current paragraph in Zen",
                "Приглушать текст вне текущего абзаца в дзен-режиме",
            );
        }
        "vibe.editor.column-width" => {
            return lang.tr("Editor column width", "Ширина центральной колонки");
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
    if key == DEFAULT_MODE {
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
            ("vibe.ui.language", "ru") => "русский",
            ("vibe.ui.language", "en") => "английский",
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
        option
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
            Some("vibe.editor.width") if lang == UiLang::Ru => {
                "Ширина текста по умолчанию для новых документов."
            }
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
    assert_eq!(selections, 14);
}
