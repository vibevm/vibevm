#![deny(unsafe_code)]
use super::{ContribState, Pane};
use crate::commands::tree::tui::ui::hit_map::HitTarget;
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{theme::Theme, ui::hit_map::HitMap},
};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

pub(super) fn footer_hits(
    state: &ContribState,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    hits: &mut HitMap,
) {
    if area.is_empty() {
        return;
    }
    use crate::commands::tree::tui::ui::system::hint_bar::HintBar;
    let labels = state.legend(lang.tr(
        "P deploy · e settings · + add · m members · Space stage/fold · Tab panes · n area · r rename · t tree · f files · w worktree · a/u all/none · x delete area · X remove package · d default · z fold · ? Help",
        "P публикация · e настройки · + добавить · m состав · Space выбор/свернуть · Tab панели · n область · r имя · t дерево · f файлы · w рабочее дерево · a/u всё/снять · x удалить область · X убрать пакет · d по умолчанию · z свернуть · ? Справка",
    ));
    let entries = labels
        .split(" · ")
        .filter_map(|s| s.split_once(' '))
        .map(|(key, label)| super::widgets::hint(key, label))
        .collect::<Vec<_>>();
    let y = area.bottom() - 1;
    for h in HintBar::paint(
        Rect {
            y,
            height: 1,
            ..area
        },
        &entries,
        false,
        theme,
        buf,
    ) {
        let Some(&(name, code)) = [
            ("deploy", 'P'),
            ("edit", 'e'),
            ("add", '+'),
            ("members", 'm'),
        ]
        .get(h.original_index) else {
            continue;
        };
        if let Some(key) = state.keys.primary(
            super::bindings::GROUP,
            name,
            KeyEvent::new(KeyCode::Char(code), KeyModifiers::NONE),
        ) {
            hits.push(
                Rect::new(h.x, y, h.width, 1),
                HitTarget::Key(key.code, key.modifiers),
            );
        }
    }
}

