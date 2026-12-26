#![deny(unsafe_code)]
//! Shared launch and worktree preferences for the shell, picker and Files.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");

use super::super::theme::Role;
use crate::commands::prefs::LayerPaths;
use anyhow::Result;
use vibe_settings::{
    loader::{Layer, load_all},
    resolver::{self, Origin, ResolvedPrefs},
    schema::{KeyMeta, KeyType, Schema, SchemaError, Scope},
};

pub const ZEN_FOCUS_DIM: &str = "vibe.editor.zen-focus-dim";
pub const EDITOR_MINIMAP_STYLE: &str = "vibe.editor.minimap-style";
pub const EDITOR_MINIMAP_WIDTH: &str = "vibe.editor.minimap-width";
pub const EDITOR_MINIMAP_VISIBLE: &str = "agents.editor.minimap";
pub const EDITOR_PREFER_EXTERNAL: &str = "vibe.editor.prefer-external";

pub const DEFAULT_MODE: &str = "vibe.ui.default_mode";
pub const COLOR_HEURISTIC: &str = "vibe.worktrees.color_heuristic";
pub const MONOCHROME_ROLE: &str = "vibe.worktrees.monochrome_role";
pub const DEFAULT_VIEW: &str = "vibe.worktrees.default_view";
pub const FAMILY_MODE: &str = "vibe.worktrees.family_mode";

pub const RIGHT_PANE_VISIBLE: &str = "vibe.worktrees.right_pane_visible";
pub const SPLIT_PERCENT: &str = "vibe.worktrees.split_percent";
pub const AUTO_THRESHOLD: &str = "vibe.worktrees.auto_threshold";
pub const TREEMAP_METRIC: &str = "vibe.worktrees.treemap_metric";
pub const TREE_COLUMNS: &str = "vibe.worktrees.tree_columns";
pub const KEYBOARD_LAYOUTS: &str = "vibe.ui.keyboard_layouts";
pub const KEYBOARD_CUSTOM_SHIFT_DIGITS: &str = "vibe.ui.keyboard_custom_shift_digits";
pub const KEYBOARD_HINT_DISMISSED: &str = "vibe.ui.keyboard_hint_dismissed";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyboardPrefs {
    pub layouts: Vec<String>,
    pub custom_shift_digits: Option<[char; 3]>,
    pub hint_dismissed: bool,
}

/// Layout IDs are comma-separated; custom bindings are exactly three Unicode characters.
pub fn read_keyboard_prefs(prefs: &ResolvedPrefs) -> KeyboardPrefs {
    let string = |key| prefs.get(key).and_then(toml::Value::as_str);
    let mut layouts: Vec<String> = string(KEYBOARD_LAYOUTS)
        .unwrap_or("us")
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    if layouts.is_empty() {
        layouts.push("us".into());
    }
    let chars: Vec<char> = string(KEYBOARD_CUSTOM_SHIFT_DIGITS)
        .unwrap_or("")
        .chars()
        .collect();
    let custom_shift_digits = match chars.as_slice() {
        [one, two, three] => Some([*one, *two, *three]),
        _ => None,
    };
    KeyboardPrefs {
        layouts,
        custom_shift_digits,
        hint_dismissed: prefs
            .get(KEYBOARD_HINT_DISMISSED)
            .and_then(toml::Value::as_bool)
            .unwrap_or(false),
    }
}

// Parsing, the stored spelling and the Prefs radio options share one list.
macro_rules! wire_enum {
    ($name:ident { $first:ident => $default:literal, $($variant:ident => $label:literal),+ }) => {
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub enum $name { #[default] $first, $($variant),+ }
        impl $name {
            pub const OPTIONS: &'static [&'static str] = &[$default, $($label),+];
            pub const fn label(self) -> &'static str {
                match self { Self::$first => $default, $(Self::$variant => $label),+ }
            }
            pub fn parse(value: &str) -> Option<Self> {
                match value { $default => Some(Self::$first), $($label => Some(Self::$variant)),+, _ => None }
            }
        }
    }
}
wire_enum!(UiLaunchMode { Full => "full", Zen => "zen", Simple => "simple" });
wire_enum!(WorktreeViewMode { Auto => "auto", List => "list", Bricks => "bricks", Treemap => "treemap" });
wire_enum!(TreemapMetric { Descendants => "descendants", DiskBytes => "disk-bytes" });
wire_enum!(MonochromeRole { Accent => "accent", VibeOrange => "vibe-orange", Love => "love", Gold => "gold", Foam => "foam", Rose => "rose" });

