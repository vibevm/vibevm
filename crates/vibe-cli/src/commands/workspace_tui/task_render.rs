//! Live task and masked Write-Gate overlays; never render captured command output here.
use super::task_runner::TaskRunner;
use super::task_runner::progress::clean;
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{theme::Theme, ui::Window},
};
use ratatui_core::{buffer::Buffer, layout::Rect, text::Line};

pub(super) fn render_with_hits(
    area: Rect,
    buf: &mut Buffer,
    runner: &TaskRunner,
    theme: &Theme,
    lang: UiLang,
    hits: &mut crate::commands::tree::tui::ui::hit_map::HitMap,
) {
    hits.block(area);
    render_impl(area, buf, runner, theme, lang, Some(hits));
}

fn render_impl(
    area: Rect,
    buf: &mut Buffer,
    runner: &TaskRunner,
    theme: &Theme,
    lang: UiLang,
    hits: Option<&mut crate::commands::tree::tui::ui::hit_map::HitMap>,
) {
    if let Some(gate) = &runner.gate {
        if area.width < 8 || area.height < 6 {
            return;
        }
        let danger = gate.summary.kind.destructive();
        let title = if danger {
            let warn = if theme.tier().uses_ascii_frames() {
                "!"
            } else {
                "⚠"
            };
            format!(
                " {warn} {}",
                lang.tr(
                    "DANGER ZONE · TELEGRAM WRITE-GATE ",
                    "ОПАСНО · TELEGRAM WRITE-GATE ",
                )
            )
        } else {
            " 🛡 TELEGRAM WRITE-GATE ".into()
        };
        let width = area.width.min(84);
        let height = area.height.min(16);
        let inner = Window::centered_with(
            area,
            buf,
            Line::styled(
                title,
                if danger {
                    theme.danger_badge()
                } else {
                    theme.title()
                },
            ),
            width,
            height,
            if danger {
                theme.danger_border()
            } else {
                theme.border()
            },
            theme,
        );
        if inner.is_empty() {
            return;
        }
        // Never allow account ids or any untrusted metadata to bypass the common redactor.
        let mut summary = gate.summary.clone();
        summary.account_id = None;
        summary.account_alias = summary.account_alias.as_deref().map(clean);
        summary.peer_label = clean(&summary.peer_label);
        summary.detail = clean(&summary.detail);
        summary.detail_ru = summary.detail_ru.as_deref().map(clean);
        let description = crate::commands::tg_daemon_confirm::describe_in(&summary, lang);
        let mut rows: Vec<String> = description.lines().map(clean).collect();
        rows.push(
            lang.tr("In-band TUI challenge", "Подтверждение внутри TUI")
                .into(),
        );
        if gate.pin_required {
            rows.push(
                lang.tr(
                    "🔒 Daemon-verified Write-PIN",
                    "🔒 PIN записи проверяет демон",
                )
                .into(),
            );
        } else if runner.remote_ssh {
            rows.push(
                lang.tr(
                    "SSH: configure a Write-PIN in [5] Network",
                    "SSH: настройте PIN записи в [5] Сеть",
                )
                .into(),
            );
        }
        if gate.pin_required {
            rows.push(format!("PIN: {}", gate.masked_pin()));
        }
        let action_row = rows.len();
        rows.push(if gate.approve {
            lang.tr("  No     [Yes, approve]", "  Нет     [Да, разрешить]")
                .into()
        } else {
            lang.tr("[No]      Yes, approve", "[Нет]      Да, разрешить")
                .into()
        });
        rows.push(
            lang.tr(
                "Tab/←/→: select · Enter: submit · Esc: deny",
                "Tab/←/→: выбор · Enter: подтвердить · Esc: отказ",
            )
            .into(),
        );
        let action_width = Line::raw(rows[action_row].as_str()).width() as u16;
        let action_offset = inner.width.saturating_sub(action_width) / 2;
        for (row, text) in rows.iter().take(inner.height as usize).enumerate() {
            let offset = if row == action_row { action_offset } else { 0 };
            buf.set_stringn(
                inner.x + offset,
                inner.y + row as u16,
                text,
                (inner.width - offset) as usize,
                if row == 0 && summary.kind.destructive() {
                    theme.danger()
                } else {
                    theme.text()
                },
            );
        }
        if let Some(hits) = hits
            && action_row < usize::from(inner.height)
        {
            use crate::commands::tree::tui::ui::hit_map::HitTarget;
            let text = &rows[action_row];
            // Include the complete visible label only, never padding or a clipped action.
            for (label, approve) in [
                (lang.tr("No", "Нет"), false),
                (lang.tr("Yes, approve", "Да, разрешить"), true),
            ] {
                if let Some(byte) = text.find(label) {
                    let x = action_offset + Line::raw(&text[..byte]).width() as u16;
                    let width = Line::raw(label).width() as u16;
                    if x.saturating_add(width) <= inner.width {
                        hits.push(
                            Rect::new(inner.x + x, inner.y + action_row as u16, width, 1),
                            HitTarget::WriteGate {
                                prompt: gate.id,
                                approve,
                            },
                        );
                    }
                }
            }
        }
        return;
    }
    let inner = Window::centered(
        area,
        buf,
        Line::styled(
            lang.tr(" Background task ", " Фоновая задача "),
            theme.title(),
        ),
        area.width.min(76),
        area.height.min(9),
        theme,
    );
    if inner.width == 0 || inner.height == 0 {
        return;
    }
    let frame = (runner.started.elapsed().as_millis() / 100 % 4) as usize;
    // ASCII is readable on every terminal tier, including T0.
    let spinner = ['|', '/', '-', '\\'][frame];
    let title = &runner.title;
    let mut rows = vec![format!("{spinner} {title}"), clean(&runner.progress.label)];
    if let Some((done, total)) = runner.progress.transfer {
        rows.push(transfer(done, total));
    }
    if let Some(seconds) = runner.progress.flood_seconds() {
        rows.push(format!(
            "{} {seconds}s…",
            lang.tr(
                "Telegram rate limit: waiting",
                "Ограничение Telegram: ожидание"
            )
        ));
    }
    for (row, text) in rows.iter().take(inner.height as usize).enumerate() {
        buf.set_stringn(
            inner.x,
            inner.y + row as u16,
            text,
            inner.width as usize,
            theme.text(),
        );
    }
}

fn transfer(done: u64, total: Option<u64>) -> String {
    let Some(total) = total.filter(|total| *total > 0) else {
        return format!("{:.1} MiB", done as f64 / 1048576.0);
    };
    let percent = (u128::from(done.min(total)) * 100 / u128::from(total)) as usize;
    let bars = percent / 10;
    format!(
        "[{}{}] {percent}% ({:.1} / {:.1} MiB)",
        "#".repeat(bars),
        "-".repeat(10 - bars),
        done as f64 / 1048576.0,
        total as f64 / 1048576.0
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn byte_bars_are_bounded_and_handle_unknown_totals() {
        assert!(transfer(u64::MAX, Some(1)).contains("100%"));
        assert!(transfer(5, Some(10)).contains("50%"));
        assert!(!transfer(5, Some(0)).contains('%'));
        assert!(!transfer(5, None).contains('%'));
    }
}