impl ContribState {
    pub(crate) fn mouse_nested(
        &mut self,
        area: usize,
        index: usize,
        toggle: bool,
        lang: UiLang,
    ) -> bool {
        if !self.mouse_select(0, area) || !self.mouse_select(1, index) {
            return false;
        }
        if toggle {
            super::input::command(
                self,
                KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE),
                lang,
            );
        }
        true
    }

    pub(crate) fn mouse_modal(
        &mut self,
        focus_index: usize,
        index: Option<usize>,
        activate: bool,
        lang: UiLang,
    ) -> bool {
        use super::modals::Modal;
        let count = self.store.managed_packages.len();
        let Some(modal) = self.modal.as_mut() else {
            return false;
        };
        match modal {
            Modal::Danger { state, .. }
                if focus_index < 2 && index.is_some_and(|id| id as u64 == state.prompt_id()) =>
            {
                state.confirmed_selected = focus_index == 1
            }
            Modal::Name { focus, .. } if focus_index < 3 => *focus = focus_index,
            Modal::Add { focus, .. } if focus_index < 4 => *focus = focus_index,
            Modal::Scan {
                packages,
                cursor,
                focus,
                ..
            } if focus_index < 3 => {
                if let Some(index) = index {
                    if index >= packages.len() {
                        return false;
                    }
                    *cursor = index;
                }
                *focus = focus_index;
            }
            Modal::Members { cursor, focus, .. } if focus_index < 4 => {
                if let Some(index) = index {
                    if index >= count {
                        return false;
                    }
                    *cursor = index;
                }
                *focus = focus_index;
            }
            _ => return false,
        }
        if activate {
            self.modal_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), lang);
        }
        true
    }

    pub(crate) fn mouse_switch(&mut self, index: usize) -> bool {
        if let Some(super::modals::Modal::Add { switch, focus, .. }) = &mut self.modal {
            if index > 1 {
                return false;
            }
            *focus = 0;
            switch.set_active(index);
            return true;
        }
        false
    }

    pub(crate) fn draw_with_hits(
        &mut self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        hits: &mut HitMap,
    ) {
        super::render::draw_with_hits(self, area, buf, theme, lang, hits);
    }

    pub(crate) fn mouse_focus(&mut self, pane: u8) -> bool {
        if self.captures_keys() {
            return false;
        }
        self.pane = match pane {
            0 => Pane::Areas,
            1 => Pane::Packages,
            _ => return false,
        };
        true
    }

    pub(crate) fn mouse_select(&mut self, pane: u8, index: usize) -> bool {
        if self.captures_keys() {
            return false;
        }
        if pane == 0 {
            if !self.visible_areas().contains(&index) {
                return false;
            }
            if self.area_selection != index {
                self.package_selection = 0;
            }
            self.area_selection = index;
        } else if pane == 1 {
            if index >= self.visible_packages().len() {
                return false;
            }
            self.package_selection = index;
        } else {
            return false;
        }
        self.mouse_focus(pane)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        super::tui_store::contrib::{EVERYTHING_AREA_ID, ManagedPackage},
        modals::Modal,
    };
    use super::*;
    use std::collections::BTreeSet;

    fn fixture() -> ContribState {
        let mut state = ContribState::default();
        state.store.manage(
            ManagedPackage {
                id: "pkg".into(),
                path: "/workspace/pkg".into(),
                staged: false,
            },
            Some(EVERYTHING_AREA_ID),
        );
        state
    }

    #[test]
    fn nested_checkbox_stages_and_captive_modal_blocks_background() {
        let mut state = fixture();
        let before = state.store.is_staged_in(EVERYTHING_AREA_ID, "pkg");
        assert!(state.mouse_nested(0, 0, true, UiLang::En));
        assert_ne!(before, state.store.is_staged_in(EVERYTHING_AREA_ID, "pkg"));
        state.modal = Some(Modal::Members {
            area: EVERYTHING_AREA_ID.into(),
            checked: BTreeSet::new(),
            cursor: 0,
            focus: 0,
        });
        assert!(!state.mouse_nested(0, 0, true, UiLang::En));
        assert!(state.mouse_modal(0, Some(0), true, UiLang::En));
        assert!(
            matches!(&state.modal,Some(Modal::Members {checked,..}) if checked.contains("pkg"))
        );
        assert!(!state.mouse_modal(0, Some(100), true, UiLang::En));
        assert!(state.mouse_modal(3, None, true, UiLang::En));
        assert!(state.modal.is_none());
    }

    #[test]
    fn membership_geometry_and_footer_actions_are_render_recorded() {
        for (width, height, lang) in [(80, 24, UiLang::En), (160, 40, UiLang::Ru)] {
            let mut state = fixture();
            let area = Rect::new(0, 0, width, height);
            let mut buf = Buffer::empty(area);
            let mut hits = HitMap::default();
            state.draw_with_hits(area, &mut buf, &Theme::default(), lang, &mut hits);
            let mut keys = BTreeSet::new();
            for y in 0..height {
                for x in 0..width {
                    if let Some(HitTarget::Key(KeyCode::Char(key), _)) = hits.hit(x, y) {
                        keys.insert(key);
                    }
                }
            }
            assert!(keys.contains(&'P'));
            state.modal = Some(Modal::Members {
                area: EVERYTHING_AREA_ID.into(),
                checked: BTreeSet::new(),
                cursor: 0,
                focus: 0,
            });
            hits.clear();
            state.draw_with_hits(area, &mut buf, &Theme::default(), lang, &mut hits);
            assert_eq!(hits.hit(0, 0), Some(HitTarget::Block));
            assert!((0..height).any(|y| (0..width).any(|x| matches!(
                hits.hit(x, y),
                Some(HitTarget::ContribModal {
                    focus: 0,
                    index: Some(0),
                    activate: true
                })
            ))));
        }
    }
}
