#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::ui::system::{form::FormField, hint_bar::HintEntry, modal::*};
use ratatui_core::{buffer::Buffer, layout::Rect};
use slot_engine::SlotRootAnchor;

pub(super) fn hint<'a>(key: &'a str, label: &'a str, priority: u8) -> HintEntry<'a> {
    HintEntry {
        key,
        label,
        priority,
        is_help: key == "?",
    }
}

pub(super) fn spec(kind: ModalKind, title: &str) -> ModalSpec<'_> {
    ModalSpec {
        kind,
        title,
        blocks: vec![],
        buttons: vec![],
        focused_button: 0,
        max_width: 92,
        max_height: u16::MAX,
        hint_entries: vec![],
    }
}

impl BranchesState {
    pub(crate) fn draw_overlay(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        chrome_height: u16,
        selector_mode: bool,
    ) {
        let Some(overlay) = &self.overlay else { return };
        let y = area.y.max(chrome_height).min(area.bottom());
        let area = Rect::new(area.x, y, area.width, area.bottom() - y);
        let cancel = lang.tr("Cancel", "Отмена");
        let mut spec = spec(ModalKind::Form, "");
        let title;
        let note;
        let rows: Vec<String>;
        let source;
        let value;
        let error;
        let mut enabled = true;
        let mut action = lang.tr("Open", "Открыть");
        let mut list = None;
        match overlay {
            BranchOverlay::Merge(m) => {
                return merge_modal::draw_branch_merge_modal(m, area, buf, theme, lang);
            }
            BranchOverlay::Subtree { modal, .. } => {
                return modal.draw_localized(area, buf, theme, lang);
            }
            BranchOverlay::Menu(row) => {
                return self.menu(area, buf, theme, lang, *row, selector_mode);
            }
            BranchOverlay::DeleteConfirm {
                branch,
                summary,
                state,
            } => {
                spec.kind = ModalKind::Danger;
                title = format!(
                    "{} {}?",
                    lang.tr("Delete branch", "Удалить ветку"),
                    repos::safe_text(branch)
                );
                spec.title = &title;
                rows = summary.iter().map(|s| repos::safe_text(s)).collect();
                spec.blocks
                    .extend(rows.iter().map(|s| ModalBlock::Paragraph(s)));
                let undo = self.shortcut("undo", "Ctrl+Z");
                note = match lang {
                    UiLang::Ru => format!("Сохранится резервная ссылка. {undo} восстановит ветку."),
                    _ => format!("A backup ref is kept. {undo} restores the branch."),
                };
                spec.blocks.push(ModalBlock::Note(&note));
                spec.focused_button = usize::from(state.confirmed_selected);
                action = lang.tr("Delete branch", "Удалить ветку");
            }
            BranchOverlay::UndoConfirm { summary, state, .. } => {
                spec.kind = ModalKind::Danger;
                spec.title = lang.tr("Undo operation?", "Отменить операцию?");
                note = repos::safe_text(summary);
                spec.blocks.push(ModalBlock::Paragraph(&note));
                spec.focused_button = usize::from(state.confirmed_selected);
                action = lang.tr("Undo operation", "Отменить операцию");
            }
            BranchOverlay::SwitchInPlace {
                branch,
                places,
                selected,
                error: err,
            } => {
                spec.title = lang.tr("Open branch in place", "Переключить ветку в месте");
                source = repos::safe_text(branch);
                spec.blocks.push(ModalBlock::Heading(&source));
                error = err.as_deref().map(repos::safe_text);
                if let Some(e) = &error {
                    spec.blocks.push(ModalBlock::Warning(e));
                }
                rows = places
                    .iter()
                    .map(|p| repos::safe_text(&format!("{} ({})", p.id, p.label)))
                    .collect();
                list = Some((&rows, *selected));
                action = lang.tr("Switch branch", "Переключить ветку");
            }
            BranchOverlay::History(selected) => {
                spec.title = lang.tr("History", "История");
                let slot = if self.dual.focus == 0 {
                    &self.dual.left
                } else {
                    &self.dual.right
                };
                rows = slot
                    .history
                    .entries()
                    .iter()
                    .map(|anchor| match anchor {
                        SlotRootAnchor::BranchNode { name, .. } => repos::safe_text(name),
                        SlotRootAnchor::RepoRoot { repo_name, .. } => repos::safe_text(repo_name),
                        _ => lang.tr("Place", "Место").into(),
                    })
                    .collect();
                list = Some((&rows, *selected));
            }
            _ => {
                let (from, text, err) = match overlay {
                    BranchOverlay::Create {
                        from_branch,
                        name,
                        error,
                    } => {
                        spec.title = lang.tr("Create branch", "Создать ветку");
                        action = spec.title;
                        (Some(from_branch), name, error.as_deref())
                    }
                    BranchOverlay::Rename {
                        old_name,
                        new_name,
                        error,
                    } => {
                        spec.title = lang.tr("Rename branch", "Переименовать ветку");
                        action = spec.title;
                        (Some(old_name), new_name, error.as_deref())
                    }
                    BranchOverlay::Filter => {
                        spec.title = lang.tr("Filter branches", "Фильтр веток");
                        action = lang.tr("Apply filter", "Применить фильтр");
                        (None, &self.filter, None)
                    }
                    _ => unreachable!(),
                };
                if let Some(from) = from {
                    source = repos::safe_text(from);
                    spec.blocks
                        .push(ModalBlock::KeyValue(vec![(lang.tr("From", "Из"), &source)]));
                    enabled = !text.trim().is_empty();
                }
                value = repos::safe_text(text);
                error = err.map(repos::safe_text);
                spec.blocks.push(ModalBlock::Fields(vec![FormField {
                    label: if from.is_some() {
                        lang.tr("Name", "Имя")
                    } else {
                        lang.tr("Filter", "Фильтр")
                    },
                    value: &value,
                    placeholder: lang.tr("Branch name", "Имя ветки"),
                    caption: if enabled {
                        error.as_deref()
                    } else {
                        Some(lang.tr("Enter a branch name", "Введите имя ветки"))
                    },
                    focused: true,
                    enabled: true,
                }]));
                spec.focused_button = usize::MAX;
            }
        }
        if let Some((rows, selected)) = list {
            spec.kind = ModalKind::List;
            enabled = selected < rows.len();
            if !enabled {
                spec.blocks
                    .push(ModalBlock::Note(lang.tr("No entries", "Нет записей")));
            }
            spec.blocks.push(ModalBlock::ListRows(
                rows.iter()
                    .enumerate()
                    .map(|(i, label)| ListRow {
                        label,
                        active: i == selected,
                    })
                    .collect(),
            ));
        } else {
            spec.buttons = vec![
                ModalButton {
                    label: cancel,
                    destructive: false,
                    enabled: true,
                },
                ModalButton {
                    label: action,
                    destructive: spec.kind == ModalKind::Danger,
                    enabled,
                },
            ];
        }
        if enabled {
            spec.hint_entries.push(hint(
                "Enter",
                if spec.kind == ModalKind::Danger && spec.focused_button == 0 {
                    cancel
                } else {
                    action
                },
                0,
            ));
        }
        if spec.kind == ModalKind::Danger {
            spec.hint_entries
                .push(hint("Tab", lang.tr("Choose", "Выбор"), 1));
        }
        spec.hint_entries.push(hint("Esc", cancel, 0));
        Modal::paint(area, &spec, theme, buf);
    }
}