wire_enum!(MinimapStylePref { Braille => "braille", HalfBlock => "half-block", Overview => "overview", Off => "off" });
wire_enum!(MinimapWidthPref { Normal => "normal", Narrow => "narrow", Wide => "wide" });

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditorPrefs {
    pub minimap_style: MinimapStylePref,
    pub minimap_width: MinimapWidthPref,
    pub minimap_visible: bool,
    pub prefer_external: bool,
    pub column_width: u16,
    pub zen_focus_dim: bool,
    pub(crate) page: super::page_prefs::PagePrefs,
}

#[cfg_attr(not(test), allow(dead_code, reason = "Editor integration point"))]
pub fn read_editor_prefs(prefs: &ResolvedPrefs) -> EditorPrefs {
    let string = |key| prefs.get(key).and_then(toml::Value::as_str);
    let flag = |key| prefs.get(key).and_then(toml::Value::as_bool);
    EditorPrefs {
        minimap_style: string(EDITOR_MINIMAP_STYLE)
            .and_then(MinimapStylePref::parse)
            .unwrap_or_default(),
        minimap_width: string(EDITOR_MINIMAP_WIDTH)
            .and_then(MinimapWidthPref::parse)
            .unwrap_or_default(),
        minimap_visible: flag(EDITOR_MINIMAP_VISIBLE).unwrap_or(false),
        column_width: prefs
            .get("vibe.editor.column-width")
            .and_then(toml::Value::as_integer)
            .unwrap_or(78)
            .clamp(40, 160) as u16,
        zen_focus_dim: flag(ZEN_FOCUS_DIM).unwrap_or(false),
        prefer_external: flag(EDITOR_PREFER_EXTERNAL).unwrap_or(false),
        page: super::page_prefs::read_page_prefs(prefs),
    }
}

