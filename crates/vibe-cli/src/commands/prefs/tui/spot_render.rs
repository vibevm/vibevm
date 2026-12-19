#![deny(unsafe_code)]
//! Pure, bilingual Spot inventory rendering; all data is loaded before drawing.
use super::spot_pages::{SpotInventoryView, visible};
use crate::commands::tree::tui::ui::hit_map::{HitMap, HitTarget};
use crate::commands::tree::tui::ui::system::panel::Panel;
use crate::commands::tree::tui::ui::system::style::SystemStyle;
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::theme::{Role, Theme},
};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::Modifier,
    text::{Line, Span},
    widgets::Widget,
};
use ratatui_widgets::paragraph::Paragraph;

pub(super) fn human_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

/// `page_id` preserves the CTA destination even when inventory loading failed.
#[cfg(test)]
fn render(
    view: &SpotInventoryView,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    page_id: &str,
) {
    render_with_hits(
        view,
        area,
        buf,
        theme,
        lang,
        page_id,
        &mut HitMap::default(),
    );
}
pub(crate) fn render_with_hits(
    view: &SpotInventoryView,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    page_id: &str,
    hits: &mut HitMap,
) {
    if area.is_empty() {
        return;
    }
    buf.set_style(area, theme.panel());
    let summary = summary(view, lang);
    Paragraph::new(Line::styled(summary, theme.title()))
        .render(Rect::new(area.x, area.y, area.width, 1), buf);
    // Reserve the action before laying out cards, so it remains visible on short screens.
    let action_height = area.height.saturating_sub(1).min(3);
    let content = Rect::new(
        area.x,
        area.y.saturating_add(1),
        area.width,
        area.height.saturating_sub(1 + action_height),
    );
    let mut y = content.y;
    let mut hidden = 0;
    match view {
        SpotInventoryView::Accounts(accounts) => {
            for a in accounts {
                let lines = vec![
                    Line::from(vec![
                        Span::styled(visible(&a.alias), theme.title()),
                        Span::styled(
                            if a.is_default {
                                lang.tr("  ★ Default", "  ★ По умолчанию")
                            } else {
                                ""
                            },
                            SystemStyle(theme).heading(),
                        ),
                    ]),
                    Line::styled(visible(&a.display_name), theme.text()),
                    Line::from(vec![
                        Span::styled(
                            if a.session_present {
                                lang.tr("● Active (local)", "● Активен (локально)")
                            } else {
                                lang.tr("○ Missing", "○ Отсутствует")
                            },
                            if a.session_present {
                                theme.text().fg(theme.color(Role::Foam))
                            } else {
                                theme.warning()
                            },
                        ),
                        Span::styled(
                            format!(
                                "  ·  {} {}",
                                human_size(a.cache_bytes),
                                lang.tr("cache", "кэш")
                            ),
                            theme.dim(),
                        ),
                    ]),
                ];
                if !card(lines, &mut y, content, buf, theme) {
                    hidden += 1;
                }
            }
        }
        SpotInventoryView::Repos(repos) => {
            for r in repos {
                let lines = vec![
                    Line::from(vec![
                        Span::styled(
                            if r.enabled {
                                lang.tr("● Enabled  ", "● Включён  ")
                            } else {
                                lang.tr("○ Disabled  ", "○ Отключён  ")
                            },
                            if r.enabled {
                                theme.text().fg(theme.color(Role::Foam))
                            } else {
                                theme.dim()
                            },
                        ),
                        Span::styled(visible(&r.name), theme.title()),
                        Span::styled(
                            format!("  [{}]", visible(r.mode)),
                            SystemStyle(theme).heading(),
                        ),
                    ]),
                    Line::styled(
                        format!(
                            "{}: {}  ·  {}: {}",
                            lang.tr("Account", "Учётная запись"),
                            match r.account.as_str() {
                                "default" => lang.tr("default", "по умолчанию").into(),
                                "unavailable" => lang.tr("unavailable", "недоступна").into(),
                                value => visible(value),
                            },
                            lang.tr("History depth", "Глубина истории"),
                            r.depth,
                        ),
                        theme.text(),
                    ),
                    Line::styled(
                        format!(
                            "{}: {}",
                            lang.tr("Repo ID", "ID репозитория"),
                            visible(&r.repo_id)
                        ),
                        theme.dim(),
                    ),
                ];
                if !card(lines, &mut y, content, buf, theme) {
                    hidden += 1;
                }
            }
        }
        SpotInventoryView::Packs(repos) => {
            for r in repos {
                let mut lines = vec![Line::from(vec![
                    Span::styled(visible(&r.name), theme.title()),
                    Span::styled(
                        r.generation.map_or_else(
                            || format!("  [{}]", lang.tr("No cached META", "Нет META в кэше")),
                            |n| format!("  [META #{n}]"),
                        ),
                        SystemStyle(theme).heading(),
                    ),
                    Span::styled(
                        format!(
                            "  [{} {}]",
                            r.cached_versions,
                            lang.tr("versions", "версий")
                        ),
                        theme.dim(),
                    ),
                ])];
                for coordinate in &r.preview {
                    lines.push(Line::styled(visible(coordinate), theme.text()));
                }
                if !card(lines, &mut y, content, buf, theme) {
                    hidden += 1;
                }
            }
        }
        SpotInventoryView::Error(_) => {
            card(
                vec![
                    Line::styled(
                        lang.tr("Local inventory unavailable", "Локальные данные недоступны"),
                        theme.warning(),
                    ),
                    Line::styled(
                        lang.tr(
                            "Open the manager to inspect local configuration.",
                            "Откройте управление для проверки локальных настроек.",
                        ),
                        theme.dim(),
                    ),
                ],
                &mut y,
                content,
                buf,
                theme,
            );
        }
    }
    let empty = match view {
        SpotInventoryView::Accounts(v) => v.is_empty(),
        SpotInventoryView::Repos(v) => v.is_empty(),
        SpotInventoryView::Packs(v) => v.is_empty(),
        SpotInventoryView::Error(_) => false,
    };
    if empty {
        card(
            vec![
                Line::styled(
                    lang.tr("Nothing configured yet", "Пока ничего не настроено"),
                    theme.title(),
                ),
                Line::styled(
                    lang.tr(
                        "Open the manager below to get started.",
                        "Откройте управление кнопкой ниже.",
                    ),
                    theme.dim(),
                ),
            ],
            &mut y,
            content,
            buf,
            theme,
        );
    }
    if hidden > 0 && content.height > 0 {
        Paragraph::new(Line::styled(
            format!(
                "+{hidden} · {}",
                lang.tr(
                    "open the browser to see all",
                    "откройте браузер для просмотра всех"
                )
            ),
            theme.dim(),
        ))
        .render(
            Rect::new(
                content.x,
                content.bottom().saturating_sub(1),
                content.width,
                1,
            ),
            buf,
        );
    }
    if action_height > 0 {
        let action = Rect::new(
            area.x,
            area.bottom() - action_height,
            area.width,
            action_height,
        );
        let label = if page_id.ends_with(".accounts") {
            lang.tr(
                "[Enter] Open Telegram Manager ([5])",
                "[Enter] Открыть управление Telegram ([5])",
            )
        } else {
            lang.tr(
                "[Enter] Open Repositories Browser ([4])",
                "[Enter] Открыть браузер репозиториев ([4])",
            )
        };
        let inner = if action_height >= 3 {
            Panel::paint(action, "", false, theme, buf)
        } else {
            action
        };
        Paragraph::new(label)
            .style(theme.text().add_modifier(Modifier::BOLD))
            .render(inner, buf);
        hits.push(action, HitTarget::SettingsAction(2));
    }
}

