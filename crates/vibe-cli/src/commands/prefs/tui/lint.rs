#![deny(unsafe_code)]
//! The "check all layers" action (PROP-041 §6 `#lint-all`) — a flat list of
//! every schema violation across L1/L2/L3, opened as a modal over the surface.
//! Runs [`schema::validate`] on each loaded layer file, tags each diagnostic
//! with its layer, and renders a shared modal with a selectable list.
//! Selecting an entry and pressing `Enter` jumps to the owning page focused on
//! that field (`#lint-all`'s jump-to-field); `Esc` closes the modal.
//!
//! The modal is app-level state on [`PrefsApp`](super::state::PrefsApp): it can
//! be opened whether or not a page is open, and jump-to-field opens the owning
//! page when one exists. Unknown keys (typos no page owns) still list — their
//! jump is a no-op that closes the modal (the list itself is the diagnostic
//! surface; the fix is `vibe prefs migrate` or a manual edit).

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-settings/PROP-041#lint-all");

use super::render::hint;
use ratatui_core::buffer::Buffer;
use ratatui_core::layout::Rect;
use vibe_settings::loader::{Layer, load_layer};
use vibe_settings::schema::{DiagnosticKind, Schema, validate};

use crate::commands::tree::tui::theme::Theme;
use crate::commands::tree::tui::ui::system::modal::{
    ListRow, Modal, ModalBlock, ModalKind, ModalSpec,
};

use super::form::LayerPaths;

// ── LintEntry / LintState ───────────────────────────────────────────────────

/// One schema violation found in one layer file (PROP-041 §6 `#lint-all`). The
/// layer tag + the diagnostic's path/kind/message; the render flattens these
/// into one selectable row.
#[derive(Debug, Clone)]
pub struct LintEntry {
    /// The layer the diagnostic was found in (L1/L2/L3).
    pub layer: Layer,
    /// The dotted path the diagnostic is about.
    pub path: String,
    /// The diagnostic kind (unknown key / deprecated / …).
    pub kind: DiagnosticKind,
    /// The human-readable message (already cites the rule / migration target).
    pub message: String,
}

/// The modal state — the flat entry list + the selection index (PROP-041 §6
/// `#lint-all`). Owned by [`PrefsApp`](super::state::PrefsApp) when the modal
/// is open; `None` when it is closed.
#[derive(Debug, Clone)]
pub struct LintState {
    /// Every violation across L1/L2/L3, layered-tagged.
    pub entries: Vec<LintEntry>,
    /// The selected row (clamped into range on construct + navigation).
    pub selected: usize,
}

impl LintState {
    /// Build the modal state by running [`schema::validate`] on each loaded
    /// layer file (PROP-041 §6 `#lint-all`). A missing file is an empty table
    /// (PROP-040 §3 `#missing-is-default`); an unreadable one is skipped (the
    /// boot diagnostics already surface parse errors — this pass focuses on
    /// schema violations). Entries are ordered L1 → L2 → L3 then by path.
    pub fn build(schema: &Schema, paths: &LayerPaths) -> Self {
        let mut entries = Vec::new();
        for layer in [Layer::L1, Layer::L2, Layer::L3] {
            let path = paths.path(layer);
            let table = load_layer(path).unwrap_or_default();
            for diag in validate(schema, &table) {
                entries.push(LintEntry {
                    layer,
                    path: diag.path.clone(),
                    kind: diag.kind,
                    message: diag.message,
                });
            }
        }
        Self {
            entries,
            selected: 0,
        }
    }

    /// Whether the lint list is empty (the modal shows a "clean" message then).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The selected entry, if any.
    #[must_use]
    pub fn selected(&self) -> Option<&LintEntry> {
        self.entries.get(self.selected)
    }

    /// Move the selection up one row (clamped at 0).
    pub fn up(&mut self) {
        self.selected = self.selected.saturating_sub(1);
    }

