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
    if key == "vibe.ui.default_mode" {
        super::appearance::startup(option, lang)
    } else if key == "vibe.tree.tier" {
        match option {
            "auto" => lang.tr("auto (detect)", "auto (авто)"),
            "0" => lang.tr("0 · Mono", "0 · Монохром"),
            "1" => lang.tr("1 · ANSI 16", "1 · 16 цветов"),
            "2" => lang.tr("2 · 256-color", "2 · 256 цветов"),
            "3" => "3 · Truecolor",
            other => other,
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
            Some("vibe.tree.palette") => lang.tr(
                "The colour palette (rose-pine, ...).",
                "Цветовая палитра (rose-pine, ...).",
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
