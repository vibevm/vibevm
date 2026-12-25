#![deny(unsafe_code)]
//! Overlays capture input before shell navigation or provider dispatch.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::commands::tree::tui::ui::{DangerModalState, DangerOutcome};
use ratatui_crossterm::crossterm::event::KeyEventKind;
use slot_engine::actions::{ActionContext, VIRTUAL_PLACES, resolve_actions};
pub(super) enum WorktreeOverlay {
    Menu(usize),
    Properties,
    Relabel(PathBuf, String),
    Filter,
    History(usize),
    Virtual(usize),
    Undo {
        cwd: PathBuf,
        op_id: Option<String>,
        summary: String,
        state: DangerModalState,
    },
}
impl WorkspaceApp {
    pub(super) fn slot_overlay_event(&mut self, event: &Event) -> Option<Control<AppEvent>> {
        let mut overlay = self.worktrees.overlay.take()?;
        let mut keep = true;
        match event {
            Event::Key(k) if k.kind == KeyEventKind::Press => {
                if k.code == K::Esc {
                    return Some(Control::Changed);
                }
                match &mut overlay {
                    WorktreeOverlay::Menu(row) => {
                        let actions = resolve_actions(ActionContext {
                            selector_mode: self.is_selector(),
                        });
                        match k.code {
                            K::Up => *row = row.saturating_sub(1),
                            K::Down => *row = (*row + 1).min(actions.len() - 1),
                            K::Enter => {
                                let action = &actions[*row];
                                if !action.enabled {
                                    return Some(self.inspection_only());
                                }
                                let key = action.id.key();
                                return Some(
                                    if key.modifiers == KeyModifiers::SHIFT
                                        && matches!(key.code, K::Char('1'..='3'))
                                    {
                                        if let K::Char(c) = key.code
                                            && let Some(target) = Screen::from_shift_digit(
                                                c as u8 - b'0',
                                                Screen::Projects,
                                            )
                                        {
                                            self.navigate(target, NavIntent::Plain);
                                        }
                                        Control::Changed
                                    } else {
                                        self.worktree_command(key)
                                    },
                                );
                            }
                            _ => {}
                        }
                    }
                    WorktreeOverlay::Relabel(path, text) => match k.code {
                        K::Char(c)
                            if !c.is_control()
                                && !k
                                    .modifiers
                                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                        {
                            text.push(c)
                        }
                        K::Backspace => {
                            text.pop();
                        }
                        K::Enter => match vibe_wt::run_place_relabel(path, None, text) {
                            Ok(_) => {
                                self.refresh_worktrees(None);
                                keep = false;
                            }
                            Err(e) => self.worktree_notice(&e.to_string()),
                        },
                        _ => {}
                    },
                    WorktreeOverlay::Filter => match k.code {
                        K::Char(c) => self.worktrees.filter.push(c),
                        K::Backspace => {
                            self.worktrees.filter.pop();
                        }
                        K::Enter => keep = false,
                        _ => {}
                    },
                    WorktreeOverlay::History(row) => {
                        let slot = self.worktrees.active_slot_mut();
                        match k.code {
                            K::Up => *row = row.saturating_sub(1),
                            K::Down => {
                                *row =
                                    (*row + 1).min(slot.history.entries().len().saturating_sub(1))
                            }
                            K::Enter => {
                                while slot.history.position() > *row {
                                    slot.history_back();
                                }
                                while slot.history.position() < *row {
                                    if !slot.history_forward() {
                                        break;
                                    }
                                }
                                keep = false;
                            }
                            _ => {}
                        }
                    }
                    WorktreeOverlay::Virtual(row) => match k.code {
                        K::Up => *row = row.saturating_sub(1),
                        K::Down => *row = (*row + 1).min(VIRTUAL_PLACES.len() - 1),
                        K::Enter => {
                            let p = &VIRTUAL_PLACES[*row];
                            self.worktree_notice(self.lang.tr(p.label_en, p.label_ru));
                            keep = false;
                        }
                        _ => {}
                    },
                    WorktreeOverlay::Undo {
                        cwd, op_id, state, ..
                    } => match state.handle_key(*k) {
                        DangerOutcome::Cancelled => keep = false,
                        DangerOutcome::Confirmed => {
                            match vibe_wt::run_undo(
                                cwd,
                                &vibe_wt::WtEnv::empty(),
                                &vibe_wt::UndoOptions {
                                    op_id: op_id.clone(),
                                    ..Default::default()
                                },
                            ) {
                                Ok(r) => {
                                    self.worktree_notice(&r.summary);
                                    self.refresh_worktrees(None);
                                }
                                Err(e) => self.worktree_notice(&e.to_string()),
                            }
                            keep = false;
                        }
                        _ => {}
                    },
                    WorktreeOverlay::Properties => {
                        if k.code == K::Enter {
                            keep = false;
                        }
                    }
                }
            }
            Event::Paste(text) => match &mut overlay {
                WorktreeOverlay::Relabel(_, s) => {
                    s.extend(text.chars().filter(|c| !c.is_control()))
                }
                WorktreeOverlay::Filter => self.worktrees.filter.push_str(&repos::safe_text(text)),
                _ => {}
            },
            _ => {}
        }
        if keep {
            self.worktrees.overlay = Some(overlay);
        }
        Some(Control::Changed)
    }
    pub(super) fn draw_slot_overlay(&self, area: Rect, buf: &mut Buffer) {
        let Some(overlay) = &self.worktrees.overlay else {
            return;
        };
        let top = self.chrome_height();
        let area = if area.height > top + 4 {
            Rect::new(
                area.x,
                area.y.saturating_add(top),
                area.width,
                area.height.saturating_sub(top),
            )
        } else {
            area
        };
        use super::modal_ui::*;
        let l = self.lang;
        let lines: Vec<String>;
        let body;
        let dialog = match overlay {
            WorktreeOverlay::Menu(row) => {
                slot_engine::actions::draw_mapped_menu(
                    area,
                    buf,
                    &self.theme,
                    self.lang,
                    self.lang
                        .tr("Actions · Worktrees", "Действия · Рабочие деревья"),
                    ActionContext {
                        selector_mode: self.is_selector(),
                    },
                    *row,
                    |a| {
                        self.worktrees
                            .keys
                            .default_label("vibe.worktrees", a.id.key(), a.shortcut)
                    },
                );
                return;
            }
            WorktreeOverlay::Properties => {
                body = self
                    .worktrees
                    .preview_cache
                    .as_ref()
                    .map(|p| p.text.as_str())
                    .unwrap_or_else(|| l.tr("Unavailable", "Недоступно"));
                spec(
                    l,
                    ModalKind::Message,
                    l.tr("Properties", "Свойства"),
                    vec![ModalBlock::Paragraph(body)],
                    l.tr("Close", "Закрыть"),
                    true,
                )
            }
            WorktreeOverlay::Relabel(_, text) => spec(
                l,
                ModalKind::Form,
                l.tr("Relabel", "Изменить метку"),
                vec![field(
                    l.tr("Place label", "Метка места"),
                    text,
                    l.tr("Label", "Метка"),
                )],
                l.tr("Apply label", "Применить метку"),
                true,
            ),
            WorktreeOverlay::Filter => spec(
                l,
                ModalKind::Form,
                l.tr("Filter", "Фильтр"),
                vec![field(
                    l.tr("Filter", "Фильтр"),
                    &self.worktrees.filter,
                    l.tr("All places", "Все места"),
                )],
                l.tr("Apply filter", "Применить фильтр"),
                true,
            ),
            WorktreeOverlay::History(row) | WorktreeOverlay::Virtual(row) => {
                let history = matches!(overlay, WorktreeOverlay::History(_));
                lines = if history {
                    self.worktrees
                        .active_slot()
                        .history
                        .entries()
                        .iter()
                        .map(|a| {
                            use slot_engine::SlotRootAnchor::*;
                            repos::safe_text(&match a {
                                RepoRoot { repo_name, .. } => repo_name.clone(),
                                PlaceNode {
                                    place_label, path, ..
                                } => format!("{place_label} · {}", path.display()),
                                BranchNode { name, .. } => name.clone(),
                                Directory { path } => path.display().to_string(),
                            })
                        })
                        .collect()
                } else {
                    VIRTUAL_PLACES
                        .iter()
                        .map(|p| l.tr(p.label_en, p.label_ru).into())
                        .collect()
                };
                let blocks = if lines.is_empty() {
                    vec![ModalBlock::Note(l.tr("No entries", "Нет записей"))]
                } else {
                    vec![ModalBlock::ListRows(
                        lines
                            .iter()
                            .enumerate()
                            .map(|(i, label)| ListRow {
                                label,
                                active: i == *row,
                            })
                            .collect(),
                    )]
                };
                spec(
                    l,
                    ModalKind::List,
                    if history {
                        l.tr("History", "История")
                    } else {
                        l.tr("Virtual places", "Виртуальные места")
                    },
                    blocks,
                    l.tr("Open place", "Открыть место"),
                    !lines.is_empty(),
                )
            }
            WorktreeOverlay::Undo { summary, state, .. } => {
                let mut d = spec(
                    l,
                    ModalKind::Danger,
                    l.tr("Undo last operation?", "Отменить последнее действие?"),
                    vec![ModalBlock::Warning(summary)],
                    l.tr("Undo operation", "Отменить действие"),
                    true,
                );
                d.focused_button = usize::from(state.confirmed_selected);
                d
            }
        };
        Modal::paint(area, &dialog, &self.theme, buf);
    }
}