    /// Move the selection down one row (clamped at the last entry).
    pub fn down(&mut self) {
        if !self.entries.is_empty() {
            self.selected = (self.selected + 1).min(self.entries.len() - 1);
        }
    }
}

// ── render ──────────────────────────────────────────────────────────────────

/// Render the lint modal over the whole screen (PROP-041 §6 `#lint-all`). A
/// shared centered popup lists every violation as `[L2] path — message`,
/// with the selected row highlighted in the accent style. A clean tree shows a
/// "no warnings" line. The footer hint cites the navigation keys.
#[cfg(test)]
pub fn render_lint(area: Rect, buf: &mut Buffer, state: &LintState, theme: &Theme) {
    render_lint_localized(
        area,
        buf,
        state,
        theme,
        crate::commands::tg_i18n::UiLang::En,
    );
}

pub(crate) fn render_lint_localized(
    area: Rect,
    buf: &mut Buffer,
    state: &LintState,
    theme: &Theme,
    lang: crate::commands::tg_i18n::UiLang,
) {
    let title = format!(
        "{}: {}",
        lang.tr(
            "Check all layers - warnings",
            "Проверка всех слоёв - предупреждений"
        ),
        state.entries.len()
    );
    let labels: Vec<_> = state
        .entries
        .iter()
        .map(|e| {
            format!(
                "{} {} {}  {}",
                e.layer.label(),
                kind_glyph(e.kind),
                e.path,
                e.message
            )
        })
        .collect();
    let mut hints = vec![hint("Esc", lang.tr("Close", "Закрыть"), 0)];
    let body = if state.is_empty() {
        ModalBlock::Note(lang.tr(
            "No warnings — every layer is clean.",
            "Предупреждений нет — все слои чисты.",
        ))
    } else {
        hints.extend([
            hint("Enter", lang.tr("Jump", "Перейти"), 1),
            hint("↑/↓", lang.tr("move", "Выбор"), 2),
        ]);
        ModalBlock::ListRows(
            labels
                .iter()
                .enumerate()
                .map(|(i, label)| ListRow {
                    label,
                    active: i == state.selected,
                })
                .collect(),
        )
    };
    Modal::paint(
        area,
        &ModalSpec {
            kind: ModalKind::List,
            title: &title,
            blocks: vec![body],
            buttons: vec![],
            focused_button: 0,
            max_width: 96,
            max_height: area.height,
            hint_entries: hints,
        },
        theme,
        buf,
    );
}

