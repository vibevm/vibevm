#![deny(unsafe_code)]
use super::{
    edit::{Command, EditDialog},
    *,
};
use ratatui_core::style::Style;

impl ShortcutsView {
    pub(super) fn toolbar(&mut self, area: Rect, buf: &mut Buffer, t: &Theme, l: UiLang) -> u16 {
        use Command::*;
        let mut x = area.x;
        let mut y = area.y;
        for (cmd, label) in [
            (Replace, l.tr("[F4 Edit]", "[F4 Правка]")),
            (Reset, l.tr("[F5 Reset]", "[F5 Сброс]")),
            (Add, l.tr("[F6 Add]", "[F6 Доп.]")),
            (Unbind, l.tr("[F8 Unbind]", "[F8 Убрать]")),
            (
                Modified,
                if self.only_modified {
                    l.tr("[F7 * Modified]", "[F7 * Изменённые]")
                } else {
                    l.tr("[F7 Modified]", "[F7 Изменённые]")
                },
            ),
            (ResetAll, l.tr("[F9 Reset all]", "[F9 Сброс всё]")),
        ] {
            let len = label.chars().count() as u16;
            if x + len > area.right() {
                y += 1;
                x = area.x;
            }
            if y >= area.bottom() || len > area.width {
                break;
            }
            self.buttons.push((Rect::new(x, y, len, 1), cmd));
            buf.set_string(
                x,
                y,
                label,
                if cmd == Modified && self.only_modified {
                    t.selection()
                } else {
                    t.accent()
                },
            );
            x += len + 1;
        }
        y + 1
    }
    pub(super) fn draw_dialog(&self, area: Rect, buf: &mut Buffer, t: &Theme, l: UiLang) {
        let Some(dialog) = &self.dialog else { return };
        let ascii = t.tier().uses_ascii_frames();
        let title = match dialog {
            EditDialog::ConfirmReset => l.tr(" Reset all shortcuts? ", " Сбросить все сочетания? "),
            EditDialog::Refusal(_) => l.tr(" Cannot change ", " Нельзя изменить "),
            EditDialog::Capture {
                preview: Some(p), ..
            } if p.blocked => l.tr(" Cannot change ", " Нельзя изменить "),
            EditDialog::Capture {
                preview: Some(p), ..
            } if !p.messages.is_empty() => l.tr(" Shortcut in use ", " Сочетание занято "),
            _ => l.tr(" Assign key ", " Назначить клавишу "),
        };
        // Geometry depends only on the host, never on the captured chord.
        let w = area.width.saturating_sub(2).min(72);
        let h = area.height.min(11);
        if w < 6 || h < 5 {
            return;
        }
        let frame = Rect::new(
            area.x + (area.width - w) / 2,
            area.y + (area.height - h) / 2,
            w,
            h,
        );
        render::paint_frame(frame, buf, t);
        buf.set_stringn(frame.x + 2, frame.y, title, usize::from(w - 4), t.accent());
        let area = Rect::new(frame.x + 2, frame.y + 1, w - 4, h - 2);
        let mut lines = Vec::new();
        let mut push = |s: &str, style: Style| {
            let text = if ascii {
                s.replace(" · ", " | ").replace(" — ", " - ")
            } else {
                s.to_owned()
            };
            let mut line = String::new();
            for word in text.split_whitespace() {
                if !line.is_empty()
                    && line.chars().count() + 1 + word.chars().count() > area.width as usize
                {
                    lines.push((std::mem::take(&mut line), style));
                }
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(word);
            }
            lines.push((line, style));
        };
        let cancel = l.tr("Esc Cancel", "Esc Отмена");
        match dialog {
            EditDialog::ConfirmReset => {
                push(
                    l.tr(
                        "Reset all shortcuts to defaults?",
                        "Сбросить все сочетания к стандартным?",
                    ),
                    t.accent(),
                );
                push(
                    l.tr(
                        "Enter Confirm · Esc Cancel",
                        "Enter Подтвердить · Esc Отмена",
                    ),
                    t.selection(),
                );
            }
            EditDialog::Refusal(msg) => {
                if let Some(e) = self.selected() {
                    push(&e.name, t.panel());
                }
                push(&format!("! {msg}"), t.accent());
                push(l.tr("Esc Close", "Esc Закрыть"), t.selection());
            }
            EditDialog::Capture { replace, preview } => {
                let Some(e) = self.selected() else { return };
                push(&format!("{} ({})", e.name, e.scope), t.accent());
                let current = if e.keys.is_empty() {
                    l.tr("Unbound", "Не назначено")
                } else {
                    &e.keys
                };
                push(
                    &format!("{}: {current}", l.tr("Current", "Сейчас")),
                    t.panel(),
                );
                let mode = if *replace {
                    l.tr("Replace", "Заменить")
                } else {
                    l.tr("Add", "Добавить")
                };
                let keys = preview
                    .as_ref()
                    .map(|p| p.key.to_string())
                    .unwrap_or_else(|| "_".into());
                push(
                    &format!(
                        "{mode} · {}: {keys}",
                        l.tr("Press new keys", "Нажмите новое сочетание")
                    ),
                    t.selection(),
                );
                push(
                    l.tr(
                        "Saves immediately (no Ctrl+S)",
                        "Сохраняется сразу (без Ctrl+S)",
                    ),
                    t.dim(),
                );
                if let Some(p) = preview {
                    if p.unreliable {
                        push(
                            l.tr(
                                "! Terminal may not send this combination separately",
                                "! Терминал может не различать это сочетание",
                            ),
                            t.accent(),
                        );
                        push(
                            l.tr("[P: Terminal Key Probe]", "[P: Проверка клавиш терминала]"),
                            t.accent(),
                        );
                    }
                    for msg in &p.messages {
                        push(msg, t.accent());
                    }
                }
                let save = match preview {
                    Some(p) if p.blocked => l.tr("Save disabled", "Сохранение недоступно"),
                    Some(p) if p.steal && p.leaves_unbound => l.tr(
                        "Enter Reassign (old action will be left unbound)",
                        "Enter Переназначить (старое действие останется без клавиши)",
                    ),
                    Some(p) if p.steal => l.tr(
                        "Enter Reassign (removes this key from old action)",
                        "Enter Переназначить (убрать сочетание у прежнего действия)",
                    ),
                    _ => l.tr("Enter Save", "Enter Сохранить"),
                };
                push(&format!("{save} · {cancel}"), t.selection());
            }
        }
        let h = area.height as usize;
        if lines.len() > h {
            let last = lines.split_off(lines.len() - 2);
            lines.truncate(h - 3);
            lines.push(("...".into(), t.dim()));
            lines.extend(last);
        }
        let start = area.y + (area.height - lines.len() as u16) / 2;
        for (i, (text, style)) in lines.iter().enumerate() {
            buf.set_stringn(area.x, start + i as u16, text, area.width as usize, *style);
        }
    }
}
