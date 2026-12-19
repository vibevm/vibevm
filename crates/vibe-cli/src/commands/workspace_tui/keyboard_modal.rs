#![deny(unsafe_code)]
//! Keyboard discovery and passive terminal diagnostics, outside the shell dispatcher.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::commands::tree::tui::{
    settings::{
        keyboard_layout::{BUILTIN_LAYOUTS, EffectiveLayoutMap, LayoutAssistantState},
        physical_input::{
            PhysicalKeyHint, PhysicalKeySource, TerminalKeyProbe, resolve_shift_digit_layer1,
        },
        ui_prefs::*,
    },
    ui::system::{
        hint_bar::HintEntry,
        modal::{ListRow, Modal, ModalBlock, ModalKind, ModalSpec},
    },
};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers as M};

pub(super) enum KeyboardModal {
    Assistant(AssistantUi),
    KeyProbe(TerminalKeyProbe),
}
#[derive(Default)]
pub(super) struct AssistantUi {
    selected: usize,
    probe: Option<LayoutAssistantState>,
    steps: usize,
    choice: Option<(String, Option<[char; 3]>)>,
    error: Option<String>,
}
impl KeyboardModal {
    pub(super) fn assistant() -> Self {
        Self::Assistant(Default::default())
    }
    pub(super) fn key_probe() -> Self {
        Self::KeyProbe(TerminalKeyProbe::new())
    }
    pub(super) fn draw(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        let hint = |key, label| HintEntry {
            key,
            label,
            priority: 1,
            is_help: false,
        };
        let mut hints = vec![hint("Esc", lang.tr("Close", "Закрыть"))];
        let mut blocks = Vec::new();
        let report;
        let confirmation;
        let presets;
        let title = match self {
            Self::KeyProbe(probe) => {
                let mut lines = probe
                    .report_entries(lang)
                    .into_iter()
                    .map(|(line, received)| if received { format!("+ {line}") } else { line })
                    .collect::<Vec<_>>();
                let fallback = lines.pop().unwrap();
                lines.insert(1, fallback);
                lines[2..].sort_by_key(|line| !line.starts_with("+ "));
                report = lines;
                blocks.push(ModalBlock::ListRows(
                    report
                        .iter()
                        .map(|label| ListRow {
                            label,
                            active: false,
                        })
                        .collect(),
                ));
                lang.tr("Terminal Key Probe", "Проба клавиш терминала")
            }
            Self::Assistant(ui) => {
                if let Some((id, custom)) = &ui.choice {
                    confirmation = format!(
                        "{}: {id} {}",
                        lang.tr("Confirm", "Подтвердите"),
                        custom
                            .map(|c| c.into_iter().collect::<String>())
                            .unwrap_or_default()
                    );
                    blocks.push(ModalBlock::Paragraph(&confirmation));
                    hints = vec![
                        hint("Esc", lang.tr("Cancel", "Отмена")),
                        hint(
                            "Enter",
                            lang.tr("Save to personal settings", "Сохранить в личные настройки"),
                        ),
                    ];
                } else if let Some(probe) = &ui.probe {
                    blocks.push(ModalBlock::Paragraph(probe.prompt_text(lang)));
                } else {
                    // Leave a space between the system cursor and each preset.
                    presets = BUILTIN_LAYOUTS
                        .iter()
                        .map(|v| format!(" {}", lang.tr(v.label_en, v.label_ru)))
                        .collect::<Vec<_>>();
                    blocks.push(ModalBlock::ListRows(
                        presets
                            .iter()
                            .enumerate()
                            .map(|(i, label)| ListRow {
                                label,
                                active: i == ui.selected,
                            })
                            .collect(),
                    ));
                    hints.extend([
                        hint("Enter", lang.tr("Choose", "Выбрать")),
                        hint("a", lang.tr("Detect", "Определить")),
                        hint("↑/↓", lang.tr("Preset", "Раскладка")),
                    ]);
                }
                if let Some(error) = &ui.error {
                    blocks.push(ModalBlock::Warning(error));
                }
                lang.tr("Keyboard Layout Assistant", "Помощник раскладки")
            }
        };
        Modal::paint(
            area,
            &ModalSpec {
                kind: ModalKind::List,
                title,
                blocks,
                buttons: vec![],
                focused_button: 0,
                max_width: 76,
                max_height: area.height,
                hint_entries: hints,
            },
            theme,
            buf,
        );
    }
}
pub(super) fn handle(event: &Event, hint: Option<PhysicalKeyHint>, app: &mut WorkspaceApp) -> bool {
    let Some(mut modal) = app.keyboard_modal.take() else {
        return false;
    };
    let Event::Key(key) = event else {
        app.keyboard_modal = Some(modal);
        return true;
    };
    if key.code == KeyCode::Esc && key.kind == KeyEventKind::Press {
        if let KeyboardModal::KeyProbe(probe) = &modal {
            app.ctrl_enter_confirmed |= probe.received("Ctrl+Enter");
            app.ctrl_shift_k_confirmed |= probe.received("Ctrl+Shift+K");
        }
        return true;
    }
    match &mut modal {
        KeyboardModal::KeyProbe(probe) => {
            probe.record(*key, hint);
            app.ctrl_enter_confirmed |= probe.received("Ctrl+Enter");
            app.ctrl_shift_k_confirmed |= probe.received("Ctrl+Shift+K");
        }
        KeyboardModal::Assistant(ui) if key.kind == KeyEventKind::Press => {
            if app.is_selector() {
                let _ = app.inspection_only();
                return true;
            }
            if let Some((id, custom)) = &ui.choice {
                if key.code == KeyCode::Enter {
                    match save(app, id, *custom) {
                        Ok(()) => return true,
                        Err(error) => ui.error = Some(error.to_string()),
                    }
                }
            } else if let Some(probe) = &mut ui.probe {
                if let KeyCode::Char(c) = key.code {
                    probe.feed_char(c);
                    ui.steps += 1;
                    if ui.steps == 3 {
                        ui.choice = Some((
                            probe.detected_layout_id().unwrap_or("us").into(),
                            probe.custom_shift_digits(),
                        ));
                    }
                }
            } else {
                match key.code {
                    KeyCode::Up => ui.selected = ui.selected.saturating_sub(1),
                    KeyCode::Down => ui.selected = (ui.selected + 1).min(BUILTIN_LAYOUTS.len() - 1),
                    KeyCode::Enter => {
                        ui.choice = Some((BUILTIN_LAYOUTS[ui.selected].id.into(), None))
                    }
                    KeyCode::Char('a') => ui.probe = Some(LayoutAssistantState::new()),
                    _ => {}
                }
            }
        }
        _ => {}
    }
    app.keyboard_modal = Some(modal);
    true
}
fn save(app: &mut WorkspaceApp, id: &str, custom: Option<[char; 3]>) -> Result<()> {
    anyhow::ensure!(!app.is_selector(), "Selection mode: inspection only");
    let loaded = crate::commands::prefs::load(&app.root)?;
    let mut shadowed = false;
    for (key, value) in [
        (KEYBOARD_LAYOUTS, toml::Value::String(id.into())),
        (
            KEYBOARD_CUSTOM_SHIFT_DIGITS,
            custom
                .map(|c| c.into_iter().collect::<String>())
                .unwrap_or_default()
                .into(),
        ),
        (KEYBOARD_HINT_DISMISSED, true.into()),
    ] {
        shadowed |= set_keyboard_pref_key(&loaded.paths, key, value)?
            .shadowed_by
            .is_some();
    }
    let loaded = crate::commands::prefs::load(&app.root)?;
    let resolved = vibe_settings::resolver::resolve(
        loaded.raw,
        &loaded.schema,
        Default::default(),
        Default::default(),
    );
    app.keyboard_prefs = read_keyboard_prefs(&resolved);
    app.layout_map = EffectiveLayoutMap::from_ids(
        &app.keyboard_prefs.layouts,
        app.keyboard_prefs.custom_shift_digits,
    );
    if let Some(settings) = &mut app.settings {
        settings.prefs = resolved;
        settings.close_page();
    }
    if shadowed {
        app.worktree_notice(app.lang.tr(
            "Keyboard preference saved; a higher settings layer overrides it",
            "Настройка клавиатуры сохранена, но её переопределяет более приоритетный слой настроек",
        ));
    }
    Ok(())
}
pub(super) fn resolve_header_screen(
    app: &mut WorkspaceApp,
    key: KeyEvent,
    hint: Option<PhysicalKeyHint>,
) -> Option<Screen> {
    if super::shell_dispatch::captures(app)
        || app.navigation_open()
        || app.keyboard_modal.is_some()
        || key.kind != KeyEventKind::Press
        || key
            .modifiers
            .intersects(M::CONTROL | M::ALT | M::SUPER | M::HYPER | M::META)
    {
        return None;
    }
    if hint.is_some_and(|h| {
        matches!(
            h.source,
            PhysicalKeySource::KittyBaseLayout | PhysicalKeySource::Win32VirtualKey
        )
    }) {
        app.physical_supported = true;
        if let Some(d) = resolve_shift_digit_layer1(hint) {
            return Screen::from_shift_digit(d);
        }
    }
    let KeyCode::Char(c) = key.code else {
        return None;
    };
    if key.modifiers == M::SHIFT && ('1'..='3').contains(&c) {
        return Screen::from_shift_digit(c as u8 - b'0');
    }
    if key.modifiers.is_empty() && c.is_ascii_digit() {
        return Screen::from_unshifted_digit(c, app.active);
    }
    if let Some(d) = app.layout_map.resolve_shift_digit(c) {
        return Screen::from_shift_digit(d);
    }
    if app.layout_map.detect_foreign_shift_punctuation(
        c,
        app.keyboard_hint_shown || app.keyboard_prefs.hint_dismissed,
        app.physical_supported,
    ) {
        app.keyboard_hint_shown = true;
        app.worktree_notice(app.lang.tr(
            "Keyboard layout: open Keyboard Layout Assistant in F1 search",
            "Раскладка: откройте помощник раскладки в поиске F1",
        ));
    }
    None
}