impl From<MonochromeRole> for Role {
    fn from(value: MonochromeRole) -> Self {
        match value {
            MonochromeRole::Accent => Self::Accent,
            MonochromeRole::VibeOrange => Self::VibeOrange,
            MonochromeRole::Love => Self::Love,
            MonochromeRole::Gold => Self::Gold,
            MonochromeRole::Foam => Self::Foam,
            MonochromeRole::Rose => Self::Rose,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorktreePrefs {
    pub tree_columns: u8,
    pub color_heuristic: bool,
    pub monochrome_role: MonochromeRole,
    pub default_view: WorktreeViewMode,
    pub family_mode: bool,
    pub right_pane_visible: bool,
    pub split_percent: u8,
    pub auto_threshold: u16,
    pub treemap_metric: TreemapMetric,
}

#[cfg_attr(
    not(test),
    allow(dead_code, reason = "Shell and Files integration point")
)]
pub fn read_ui_prefs(prefs: &ResolvedPrefs) -> (UiLaunchMode, WorktreePrefs) {
    let string = |key| prefs.get(key).and_then(toml::Value::as_str);
    let integer = |key, fallback| {
        prefs
            .get(key)
            .and_then(toml::Value::as_integer)
            .unwrap_or(fallback)
    };
    let flag = |key| {
        prefs
            .get(key)
            .and_then(toml::Value::as_bool)
            .unwrap_or(true)
    };
    (
        string(DEFAULT_MODE)
            .and_then(UiLaunchMode::parse)
            .unwrap_or_default(),
        WorktreePrefs {
            tree_columns: integer(TREE_COLUMNS, 2).clamp(1, 3) as u8,
            color_heuristic: flag(COLOR_HEURISTIC),
            monochrome_role: string(MONOCHROME_ROLE)
                .and_then(MonochromeRole::parse)
                .unwrap_or_default(),
            default_view: string(DEFAULT_VIEW)
                .and_then(WorktreeViewMode::parse)
                .unwrap_or_default(),
            family_mode: flag(FAMILY_MODE),
            right_pane_visible: flag(RIGHT_PANE_VISIBLE),
            split_percent: integer(SPLIT_PERCENT, 50).clamp(25, 75) as u8,
            auto_threshold: integer(AUTO_THRESHOLD, 8).clamp(1, 64) as u16,
            treemap_metric: string(TREEMAP_METRIC)
                .and_then(TreemapMetric::parse)
                .unwrap_or_default(),
        },
    )
}

pub const DIFF_EXTERNAL_TOOL: &str = "vibe.diff.external-tool";

/// Commands are not display preferences: never execute a merged override.
pub fn read_external_diff_tool(prefs: &ResolvedPrefs) -> Option<String> {
    let user = prefs.inspect(DIFF_EXTERNAL_TOOL)?.l1?;
    let command = user.as_str()?.trim();
    (!command.is_empty()).then(|| command.to_owned())
}

#[test]
fn external_diff_tool_uses_only_user_layer() {
    use vibe_settings::loader::LayeredRaw;
    let mut schema = Schema::new();
    register(&mut schema).unwrap();
    let layer = |cmd: &str| {
        format!("vibe.diff.external-tool = {cmd:?}")
            .parse::<toml::Table>()
            .unwrap()
    };
    for (user, expected) in [
        ("", None),
        ("  ", None),
        ("  trusted --wait  ", Some("trusted --wait")),
    ] {
        let raw = LayeredRaw {
            l1: if user.is_empty() {
                Default::default()
            } else {
                layer(user)
            },
            l2: layer("repo"),
            l3: layer("local"),
        };
        let prefs = resolver::resolve(raw, &schema, layer("cli"), layer("env"));
        assert_eq!(read_external_diff_tool(&prefs).as_deref(), expected);
    }
}

pub const DIFF_VIEW_MODE: &str = "agents.editor.diff_default_view";
pub const DIFF_WORD_DIFF: &str = "vibe.diff.word-diff";
pub const DIFF_WHITESPACE: &str = "agents.editor.diff_show_whitespace";
pub const DIFF_CONTEXT_LINES: &str = "vibe.diff.context-lines";
wire_enum!(DiffViewMode { Auto => "auto", Unified => "unified", SideBySide => "side-by-side" });
wire_enum!(WhitespaceMode { None => "none", Trailing => "trailing", All => "all", BlankLines => "blank-lines" });
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiffPrefs {
    pub view_mode: DiffViewMode,
    pub wrap: bool,
    pub word_diff: bool,
    pub whitespace: WhitespaceMode,
    pub context_lines: usize,
}
impl Default for DiffPrefs {
    fn default() -> Self {
        Self {
            view_mode: DiffViewMode::Auto,
            wrap: false,
            word_diff: true,
            whitespace: WhitespaceMode::None,
            context_lines: 3,
        }
    }
}
pub fn read_diff_prefs(prefs: &ResolvedPrefs) -> DiffPrefs {
    let string = |key| prefs.get(key).and_then(toml::Value::as_str);
    DiffPrefs {
        view_mode: match string(DIFF_VIEW_MODE) {
            Some("split" | "side-by-side") => DiffViewMode::SideBySide,
            _ => DiffViewMode::Unified,
        },
        wrap: prefs
            .get("agents.editor.diff_word_wrap")
            .and_then(toml::Value::as_bool)
            .unwrap_or(false),
        word_diff: prefs
            .get(DIFF_WORD_DIFF)
            .and_then(toml::Value::as_bool)
            .unwrap_or(true),
        whitespace: if prefs.get(DIFF_WHITESPACE).and_then(toml::Value::as_bool) == Some(true) {
            WhitespaceMode::None
        } else {
            WhitespaceMode::All
        },
        context_lines: prefs
            .get(DIFF_CONTEXT_LINES)
            .and_then(toml::Value::as_integer)
            .unwrap_or(3)
            .clamp(0, 50) as usize,
    }
}
pub(in crate::commands) fn set_diff_pref_key(
    paths: &LayerPaths,
    key: &str,
    value: toml::Value,
) -> Result<ModeWriteOutcome> {
    anyhow::ensure!(
        match key {
            DIFF_EXTERNAL_TOOL => value.is_str(),
            DIFF_VIEW_MODE => matches!(value.as_str(), Some("inline" | "side-by-side")),
            DIFF_WORD_DIFF => value.is_bool(),
            DIFF_WHITESPACE => value.is_bool(),
            DIFF_CONTEXT_LINES => value.as_integer().is_some_and(|v| (0..=50).contains(&v)),
            _ => false,
        },
        "invalid diff preference: {key}"
    );
    write_pref_l1(paths, key, value)
}
pub(super) fn register(schema: &mut Schema) -> Result<(), SchemaError> {
    for (key, ty, default, description) in [
        (
            DIFF_EXTERNAL_TOOL,
            KeyType::String,
            "".into(),
            "External diff tool / Внешняя программа сравнения",
        ),
        (
            DIFF_VIEW_MODE,
            KeyType::String,
            "inline".into(),
            "Diff view / Вид сравнения",
        ),
        (
            DIFF_WORD_DIFF,
            KeyType::Bool,
            true.into(),
            "Highlight changed words / Подсветка изменённых слов",
        ),
        (
            DIFF_WHITESPACE,
            KeyType::Bool,
            false.into(),
            "Show whitespace / Показывать пробелы",
        ),
        (
            DIFF_CONTEXT_LINES,
            KeyType::Int,
            3.into(),
            "Diff context lines / Строки контекста",
        ),
        (
            ZEN_FOCUS_DIM,
            KeyType::Bool,
            false.into(),
            "Dim outside current paragraph in Zen / Приглушать текст вне текущего абзаца в дзен-режиме",
        ),
        (
            EDITOR_MINIMAP_STYLE,
            KeyType::String,
            MinimapStylePref::default().label().into(),
            "Minimap style / Стиль мини-карты",
        ),
        (
            EDITOR_MINIMAP_WIDTH,
            KeyType::String,
            MinimapWidthPref::default().label().into(),
            "Minimap width / Ширина мини-карты",
        ),
        (
            EDITOR_MINIMAP_VISIBLE,
            KeyType::Bool,
            false.into(),
            "Show minimap / Показывать мини-карту",
        ),
        (
            EDITOR_PREFER_EXTERNAL,
            KeyType::Bool,
            false.into(),
            "Prefer external editor / Внешний редактор по умолчанию",
        ),
        (
            TREE_COLUMNS,
            KeyType::Int,
            2.into(),
            "Tree columns / Колонки дерева",
        ),
        (
            KEYBOARD_LAYOUTS,
            KeyType::String,
            "us".into(),
            "Keyboard layouts (comma-separated IDs) / Раскладки (через запятую)",
        ),
        (
            KEYBOARD_CUSTOM_SHIFT_DIGITS,
            KeyType::String,
            "".into(),
            "Three custom digit-row bindings / Три клавиши цифрового ряда",
        ),
        (
            KEYBOARD_HINT_DISMISSED,
            KeyType::Bool,
            false.into(),
            "Dismiss keyboard hint / Скрыть подсказку раскладки",
        ),
        (
            DEFAULT_MODE,
            KeyType::String,
            UiLaunchMode::Full.label().into(),
            "Startup mode / Режим запуска",
        ),
        (
            COLOR_HEURISTIC,
            KeyType::Bool,
            true.into(),
            "Color worktrees by family / Цвет по семейству",
        ),
        (
            MONOCHROME_ROLE,
            KeyType::String,
            MonochromeRole::Accent.label().into(),
            "Single worktree color / Единый цвет рабочих деревьев",
        ),
        (
            DEFAULT_VIEW,
            KeyType::String,
            WorktreeViewMode::Auto.label().into(),
            "Default worktree view / Вид рабочих деревьев по умолчанию",
        ),
        (
            FAMILY_MODE,
            KeyType::Bool,
            true.into(),
            "Group worktrees by family / Группировка по семействам",
        ),
        (
            RIGHT_PANE_VISIBLE,
            KeyType::Bool,
            true.into(),
            "Show right pane / Показывать правую панель",
        ),
        (
            SPLIT_PERCENT,
            KeyType::Int,
            50.into(),
            "Left pane width (%) / Ширина левой панели (%)",
        ),
        (
            AUTO_THRESHOLD,
            KeyType::Int,
            8.into(),
            "Automatic view threshold / Порог автоматического вида",
        ),
        (
            TREEMAP_METRIC,
            KeyType::String,
            TreemapMetric::Descendants.label().into(),
            "Treemap metric / Метрика карты дерева",
        ),
    ] {
        schema.register(KeyMeta::new(key, ty, Scope::User, description)?.with_default(default))?;
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
pub struct ModeWriteOutcome {
    pub shadowed_by: Option<Layer>,
}

/// Resolve higher layers before writing: an unreadable override must not look
/// like a successful, unshadowed change. Retain even explicit sibling defaults.
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "Shared CLI launch integration point")
)]
pub(in crate::commands) fn write_default_mode_l1(
    paths: &LayerPaths,
    mode: UiLaunchMode,
) -> Result<ModeWriteOutcome> {
    write_pref_l1(paths, DEFAULT_MODE, mode.label().into())
}

