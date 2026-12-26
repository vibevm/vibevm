#![deny(unsafe_code)]
use super::{
    edit::{Command, EditDialog},
    *,
};
use crate::commands::tree::tui::ui::{Window, system::style::SystemStyle};
use ratatui_core::{style::Style, text::Line};

impl ShortcutsView {
    pub(super) fn toolbar(&mut self, area: Rect, buf: &mut Buffer, t: &Theme, l: UiLang) -> u16 {
        use Command::*;
        let ink = SystemStyle(t);
        let mut x = area.x;
        let labels = [
            (Replace, l.tr("[F4 Edit]", "[F4 Правка]")),
            (Reset, l.tr("[F5 Reset]", "[F5 Сбросить]")),
            (Add, l.tr("[F6 Add]", "[F6 Добавить]")),
            (Unbind, l.tr("[F8 Remove]", "[F8 Убрать]")),
            (
                Modified,
                if self.only_modified {
                    if t.tier().uses_ascii_frames() {
                        l.tr("[F7 x Modified]", "[F7 x Изменённые]")
                    } else {
                        l.tr("[F7 ✓ Modified]", "[F7 ✓ Изменённые]")
                    }
                } else {
                    l.tr("[F7 Modified]", "[F7 Изменённые]")
                },
            ),
            (ResetAll, l.tr("[F9 Reset all]", "[F9 Сбросить все]")),
        ];
        let total = labels
            .iter()
            .map(|(_, label)| label.chars().count() + 1)
            .sum::<usize>()
            - 1;
        let rows = if total > usize::from(area.width) {
            2
        } else {
            1
        };
        let mut y = area.bottom() - rows;
        for (cmd, label) in labels {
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
                    ink.subtle()
                } else {
                    ink.heading()
                },
            );
            x += len + 1;
        }
        rows
    }
    pub(super) fn draw_dialog(&self, area: Rect, buf: &mut Buffer, t: &Theme, l: UiLang) {
        let Some(dialog) = &self.dialog else { return };
        let ascii = t.tier().uses_ascii_frames();
        let title = match dialog {
            EditDialog::ConfirmReset(msg, state) => {
                use crate::commands::tree::tui::{
                    theme::Role,
                    ui::{DangerModal, DangerRow, danger_modal_rich::ConfirmTone},
                };
                let rows: Vec<_> = self
                    .entries
                    .iter()
                    .filter(|e| e.modified)
                    .map(|e| DangerRow {
                        glyph: String::new(),
                        glyph_role: Role::Muted,
                        name: e.name.clone(),
                        detail: String::new(),
                        status: format!(
                            "{} → {}",
                            if e.keys.is_empty() { "—" } else { &e.keys },
                            if e.defaults.is_empty() {
                                "—"
                            } else {
                                &e.defaults
                            }
                        ),
                        status_role: Role::Gold,
                    })
                    .collect();
                let header = format!(
                    "{} · {}                 {}",
                    l.tr("Changed by you", "Изменено вами"),
                    rows.len(),
                    l.tr("will become", "станет")
                );
                let note = l.tr(
                    "Write layer: L1 (user). L2–L3 are unaffected.",
                    "Слой записи: L1 (пользователь). Слои L2–L3 не меняются.",
                );
                return DangerModal::new(
                    l.tr(
                        "Your bindings will be replaced by defaults.",
                        "Ваши назначения пропадут, вернутся клавиши по умолчанию.",
                    ),
                    vec![
                        l.tr(
                            "Saved immediately — undo manually only.",
                            "Сохраняется сразу — отменить можно только вручную.",
                        )
                        .into(),
                    ],
                    "",
                    l,
                )
                .with_tone(ConfirmTone::Danger)
                .with_title(l.tr("Reset all shortcuts?", "Сбросить все сочетания клавиш?"))
                .with_affected(header, rows, None)
                .with_unaffected(vec![
                    (String::new(), Role::Muted, note.into()),
                    (String::new(), Role::Muted, msg.clone()),
                ])
                .with_buttons(l.tr("Cancel", "Отмена"), l.tr("Reset all", "Сбросить все"))
                .with_max_width(66)
                .render(area, buf, t, state);
            }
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
        let ink = SystemStyle(t);
        Window::paint_popup(
            area,
            buf,
            Line::styled(title, ink.modal_title(false)),
            frame,
            ink.modal_border(false),
            t,
            true,
        );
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
            EditDialog::ConfirmReset(..) => return,
            EditDialog::Refusal(msg) => {
                if let Some(e) = self.selected() {
                    push(&e.name, ink.text());
                }
                push(&format!("! {msg}"), ink.heading());
                push(l.tr("Esc Close", "Esc Закрыть"), ink.subtle());
            }
            EditDialog::Capture { replace, preview } => {
                let Some(e) = self.selected() else { return };
                push(&format!("{} ({})", e.name, e.scope), ink.heading());
                let current = if e.keys.is_empty() {
                    l.tr("Unbound", "Не назначено")
                } else {
                    &e.keys
                };
                push(
                    &format!("{}: {current}", l.tr("Current", "Сейчас")),
                    ink.text(),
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
                    ink.subtle(),
                );
                push(
                    l.tr(
                        "Saves immediately (no Ctrl+S)",
                        "Сохраняется сразу (без Ctrl+S)",
                    ),
                    ink.muted(),
                );
                if let Some(p) = preview {
                    if p.unreliable {
                        push(
                            l.tr(
                                "! Terminal may not send this combination separately",
                                "! Терминал может не различать это сочетание",
                            ),
                            ink.heading(),
                        );
                        push(
                            l.tr("[P: Terminal Key Probe]", "[P: Проверка клавиш терминала]"),
                            ink.heading(),
                        );
                    }
                    for msg in &p.messages {
                        push(msg, ink.heading());
                    }
                }
                let save = match preview {
                    Some(p) if p.blocked => l.tr("Save disabled", "Сохранение недоступно"),
                    Some(p) if p.steal && p.leaves_unbound => l.tr(
                        "Enter Reassign (old action will be left unbound)",
                        "Enter Переназначить (старое действие останется без клавиши)",
                    ),
                    Some(p) if p.steal => l.tr("Enter Reassign", "Enter Переназначить"),
                    _ => l.tr("Enter Save", "Enter Сохранить"),
                };
                push(&format!("{save} · {cancel}"), ink.subtle());
            }
        }
        let h = area.height as usize;
        if lines.len() > h {
            let last = lines.split_off(lines.len() - 2);
            lines.truncate(h - 3);
            lines.push(("...".into(), ink.muted()));
            lines.extend(last);
        }
        let start = area.y + (area.height - lines.len() as u16) / 2;
        for (i, (text, style)) in lines.iter().enumerate() {
            buf.set_stringn(area.x, start + i as u16, text, area.width as usize, *style);
        }
    }
}
