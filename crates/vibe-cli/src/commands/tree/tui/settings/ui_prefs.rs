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

pub const DEFAULT_MODE: &str = "vibe.ui.default_mode";
pub const COLOR_HEURISTIC: &str = "vibe.worktrees.color_heuristic";
pub const MONOCHROME_ROLE: &str = "vibe.worktrees.monochrome_role";
pub const DEFAULT_VIEW: &str = "vibe.worktrees.default_view";
pub const FAMILY_MODE: &str = "vibe.worktrees.family_mode";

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
wire_enum!(MonochromeRole { Accent => "accent", VibeOrange => "vibe-orange", Love => "love", Gold => "gold", Foam => "foam", Rose => "rose" });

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
    pub color_heuristic: bool,
    pub monochrome_role: MonochromeRole,
    pub default_view: WorktreeViewMode,
    pub family_mode: bool,
}

#[cfg_attr(
    not(test),
    allow(dead_code, reason = "Shell and Files integration point")
)]
pub fn read_ui_prefs(prefs: &ResolvedPrefs) -> (UiLaunchMode, WorktreePrefs) {
    let string = |key| prefs.get(key).and_then(toml::Value::as_str);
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
            color_heuristic: flag(COLOR_HEURISTIC),
            monochrome_role: string(MONOCHROME_ROLE)
                .and_then(MonochromeRole::parse)
                .unwrap_or_default(),
            default_view: string(DEFAULT_VIEW)
                .and_then(WorktreeViewMode::parse)
                .unwrap_or_default(),
            family_mode: flag(FAMILY_MODE),
        },
    )
}

pub(super) fn register(schema: &mut Schema) -> Result<(), SchemaError> {
    for (key, ty, default, description) in [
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
    let schema = super::build_schema();
    let mut raw = load_all(&paths.l1, &paths.l2, &paths.l3)?;
    vibe_settings::cli::set_in_layer(
        &schema,
        &mut raw.l1,
        DEFAULT_MODE,
        mode.label().into(),
        Layer::L1,
    )?;
    let resolved = resolver::resolve(raw.clone(), &schema, toml::Table::new(), toml::Table::new());
    let shadowed_by = match resolved.inspect(DEFAULT_MODE).map(|v| v.origin) {
        Some(Origin::L2) => Some(Layer::L2),
        Some(Origin::L3) => Some(Layer::L3),
        _ => None,
    };
    vibe_settings::persist::write_layer(&paths.l1, &raw.l1, Layer::L1)?;
    Ok(ModeWriteOutcome { shadowed_by })
}