pub(in crate::commands) fn set_worktree_pref_key(
    paths: &LayerPaths,
    key: &str,
    value: toml::Value,
) -> Result<ModeWriteOutcome> {
    anyhow::ensure!(
        key.starts_with("vibe.worktrees."),
        "not a worktree preference"
    );
    write_pref_l1(paths, key, value)
}

#[cfg_attr(not(test), allow(dead_code, reason = "Editor integration point"))]
pub(in crate::commands) fn set_editor_pref_key(
    paths: &LayerPaths,
    key: &str,
    value: toml::Value,
) -> Result<ModeWriteOutcome> {
    anyhow::ensure!(
        matches!(
            key,
            EDITOR_MINIMAP_STYLE
                | EDITOR_MINIMAP_WIDTH
                | ZEN_FOCUS_DIM
                | EDITOR_MINIMAP_VISIBLE
                | EDITOR_PREFER_EXTERNAL
                | "vibe.editor.column-width"
                | "vibe.editor.shell.ribbon"
                | "vibe.editor.shell.ruler"
                | "vibe.editor.shell.keytips"
        ) || super::page_prefs::PAGE_KEYS.contains(&key),
        "not an editor preference"
    );
    write_pref_l1(paths, key, value)
}

pub(in crate::commands) fn set_keyboard_pref_key(
    paths: &LayerPaths,
    key: &str,
    value: toml::Value,
) -> Result<ModeWriteOutcome> {
    anyhow::ensure!(
        matches!(
            key,
            KEYBOARD_LAYOUTS | KEYBOARD_CUSTOM_SHIFT_DIGITS | KEYBOARD_HINT_DISMISSED
        ),
        "not a keyboard preference"
    );
    write_pref_l1(paths, key, value)
}
fn write_pref_l1(paths: &LayerPaths, key: &str, value: toml::Value) -> Result<ModeWriteOutcome> {
    let schema = super::build_schema();
    let mut raw = load_all(&paths.l1, &paths.l2, &paths.l3)?;
    vibe_settings::cli::set_in_layer(&schema, &mut raw.l1, key, value.clone(), Layer::L1)?;
    let resolved = resolver::resolve(raw.clone(), &schema, toml::Table::new(), toml::Table::new());
    let shadowed_by = match resolved.inspect(key).map(|v| v.origin) {
        Some(Origin::L2) => Some(Layer::L2),
        Some(Origin::L3) => Some(Layer::L3),
        _ => None,
    };
    if !crate::commands::prefs::tui::settings::editor::save_editor(&paths.l1, key, value)? {
        vibe_settings::persist::write_layer(&paths.l1, &raw.l1, Layer::L1)?;
    }
    Ok(ModeWriteOutcome { shadowed_by })
}

