#![deny(unsafe_code)]
use super::{
    ribbon::{COLLAPSE, RibbonFocus::*, RibbonHit as Hit, RibbonState},
    ribbon_render::{Paint, gallery_style},
    ribbon_tabs::tr,
};
use crate::commands::tree::tui::theme::Tier;
use ratatui_core::style::Modifier;

fn current(s: &RibbonState, action: &str, i: usize) -> bool {
    let pressed = |key: &str| s.toggles.pressed_actions.iter().any(|a| a == key);
    match action {
        "action://vibe.editor.shell/width.focus" => {
            if pressed("toggle.fit") {
                i == 3
            } else {
                [66, 78, 100].get(i) == Some(&s.toggles.text_width)
            }
        }
        "action://vibe.editor.shell/margins.menu" | "action://vibe.editor.shell/margins.dialog" => {
            pressed(
                [
                    "margins.normal",
                    "margins.narrow",
                    "margins.wide",
                    "margins.custom",
                ][i],
            )
        }
        _ => false,
    }
}
impl Paint<'_, '_> {
    pub(super) fn popup(&mut self, s: &RibbonState, idx: usize, offset: u16) {
        let v = self.view;
        let a = v.area;
        let t = v.theme;
        let mode = matches!(
            s.focus,
            Dropdown {
                item_idx: COLLAPSE,
                ..
            }
        );
        let gallery = matches!(s.focus, StyleGallery { .. });
        let children = s.children();
        let count = if mode { 4 } else { children.len() };
        let width = (28 + 2).min(a.width);
        let x = match s.focus {
            Dropdown {
                item_idx: COLLAPSE, ..
            } => a.right() - width,
            _ => self
                .hits
                .iter()
                .find_map(|(r, h)| (*h == Hit::Item(s.focused_item()?)).then_some(r.x))
                .unwrap_or(a.x)
                .min(a.right() - width),
        };
        let y = a.y + offset.min(a.height.saturating_sub(count as u16));
        for i in 0..count {
            let (key, label) = if mode {
                let (en, ru) = [
                    ("Full", "Полная"),
                    ("Compact", "Компактная"),
                    ("Tabs", "Вкладки"),
                    ("Hidden", "Скрытая"),
                ][i];
                ((i + 1).to_string(), tr(v.lang, en, ru).to_owned())
            } else {
                let c = &children[i];
                let label = if gallery && i > 0 {
                    format!("{} {i}", tr(v.lang, "Heading", "Заголовок"))
                } else if gallery {
                    tr(v.lang, "Normal", "Обычный").into()
                } else {
                    match c.action {
                        "action://vibe.editor.shell/width.focus" => [
                            "66",
                            "78",
                            "100",
                            tr(v.lang, "Fit to window", "По ширине окна"),
                        ][i]
                            .into(),
                        "action://vibe.editor.shell/margins.menu" => [
                            tr(v.lang, "Normal 4/4/1/1", "Обычные 4/4/1/1"),
                            tr(v.lang, "Narrow 2/2/1/1", "Узкие 2/2/1/1"),
                            tr(v.lang, "Wide 8/8/1/1", "Широкие 8/8/1/1"),
                        ][i]
                            .into(),
                        "action://vibe.editor.shell/margins.dialog" => {
                            tr(v.lang, "Custom margins…", "Настраиваемые поля…").into()
                        }
                        _ => s
                            .catalog
                            .get(c.action)
                            .map(|e| e.label(v.lang).into())
                            .unwrap_or_default(),
                    }
                };
                (c.keytip.letter(v.lang).to_string(), label)
            };
            let mut style = t.editor_text_on(t.ribbon_body());
            let marker = if !mode && !gallery && current(s, children[i].action, i) {
                v.glyphs.ribbon_icon("•", "*")
            } else {
                " "
            };
            let mut label = label;
            if gallery && s.toggles.pressed(&children[i]) {
                style = style.patch(t.ribbon_toggled_style());
                if t.tier() == Tier::T1 {
                    style = style.add_modifier(Modifier::REVERSED);
                }
                if v.glyphs.mono {
                    label = format!("[{label}]");
                }
            }
            if gallery {
                style = gallery_style(t, style, i);
            }
            if v.glyphs.ascii() {
                label = super::glyphs::ascii_chrome(&label);
            }
            if idx == i {
                style = style.patch(t.ribbon_focused_style())
            }
            self.put(
                x,
                y + i as u16,
                &format!("  {marker} {label}"),
                width,
                style,
                Some(Hit::Sub(i)),
            );
            self.put(x, y + i as u16, &key, 1, t.key_label_style(), None);
        }
    }
}