fn card(lines: Vec<Line<'_>>, y: &mut u16, area: Rect, buf: &mut Buffer, theme: &Theme) -> bool {
    let height = lines.len() as u16 + 2;
    if y.saturating_add(height) > area.bottom() || area.width < 3 {
        return false;
    }
    let inner = Panel::paint(
        Rect::new(area.x, *y, area.width, height),
        "",
        false,
        theme,
        buf,
    );
    Paragraph::new(lines)
        .style(theme.panel())
        .render(inner, buf);
    *y = y.saturating_add(height);
    true
}

fn summary(view: &SpotInventoryView, lang: UiLang) -> String {
    match view {
        SpotInventoryView::Accounts(v) => format!(
            "{} {} · {} {} · {} {}",
            v.len(),
            lang.tr("accounts", "учётных записей"),
            v.iter().filter(|a| a.is_default).count(),
            lang.tr("default", "по умолчанию"),
            human_size(
                v.iter()
                    .fold(0u64, |sum, a| sum.saturating_add(a.cache_bytes))
            ),
            lang.tr("cache", "кэш"),
        ),
        SpotInventoryView::Repos(v) => format!(
            "{} {} · {} {}",
            v.len(),
            lang.tr("repos", "репозиториев"),
            v.iter().filter(|r| r.enabled).count(),
            lang.tr("enabled", "включено")
        ),
        SpotInventoryView::Packs(v) => format!(
            "{} {} {} {} {}",
            v.iter()
                .fold(0usize, |n, r| n.saturating_add(r.cached_versions)),
            lang.tr("cached packs", "пакетов в кэше"),
            lang.tr("across", "из"),
            v.len(),
            lang.tr("repos", "репозиториев")
        ),
        SpotInventoryView::Error(_) => lang.tr("Offline inventory", "Локальные данные").into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tree::tui::theme::{PaletteName, Tier};

    #[test]
    fn sizes_are_human_readable() {
        assert_eq!(human_size(42), "42 B");
        assert_eq!(human_size(12700), "12.4 KiB");
        assert_eq!(human_size(2 * 1024 * 1024), "2.0 MiB");
    }

    #[test]
    fn empty_state_and_action_are_bilingual_and_painted() {
        for (lang, label) in [
            (UiLang::En, "Open Telegram Manager"),
            (UiLang::Ru, "Открыть управление Telegram"),
        ] {
            let theme = Theme::new(PaletteName::Latte, Tier::T3);
            let area = Rect::new(0, 0, 90, 12);
            let mut buf = Buffer::empty(area);
            render(
                &SpotInventoryView::Accounts(vec![]),
                area,
                &mut buf,
                &theme,
                lang,
                "vibe.prefs.spot.accounts",
            );
            let text = buf.content.iter().map(|c| c.symbol()).collect::<String>();
            assert!(text.contains(label), "{text}");
            assert_eq!(buf[(89, 7)].bg, theme.color(Role::Base));
        }
    }

    #[test]
    fn renderer_redacts_synthetic_untrusted_data() {
        let theme = Theme::new(PaletteName::RosePine, Tier::T3);
        let area = Rect::new(0, 0, 110, 14);
        let mut buf = Buffer::empty(area);
        let view = SpotInventoryView::Packs(vec![super::super::spot_pages::PackSummaryCard {
            name: "https://t.me/+private".into(),
            generation: Some(4),
            cached_versions: 1,
            preview: vec!["group/name@1.0".into(), "secret=private".into()],
        }]);
        render(
            &view,
            area,
            &mut buf,
            &theme,
            UiLang::En,
            "vibe.prefs.spot.packages",
        );
        let text = buf.content.iter().map(|c| c.symbol()).collect::<String>();
        assert!(text.contains("META #4"));
        assert!(text.contains("group/name@1.0"));
        assert!(!text.contains("private"));
        assert!(!text.contains("secret="));
        assert!(text.contains("Open Repositories Browser"));
    }
}
