#![deny(unsafe_code)]
//! Live task and masked Write-Gate overlays; never render captured command output here.
use super::task_runner::progress::clean;
use super::{contrib::widgets::*, task_runner::TaskRunner};
use crate::commands::tree::tui::ui::system::form::FormField;
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::system::{activity::BackgroundActivity, modal::*, screen_frame::StatusKind},
    },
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
        let pin = gate.masked_pin();
        let enabled = !gate.pin_required || !pin.is_empty();
        let description = rows.join("\n");
        let mut blocks = vec![ModalBlock::Paragraph(&description)];
        let note;
        if gate.pin_required {
            blocks.push(ModalBlock::Fields(vec![FormField {
                placeholder: lang.tr("Required", "Обязателен"),
                ..field("PIN", &pin, true)
            }]));
        } else if runner.remote_ssh {
            note = format!(
                "SSH: {} {}",
                lang.tr("configure a Write-PIN in", "настройте PIN записи в"),
                super::Screen::Network.numbered(lang)
            );
            blocks.push(ModalBlock::Note(&note));
        }
        let mut hint_entries = vec![
            hint("Tab", lang.tr("Switch", "Сменить")),
            hint("Esc", lang.tr("Deny", "Отказать")),
        ];
        if enabled {
            hint_entries.insert(0, hint("Enter", lang.tr("Choose", "Выбрать")));
        }
        let spec = ModalSpec {
            kind: if danger {
                ModalKind::Danger
            } else {
                ModalKind::Confirm
            },
            title: lang.tr("Telegram write approval", "Разрешение записи в Telegram"),
            blocks,
            buttons: vec![
                button(lang.tr("No", "Нет")),
                ModalButton {
                    label: lang.tr("Yes, approve", "Да, разрешить"),
                    destructive: danger,
                    enabled,
                },
            ],
            focused_button: usize::from(gate.approve),
            max_width: 84,
            max_height: 26,
            hint_entries,
        };
        let layout = Modal::paint(area, &spec, theme, buf);
        if let Some(hits) = hits {
            for i in 0..2 {
                if let Some(rect) = control(&layout, &spec, i, theme) {
                    let width = Line::raw(spec.buttons[i].label).width() as u16;
                    hits.push(
                        Rect::new(rect.right() - 2 - width, rect.y, width, 1),
                        crate::commands::tree::tui::ui::hit_map::HitTarget::WriteGate {
                            prompt: gate.id,
                            approve: i == 1,
                        },
                    );
                }
            }
        }
        return;
    }
    let frame = (runner.started.elapsed().as_millis() / 100 % 4) as usize;
    // ASCII is readable on every terminal tier, including T0.
    let spinner = ['|', '/', '-', '\\'][frame];
    let title = clean(&runner.title);
    let mut rows = vec![format!("{spinner} {title}"), clean(&runner.progress.label)];
    if let Some((done, total)) = runner.progress.transfer {
        rows.push(transfer(done, total));
    }
    if let Some(seconds) = runner.progress.flood_seconds() {
        rows.push(format!(
            "{} {seconds} {}…",
            lang.tr(
                "Telegram rate limit: waiting",
                "Ограничение Telegram: ожидание"
            ),
            lang.tr("s", "с")
        ));
    }
    let progress = rows.join("\n");
    let spec = ModalSpec {
        kind: ModalKind::Message,
        title: lang.tr("Background task", "Фоновая задача"),
        blocks: vec![ModalBlock::Paragraph(&progress)],
        buttons: vec![],
        focused_button: 0,
        max_width: 76,
        max_height: 16,
        hint_entries: vec![],
    };
    Modal::paint(area, &spec, theme, buf);
    if !area.is_empty() {
        BackgroundActivity {
            verb: lang.tr("Running", "Выполняется"),
            target: &title,
            detail: &rows[1],
            kind: StatusKind::Progress,
        }
        .paint(
            Rect {
                y: area.bottom() - 1,
                height: 1,
                ..area
            },
            "",
            "",
            theme,
            buf,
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