/// The glyph for a diagnostic kind (the inline marker, in the warning style).
fn kind_glyph(kind: DiagnosticKind) -> &'static str {
    match kind {
        DiagnosticKind::UnknownKey => "!",
        DiagnosticKind::Deprecated => "~",
        // WrongScope is emitted by the resolver, not validate(); kept for
        // completeness so the lint list can carry it if a future pass adds it.
        DiagnosticKind::WrongScope => "?",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;
    use vibe_settings::schema::{Deprecation, KeyMeta, KeyType, Scope};

    fn paths(dir: &tempfile::TempDir) -> LayerPaths {
        LayerPaths::new(
            dir.path().join("l1.toml"),
            dir.path().join("l2.toml"),
            dir.path().join("settings.local.toml"),
        )
    }

    fn schema() -> Schema {
        let mut s = Schema::new();
        s.register(
            KeyMeta::new("vibe.tree.palette", KeyType::String, Scope::User, "palette").unwrap(),
        )
        .unwrap();
        s.register(
            KeyMeta::new("node.sort", KeyType::String, Scope::User, "sort")
                .unwrap()
                .with_deprecation(Deprecation::with_replacement("use tree.sort", "tree.sort")),
        )
        .unwrap();
        s
    }

    #[test]
    fn build_collects_unknown_and_deprecated_across_layers() {
        let dir = tempdir().unwrap();
        // L2: a typo + a deprecated key.
        fs::write(
            dir.path().join("l2.toml"),
            "vibe.tree.palate = \"oops\"\nnode.sort = \"name\"\n",
        )
        .unwrap();
        // L3: another typo.
        fs::write(dir.path().join("settings.local.toml"), "ghost.key = 1\n").unwrap();
        let state = LintState::build(&schema(), &paths(&dir));
        assert_eq!(state.entries.len(), 3, "three violations across L2+L3");
        // Layer-tagged: L2 carries the typo + deprecated; L3 carries the ghost.
        let l2: Vec<&LintEntry> = state
            .entries
            .iter()
            .filter(|e| e.layer == Layer::L2)
            .collect();
        assert_eq!(l2.len(), 2);
        let l3: Vec<&LintEntry> = state
            .entries
            .iter()
            .filter(|e| e.layer == Layer::L3)
            .collect();
        assert_eq!(l3.len(), 1);
        assert!(l3[0].path == "ghost.key");
    }

    #[test]
    fn build_on_clean_layers_yields_no_entries() {
        let dir = tempdir().unwrap();
        fs::write(
            dir.path().join("l2.toml"),
            "vibe.tree.palette = \"rose-pine\"\n",
        )
        .unwrap();
        let state = LintState::build(&schema(), &paths(&dir));
        assert!(state.is_empty());
    }

    #[test]
    fn build_skips_missing_layers() {
        // All three absent → empty (missing-is-default).
        let dir = tempdir().unwrap();
        let state = LintState::build(&schema(), &paths(&dir));
        assert!(state.is_empty());
    }

    #[test]
    fn navigation_clamps_at_the_ends() {
        let mut state = LintState {
            entries: vec![
                LintEntry {
                    layer: Layer::L2,
                    path: "a".into(),
                    kind: DiagnosticKind::UnknownKey,
                    message: "m".into(),
                },
                LintEntry {
                    layer: Layer::L2,
                    path: "b".into(),
                    kind: DiagnosticKind::UnknownKey,
                    message: "m".into(),
                },
            ],
            selected: 0,
        };
        state.up();
        assert_eq!(state.selected, 0, "clamped at top");
        state.down();
        assert_eq!(state.selected, 1);
        state.down();
        assert_eq!(state.selected, 1, "clamped at bottom");
    }

    #[test]
    fn render_lint_draws_entries_and_footer() {
        let theme = Theme::default();
        let state = LintState {
            entries: vec![
                LintEntry {
                    layer: Layer::L2,
                    path: "tree.palate".into(),
                    kind: DiagnosticKind::UnknownKey,
                    message: "unknown setting".into(),
                },
                LintEntry {
                    layer: Layer::L3,
                    path: "node.sort".into(),
                    kind: DiagnosticKind::Deprecated,
                    message: "deprecated".into(),
                },
            ],
            selected: 0,
        };
        let area = Rect::new(0, 0, 60, 20);
        let mut buf = Buffer::empty(area);
        render_lint(area, &mut buf, &state, &theme);
        let rendered = buffer_string(&buf, area);
        assert!(rendered.contains("Check all layers"), "title present");
        assert!(rendered.contains("tree.palate"), "entry path present");
        assert!(rendered.contains("node.sort"), "second entry present");
        assert!(rendered.contains("move"), "footer hint present");
    }

    #[test]
    fn render_lint_clean_shows_no_warnings_line() {
        let theme = Theme::default();
        let state = LintState {
            entries: Vec::new(),
            selected: 0,
        };
        let area = Rect::new(0, 0, 60, 20);
        let mut buf = Buffer::empty(area);
        render_lint(area, &mut buf, &state, &theme);
        let rendered = buffer_string(&buf, area);
        assert!(rendered.contains("No warnings"), "clean message present");
    }

    fn buffer_string(buf: &Buffer, area: Rect) -> String {
        let mut out = String::new();
        for y in area.y..area.y + area.height {
            for x in area.x..area.x + area.width {
                out.push_str(buf[ratatui_core::layout::Position::new(x, y)].symbol());
            }
            out.push('\n');
        }
        out
    }
}