pub const ENV_UI_LANG: &str = "VIBE_UI_LANG";
pub const ENV_UI_TIER: &str = "VIBE_UI_TIER";

pub(crate) fn parse_ui_lang_env(raw: Option<&str>) -> Option<crate::commands::tg_i18n::UiLang> {
    use crate::commands::tg_i18n::UiLang;
    match raw.map(str::trim) {
        Some(v) if v.eq_ignore_ascii_case("ru") => Some(UiLang::Ru),
        Some(v) if v.eq_ignore_ascii_case("en") => Some(UiLang::En),
        _ => None,
    }
}

pub(crate) fn parse_ui_tier_env(raw: Option<&str>) -> Option<super::super::theme::Tier> {
    use super::super::theme::Tier;
    match raw.map(str::trim) {
        Some(v) if v.eq_ignore_ascii_case("t0") || v == "0" => Some(Tier::T0),
        Some(v) if v.eq_ignore_ascii_case("t1") || v == "1" => Some(Tier::T1),
        Some(v) if v.eq_ignore_ascii_case("t2") || v == "2" => Some(Tier::T2),
        Some(v) if v.eq_ignore_ascii_case("t3") || v == "3" => Some(Tier::T3),
        _ => None,
    }
}

pub(crate) fn env_ui_lang() -> Option<crate::commands::tg_i18n::UiLang> {
    parse_ui_lang_env(std::env::var(ENV_UI_LANG).ok().as_deref())
}

pub(crate) fn env_ui_tier() -> Option<super::super::theme::Tier> {
    parse_ui_tier_env(std::env::var(ENV_UI_TIER).ok().as_deref())
}

pub(crate) const fn ui_lang_code(lang: crate::commands::tg_i18n::UiLang) -> &'static str {
    match lang {
        crate::commands::tg_i18n::UiLang::En => "en",
        crate::commands::tg_i18n::UiLang::Ru => "ru",
    }
}

pub(crate) const fn ui_tier_code(tier: super::super::theme::Tier) -> &'static str {
    use super::super::theme::Tier;
    match tier {
        Tier::T0 => "T0",
        Tier::T1 => "T1",
        Tier::T2 => "T2",
        Tier::T3 => "T3",
    }
}

#[cfg(test)]
#[path = "editor_prefs_tests.rs"]
mod editor_prefs_tests;
