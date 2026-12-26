#![deny(unsafe_code)]
use super::{super::settings::git::label, Form};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::hit_map::{HitMap, HitTarget},
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

fn fit(text: &str, width: usize) -> String {
    let clean = text.replace(char::is_control, " ");
    if clean.width() <= width {
        return clean;
    }
    let mut out = String::new();
    for c in clean.graphemes(true) {
        if out.width() + c.width() + 1 > width {
            break;
        }
        out.push_str(c);
    }
    if width > 0 {
        out.push('…');
    }
    out
}
struct Row {
    text: String,
    index: usize,
    option: Option<usize>,
}
fn rows(form: &Form, l: UiLang, width: usize) -> Vec<Row> {
    let g = form.git.as_ref().unwrap();
    let mut rows = vec![];
    let mut push = |index, option, text: String| {
        rows.push(Row {
            index,
            option,
            text: fit(&text, width.min(76)),
        })
    };
    if let Some(e) = &g.error {
        push(0, None, format!("Git: {e}"));
        return rows;
    }
    for (i, f) in form.fields.iter().enumerate() {
        let prefix = if i == form.focus { "> " } else { "  " };
        push(i, None, format!("{prefix}{}", label(i, l)));
        let v = f.control.current_value();
        if i == 0 {
            for (j, name) in [
                l.tr("Git staging", "Через индекс git"),
                l.tr("Changelists", "Через списки изменений"),
            ]
            .into_iter()
            .enumerate()
            {
                let selected = (v.as_str() == Some("staging")) == (j == 0);
                push(
                    i,
                    Some(j),
                    format!("  ({}) {name}", if selected { "*" } else { " " }),
                );
            }
            let repo = g.repo_name();
            let origin = if g.repository {
                format!(
                    "{}: {}",
                    l.tr("Repository", "В репозитории"),
                    repo.as_deref().unwrap_or("")
                )
            } else {
                l.tr("User", "У вас").to_owned()
            };
            push(i, None, format!("  {origin}"));
            if g.override_active {
                push(
                    i,
                    None,
                    if form.provenance_open {
                        l.tr(
                            "  x: inherit user mode",
                            "  x: наследовать режим пользователя",
                        )
                    } else {
                        l.tr(
                            "  F6, x: inherit user mode",
                            "  F6, x: наследовать режим пользователя",
                        )
                    }
                    .into(),
                );
            } else if repo.is_some() {
                push(
                    i,
                    None,
                    l.tr(
                        "  Ctrl+L: User / Repository",
                        "  Ctrl+L: У вас / В репозитории",
                    )
                    .into(),
                );
            }
        } else if let Some(b) = v.as_bool() {
            let action = match i {
                1 => l.tr("commit hunk immediately", "сразу коммитит кусок"),
                3 => l.tr("run hooks", "запускать"),
                4 => l.tr(
                    "delete when inactive",
                    "удалять, когда перестаёт быть активным",
                ),
                _ => l.tr("enabled", "включено"),
            };
            let storage = l.tr("stored: user", "хранится: у вас");
            let check = format!("  [{}] {action}", if b { "x" } else { " " });
            let gap = width
                .min(76)
                .saturating_sub(check.width() + storage.width());
            if gap >= 2 {
                push(i, Some(0), format!("{check}{}{storage}", " ".repeat(gap)));
            } else {
                for line in crate::commands::tree::tui::ui::system::wrap::wrap_text(
                    &check,
                    width.min(76).max(1),
                ) {
                    push(i, Some(0), line);
                }
                push(i, None, format!("      {storage}"));
            }
        } else if i >= 5 {
            push(
                i,
                None,
                format!(
                    "  < {} >  {}",
                    v.as_str().unwrap_or_default(),
                    l.tr("stored: user", "хранится: у вас")
                ),
            );
        } else {
            push(
                i,
                None,
                format!(
                    "  {}: {}",
                    l.tr("User", "У вас"),
                    v.as_str().unwrap_or_default()
                ),
            );
        }
    }
    rows
}
pub(super) fn draw(
    area: Rect,
    buf: &mut Buffer,
    form: &Form,
    theme: &Theme,
    l: UiLang,
    hits: &mut HitMap,
) {
    let width = area.width.min(76);
    let rows = rows(form, l, width.into());
    let height = usize::from(area.height.saturating_sub(1));
    let end = rows
        .iter()
        .rposition(|r| r.index == form.focus)
        .map_or(0, |i| i + 1);
    let start = end.saturating_sub(height);
    for (n, row) in rows.iter().skip(start).take(height).enumerate() {
        let y = area.y + n as u16;
        let style = if row.index == form.focus {
            theme.title()
        } else {
            theme.text()
        };
        buf.set_string(area.x, y, &row.text, style);
        hits.push(
            Rect::new(area.x, y, width, 1),
            HitTarget::Field {
                index: row.index,
                option: row.option,
            },
        );
    }
    let footer = format!(
        "{}Ctrl+S: {}",
        if form.is_modified() { "* " } else { "" },
        l.tr("Save", "Сохранить")
    );
    buf.set_string(
        area.x,
        area.bottom() - 1,
        fit(&footer, width.into()),
        theme.dim(),
    );
}
