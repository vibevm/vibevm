//! Overlays capture input before shell navigation or provider dispatch.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::commands::tree::tui::ui::{DangerModal, DangerModalState, DangerOutcome, Window};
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
                                        shell::handle(&Event::Key(key), self)
                                            .unwrap_or(Control::Changed)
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
                            self.worktree_notice(VIRTUAL_PLACES[*row].label_en);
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
        let mut selected = None;
        let lines = match overlay {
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
            WorktreeOverlay::Properties => self
                .worktrees
                .preview_cache
                .as_ref()
                .map(|p| p.text.lines().map(String::from).collect())
                .unwrap_or_default(),
            WorktreeOverlay::Relabel(_, text) => vec![
                format!("Place label: {text}_"),
                "Enter: Apply · Esc: Cancel".into(),
            ],
            WorktreeOverlay::Filter => vec![format!("Filter: {}_", self.worktrees.filter)],
            WorktreeOverlay::History(row) => {
                selected = Some(*row);
                self.worktrees
                    .active_slot()
                    .history
                    .entries()
                    .iter()
                    .map(|a| format!("{a:?}"))
                    .collect()
            }
            WorktreeOverlay::Virtual(row) => {
                selected = Some(*row);
                VIRTUAL_PLACES
                    .iter()
                    .map(|p| self.lang.tr(p.label_en, p.label_ru).into())
                    .collect()
            }
            WorktreeOverlay::Undo { summary, state, .. } => {
                DangerModal::new(
                    "Undo last operation?",
                    vec![summary.clone()],
                    "Review before executing",
                    self.lang,
                )
                .render(area, buf, &self.theme, state);
                return;
            }
        };
        let inner = Window::centered(
            area,
            buf,
            match overlay {
                WorktreeOverlay::Properties => "Properties",
                WorktreeOverlay::Relabel(..) => "Relabel",
                WorktreeOverlay::Filter => "Filter",
                WorktreeOverlay::History(_) => "History",
                WorktreeOverlay::Virtual(_) => "Virtual places",
                _ => "Worktrees",
            },
            area.width.min(100),
            area.height.min((lines.len() + 2) as u16),
            &self.theme,
        );
        let start = selected
            .unwrap_or(0)
            .saturating_sub(inner.height.saturating_sub(1) as usize);
        for (i, line) in lines
            .iter()
            .enumerate()
            .skip(start)
            .take(inner.height as usize)
        {
            buf.set_stringn(
                inner.x,
                inner.y + (i - start) as u16,
                line,
                inner.width as usize,
                if selected == Some(i) {
                    self.theme.selection()
                } else {
                    self.theme.text()
                },
            );
        }
    }
}
