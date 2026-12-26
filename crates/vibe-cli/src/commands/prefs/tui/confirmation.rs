#![deny(unsafe_code)]
use super::{
    state::PrefsApp,
    vibemux_pages::{self, Intent},
};
use crate::commands::tree::tui::ui::{
    DangerModal, DangerModalState, DangerOutcome, danger_modal_rich::ConfirmTone, hit_map::HitMap,
};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent};
use vibe_settings::loader::{Layer::*, load_all};

pub(super) struct Pending {
    clear: bool,
    focus: DangerModalState,
}
impl PrefsApp {
    pub(crate) fn mux_page(&self) -> Option<usize> {
        vibemux_pages::index(self.open_page.as_deref()?)
    }
    pub(crate) fn sync_mux(&mut self) {
        let path = |l| self.paths.path(l);
        let result = load_all(path(L1), path(L2), path(L3))
            .map_err(|e| e.to_string())
            .and_then(|raw| {
                vibe_settings::vibemux::resolve(
                    raw,
                    path(L2)
                        .parent()
                        .and_then(|d| d.parent())
                        .and_then(|d| d.to_str())
                        .unwrap_or_default(),
                )
            });
        match result {
            Ok(prefs) => self.vibemux.sync(&vibemux_pages::Draft {
                prefs,
                ..self.vibemux.draft.clone()
            }),
            Err(e) => self.flash = Some(e),
        }
    }
    pub(super) fn save_mux(&mut self) -> bool {
        match self.vibemux.persist(self.paths.path(L1)) {
            Ok(()) => {
                self.vibemux.saved();
                self.flash = Some(self.lang.tr("✓ Saved", "✓ Сохранено").into());
                true
            }
            Err(e) => {
                self.flash = Some(e.to_string());
                false
            }
        }
    }
    pub(super) fn mux_key(&mut self, key: KeyEvent) -> Option<rat_salsa::Control<super::AppEvent>> {
        use rat_salsa::Control::Changed;
        let page = self.mux_page()?;
        if !self.form_focused && self.vibemux.confirm_reset.is_none() {
            return None;
        }
        self.flash = None;
        match self.vibemux.key(page, key) {
            Some(Intent::Changed) => {}
            Some(Intent::Save) => {
                self.save_mux();
            }
            Some(Intent::OpenGridEditor) => {
                self.flash = Some(
                    self.lang
                        .tr(
                            "Open Desktop grids in vibemux to edit layouts",
                            "Для правки откройте «Сетки столов» в vibemux",
                        )
                        .into(),
                )
            }
            None => match key.code {
                K::Tab | K::BackTab | K::Esc => return Some(self.request_leave(false)),
                K::Char('r') => self.confirm(false),
                K::F(5) | K::Char('l') => {
                    self.flash = Some(
                        self.lang
                            .tr("User layer L1 only", "Только слой пользователя L1")
                            .into(),
                    )
                }
                _ => return None,
            },
        }
        Some(Changed)
    }
    pub(super) fn danger_open(&self) -> bool {
        self.danger.is_some()
            || self.vibemux.confirm_reset.is_some()
            || self.agents.reset_confirm.is_some()
            || self.agents.host_confirm.is_some()
    }
    pub(super) fn confirm(&mut self, clear: bool) {
        if (clear && self.form.as_ref().and_then(|f| f.focused_field()).is_some())
            || (!clear && self.has_unsaved_changes())
        {
            self.danger = Some(Pending {
                clear,
                focus: DangerModalState::new(),
            });
        }
    }
    pub(super) fn danger_key(&mut self, k: KeyEvent) {
        let Some(p) = &mut self.danger else { return };
        match p.focus.handle_key(k) {
            DangerOutcome::Pending => return,
            DangerOutcome::Cancelled => {}
            DangerOutcome::Confirmed => {
                if p.clear {
                    if let Some(form) = &mut self.form {
                        match form.clear_focused(&self.schema, &self.prefs) {
                            Ok(()) => {
                                if let Ok(updated) = form.reload(&self.schema) {
                                    self.prefs = updated;
                                    self.bodies.clear();
                                }
                                self.refresh_appearance();
                            }
                            Err(e) => self.flash = Some(e.to_string()),
                        }
                    }
                } else {
                    self.agents.discard();
                    self.vibemux.discard();
                    if let Some(form) = &mut self.form {
                        form.reset(&self.prefs);
                        self.refresh_appearance();
                    }
                }
            }
        }
        self.danger = None;
    }
    pub(super) fn danger_modal(&self, r: Rect, b: &mut Buffer, hits: &mut HitMap) {
        let Some(p) = &self.danger else { return };
        hits.block(r);
        let l = self.lang;
        let (title, action, detail, note) = if p.clear {
            let Some(f) = &self.form else { return };
            (
                l.tr("Clear this layer?", "Очистить значение в слое?"),
                l.tr("Clear", "Очистить"),
                format!(
                    "{} · {}",
                    f.focused_layer().label(),
                    f.focused_field().map_or("", |field| &field.key)
                ),
                l.tr(
                    "Saved immediately. The inherited value will apply.",
                    "Запись сразу. Вступит в силу унаследованное значение.",
                ),
            )
        } else {
            (
                l.tr("Discard changes?", "Сбросить изменения?"),
                l.tr("Discard", "Сбросить"),
                format!(
                    "{} · {}: {}",
                    self.page_name(),
                    l.tr("Unsaved", "Не сохранено"),
                    self.dirty_count()
                ),
                l.tr(
                    "Your saved settings will not change.",
                    "Сохранённые настройки не изменятся.",
                ),
            )
        };
        DangerModal::new(detail, vec![note.into()], "", l)
            .with_tone(ConfirmTone::Danger)
            .with_title(title)
            .with_buttons(l.tr("Cancel", "Отмена"), action)
            .with_max_width(66)
            .render_with_hits(r, b, &self.theme, &p.focus, hits);
    }
}
