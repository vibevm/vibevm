#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::ui::editor_chrome::ribbon::RibbonToggleState;
impl SessionEditor {
    pub(super) fn toggles(&self, p: PagePrefs, spec: SheetSpec, zen: bool) -> RibbonToggleState {
        let layout = ruler::DocLayoutDelta::from_spec(spec);
        let mut state = RibbonToggleState {
            in_code_injection: matches!(self, Markdown(md) if md.active_injection_lang().is_some()),
            size_locked: p.size_lock,
            is_dirty: self.is_dirty(),
            ..Default::default()
        };
        let mut press = |name: &str, active: bool| {
            if active {
                state.pressed_actions.push(name.into());
            }
        };
        press(
            match p.padding() {
                [4, 4, 1, 1] => "margins.normal",
                [2, 2, 1, 1] => "margins.narrow",
                [8, 8, 1, 1] => "margins.wide",
                _ => "margins.custom",
            },
            true,
        );
        press("toggle.fit", spec.fit_to_window);
        press("toggle.zen", zen);
        press("toggle.wrap", p.soft_wrap);
        press("toggle.marks", p.special != SpecialChars::Off);
        press(
            "layout.symmetric",
            i32::from(layout.sheet_left_offset) == -(layout.width() / 2),
        );
        match self {
            Markdown(e) => {
                let a = e.active_formatting_flags();
                press("bold", a.bold);
                press("italic", a.italic);
                press("underline", a.underline);
                press("strike", a.strike);
                press("spoiler", a.spoiler);
                press("code", a.code);
                press("list.bullet", a.bullet_list);
                press("list.numbered", a.numbered_list);
                press("list.task", a.task_list);
                press("quote", a.quote);
                press("toggle.compact", p.compact);
                let styles = ["style.normal", "one", "two", "three", "four", "five", "six"];
                press(styles[usize::from(a.heading_level)], true);
                press(
                    match e.mode() {
                        PreviewMode::Live => "mode.live",
                        PreviewMode::Reading => "mode.reading",
                        PreviewMode::Source => "mode.source",
                        PreviewMode::Split => "split",
                    },
                    true,
                );
            }
            Source(e) => {
                press("toggle.line.numbers", e.show_line_numbers());
                press("toggle.minimap", e.minimap_visible());
                state.active_lang = e.language_label();
            }
        }
        state
    }
}
