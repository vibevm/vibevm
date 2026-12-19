#![deny(unsafe_code)]
//! Pure rendering; snapshots contain no filesystem handles, transports or credentials.
use super::super::contrib::widgets::*;
use super::{CacheUi, ChatKind, Pane, RestoreMode};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::{Theme, Tier},
        ui::{
            format_bytes,
            hit_map::{HitMap, HitTarget},
            system::{empty::EmptyState, hint_bar::HintBar, modal::*, panel::Panel, table::*},
        },
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect};
fn text(value: &str) -> String {
    value
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .take(256)
        .collect()
}
impl CacheUi {
    #[cfg(test)]
    pub(crate) fn draw(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        self.draw_with_hits(area, buf, theme, lang, &mut HitMap::default());
    }
    pub(crate) fn draw_with_hits(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        hits: &mut HitMap,
    ) {
        for pos in area.intersection(buf.area).positions() {
            buf[pos].reset();
        }
        buf.set_style(area, theme.panel());
        if area.width < 12 || area.height < 6 {
            return;
        }
        let total = self
            .snapshot
            .repos
            .iter()
            .fold(0u64, |sum, r| sum.saturating_add(r.total_bytes));
        let count: usize = self.snapshot.repos.iter().map(|r| r.packages.len()).sum();
        let ready = self
            .snapshot
            .repos
            .iter()
            .flat_map(|r| &r.packages)
            .filter(|p| p.archive_present)
            .count();
        let sep = if theme.tier() == Tier::T0 {
            " | "
        } else {
            " · "
        };
        let header = format!(
            "{}{sep}{}{sep}{} {}{sep}{ready}/{count} {}{sep}{}: {}",
            lang.tr("Local Cache", "Локальный кэш"),
            format_bytes(total, lang),
            self.snapshot.repos.len(),
            repo_word(self.snapshot.repos.len(), lang),
            lang.tr("ready", "готово"),
            lang.tr("Selected", "Выбрано"),
            format_bytes(self.plan().0.bytes, lang)
        );
        buf.set_stringn(
            area.x,
            area.y,
            header,
            usize::from(area.width),
            theme.text(),
        );
        if let Some(repo) = self.current() {
            let detail = format!(
                "META: {}{sep}{}: {}{sep}{}: {}",
                format_bytes(repo.meta_bytes, lang),
                lang.tr("Covers", "Обложки"),
                format_bytes(repo.thumbnail_bytes, lang),
                lang.tr("Peers", "Пиры"),
                format_bytes(repo.peer_bytes, lang)
            );
            buf.set_stringn(
                area.x,
                area.y + 1,
                detail,
                usize::from(area.width),
                theme.dim(),
            );
        }
        let panes = Rect::new(
            area.x,
            area.y + 2,
            area.width,
            area.height.saturating_sub(4),
        );
        let left = Rect::new(panes.x, panes.y, panes.width / 2, panes.height);
        let right = Rect::new(
            panes.x + left.width,
            panes.y,
            panes.width - left.width,
            panes.height,
        );
        self.pane_table(left, true, buf, theme, lang, hits);
        self.pane_table(right, false, buf, theme, lang, hits);
        let entries = [
            hint("Space", lang.tr("Select", "Выбор")),
            hint("d", lang.tr("Delete", "Очистить")),
            hint("R", lang.tr("Restore", "Восстановить")),
            hint("w", lang.tr("Warm", "Снимок")),
            hint("Tab", lang.tr("Pane", "Панель")),
            hint("a/u", lang.tr("All/none", "Всё/снять")),
            hint("r", lang.tr("Refresh", "Обновить")),
            hint("Esc", lang.tr("Back", "Назад")),
            hint("?", lang.tr("Help", "Справка")),
        ];
        HintBar::paint(
            Rect {
                y: area.bottom() - 1,
                height: 1,
                ..area
            },
            &entries,
            false,
            theme,
            buf,
        );
        if let Some(review) = &self.review {
            hits.block(area);
            let lines = review
                .labels
                .iter()
                .skip(review.offset)
                .take(4)
                .map(|s| text(s))
                .collect::<Vec<_>>()
                .join("\n");
            let title = format!(
                "{} - {} ({}/{})",
                lang.tr("Delete exact selection", "Удалить выбранное"),
                format_bytes(review.plan.bytes, lang),
                review.offset / 4 + 1,
                review.labels.len().div_ceil(4)
            );
            let mut spec = danger(
                lang,
                &review.danger,
                lang.tr("Delete selection", "Удалить выбранное"),
                vec![
                    ModalBlock::Heading(&title),
                    ModalBlock::Paragraph(&lines),
                    ModalBlock::Warning(lang.tr(
                        "Local cache files will be deleted.",
                        "Локальные файлы кэша будут удалены.",
                    )),
                ],
            );
            spec.hint_entries
                .push(hint("↑/↓", lang.tr("Review targets", "Просмотр целей")));
            let layout = Modal::paint(area, &spec, theme, buf);
            danger_hits(&layout, &spec, &review.danger, theme, hits);
        }
        if self.wizard.is_some() {
            hits.block(area);
            self.draw_wizard(area, buf, theme, lang, hits);
        }
    }
    fn pane_table(
        &self,
        area: Rect,
        repos: bool,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        hits: &mut HitMap,
    ) {
        let (pane, title, selected, focused, len) = if repos {
            (
                10,
                lang.tr("Repositories / Buckets", "Репозитории / Категории"),
                self.repo,
                self.pane == Pane::Repos,
                self.snapshot.repos.len(),
            )
        } else {
            (
                11,
                lang.tr("Cached packages", "Пакеты в кэше"),
                self.package,
                self.pane == Pane::Packages,
                self.current().map_or(0, |r| r.packages.len()),
            )
        };
        let inner = Panel::paint(area, title, focused, theme, buf);
        hits.push(area, HitTarget::Pane(pane));
        if inner.is_empty() {
            return;
        }
        if len == 0 {
            EmptyState::paint(
                inner,
                if repos {
                    lang.tr("No cached repositories", "Нет репозиториев в кэше")
                } else {
                    lang.tr("No cached packages", "Нет пакетов в кэше")
                },
                None,
                theme,
                buf,
            );
            return;
        }
        let mut cols = vec![
            column("check", "", 3, None),
            column(
                "name",
                if repos {
                    lang.tr("Repository", "Репозиторий")
                } else {
                    lang.tr("Package", "Пакет")
                },
                9,
                None,
            ),
        ];
        if repos {
            cols.extend([
                column("account", lang.tr("Account", "Аккаунт"), 10, Some(0)),
                column("generation", "META", 5, Some(1)),
                column("count", lang.tr("Cached", "В кэше"), 7, Some(2)),
                column("size", lang.tr("Size", "Размер"), 10, Some(3)),
            ]);
        } else {
            cols.extend([
                column("version", lang.tr("Version", "Версия"), 8, Some(2)),
                column("size", lang.tr("Size", "Размер"), 10, Some(1)),
                column("cover", lang.tr("Cover", "Обложка"), 7, Some(0)),
                column("status", lang.tr("Status", "Статус"), 11, Some(3)),
            ]);
        }
        let header = table_row(Rect { height: 1, ..inner }, false, false, theme, buf);
        let geom = TableGeometry::plan(header.width, &cols);
        paint_table_header(header, &geom, &cols, theme, buf);
        let start = selected.saturating_sub(usize::from(inner.height.saturating_sub(2)));
        for (index, y) in (start..len).zip(inner.y + 1..inner.bottom()) {
            let rect = Rect {
                y,
                height: 1,
                ..inner
            };
            let row = table_row(rect, index == selected, focused, theme, buf);
            let check = |yes| {
                if yes {
                    "[✓]".to_string()
                } else {
                    "[ ]".to_string()
                }
            };
            let values = if repos {
                let r = &self.snapshot.repos[index];
                let ready = r.packages.iter().filter(|p| p.archive_present).count();
                [
                    check(self.repos.contains(&index)),
                    text(&r.label),
                    text(&r.account),
                    r.generation.map_or_else(|| "-".into(), |g| g.to_string()),
                    format!("{ready}/{}", r.packages.len()),
                    format_bytes(r.total_bytes, lang),
                ]
            } else {
                let Some(r) = self.current() else {
                    return;
                };
                let p = &r.packages[index];
                [
                    check(
                        self.repos.contains(&self.repo)
                            || self.packages.contains(&(self.repo, index)),
                    ),
                    format!("{}/{}", text(&p.group), text(&p.name)),
                    text(&p.version),
                    format_bytes(p.archive_bytes, lang),
                    if p.cover_present { "✓" } else { "-" }.into(),
                    if p.archive_present {
                        lang.tr("Cached", "В кэше")
                    } else {
                        lang.tr("Missing", "Отсутствует")
                    }
                    .into(),
                ]
            };
            paint_table_row(
                row,
                &geom,
                &cols,
                &values.each_ref().map(String::as_str),
                theme,
                buf,
            );
            hits.push(rect, HitTarget::Row { pane, index });
            if geom.columns.first().is_some_and(|c| c.width >= 3) {
                hits.push(
                    Rect { width: 3, ..row },
                    HitTarget::ToggleRow { pane, index },
                );
            }
        }
    }
    fn draw_wizard(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        hits: &mut HitMap,
    ) {
        let Some(w) = &self.wizard else {
            return;
        };
        let Some(repo) = self.snapshot.repos.get(w.repo) else {
            return;
        };
        if area.width < 4 || area.height < 4 {
            return;
        }
        let title = lang.tr(
            "Restore / Migrate Repository",
            "Восстановление / перенос репозитория",
        );
        let ready = repo.packages.iter().filter(|p| p.archive_present).count();
        let account = self.snapshot.accounts.get(w.account).map_or(
            lang.tr("No configured accounts", "Нет настроенных аккаунтов"),
            String::as_str,
        );
        let mode = match w.mode {
            RestoreMode::Raw => lang.tr("Raw", "Исходный"),
            RestoreMode::Plain => lang.tr("Plain", "Открытый"),
            RestoreMode::Encrypted => lang.tr("Encrypted", "Зашифрованный"),
        };
        let kind = match w.kind {
            ChatKind::PrivateChannel => lang.tr("Private channel", "Закрытый канал"),
            ChatKind::PublicChannel => lang.tr("Public channel", "Публичный канал"),
            ChatKind::Supergroup => lang.tr("Supergroup", "Супергруппа"),
        };
        let source = format!(
            "{} - {ready}/{} {}",
            text(&repo.label),
            repo.packages.len(),
            lang.tr("locally recoverable", "доступно локально")
        );
        let fields = [
            (lang.tr("Target account", "Целевой аккаунт"), text(account)),
            (lang.tr("New alias", "Новый псевдоним"), text(&w.alias)),
            (lang.tr("Channel title", "Название канала"), text(&w.title)),
            (lang.tr("Mode", "Режим"), mode.into()),
            (lang.tr("Chat kind", "Тип чата"), kind.into()),
            (
                lang.tr("Public @handle", "Публичный @адрес"),
                text(&w.handle),
            ),
            (
                lang.tr("Export access path", "Путь экспорта доступа"),
                text(&w.export),
            ),
            (
                lang.tr(
                    "Allow partial restore",
                    "Разрешить частичное восстановление",
                ),
                if w.partial { "x" } else { " " }.into(),
            ),
            (lang.tr("Source", "Источник"), source),
        ];
        let enabled = w.request(&self.snapshot).is_some();
        let mut blocks = vec![ModalBlock::Fields(
            fields
                .iter()
                .enumerate()
                .map(|(i, (k, v))| field(k, v, w.focus == i))
                .collect(),
        )];
        if !enabled {
            blocks.push(ModalBlock::Warning(
                if ready < repo.packages.len() && !w.partial {
                    lang.tr(
                        "Missing packages: explicit partial consent required",
                        "Есть пропуски: требуется согласие на частичное восстановление",
                    )
                } else {
                    lang.tr(
                        "Check account, unique alias, title, handle and export path.",
                        "Проверьте аккаунт, уникальное имя, название, адрес и путь экспорта.",
                    )
                },
            ));
        }
        blocks.push(ModalBlock::Note(lang.tr("Archives are verified before upload. New identity and key; source credentials are never copied.","Архивы проверяются перед загрузкой. Новые идентификатор и ключ; исходные учётные данные не копируются.")));
        let action = lang.tr("Restore repository", "Восстановить репозиторий");
        let mut hint_entries = vec![
            hint("Tab", lang.tr("Next", "Далее")),
            hint("←/→", lang.tr("Choose", "Выбор")),
            hint("Esc", lang.tr("Back", "Назад")),
        ];
        if enabled && w.focus == 9 {
            hint_entries.insert(0, hint("Enter", action));
        }
        let spec = ModalSpec {
            kind: ModalKind::Form,
            title,
            blocks,
            buttons: vec![
                button(lang.tr("Cancel", "Отмена")),
                ModalButton {
                    enabled,
                    ..button(action)
                },
            ],
            focused_button: match w.focus {
                9 => 1,
                10 => 0,
                _ => usize::MAX,
            },
            max_width: 90,
            max_height: 23,
            hint_entries,
        };
        let layout = Modal::paint_scrolled(
            area,
            &spec,
            if w.focus >= 9 { usize::MAX } else { 0 },
            theme,
            buf,
        );
        hits.push(layout.body, HitTarget::Pane(16));
        for (index, y) in (layout.offset..fields.len()).zip(layout.body.y..layout.body.bottom()) {
            hits.push(
                Rect {
                    y,
                    height: 1,
                    ..layout.body
                },
                HitTarget::Row { pane: 16, index },
            );
        }
        for (i, index) in [10, 9].into_iter().enumerate() {
            if let Some(rect) = control(&layout, &spec, i, theme) {
                hits.push(rect, HitTarget::Row { pane: 16, index });
            }
        }
    }
}

fn repo_word(n: usize, lang: UiLang) -> &'static str {
    match lang {
        UiLang::En if n == 1 => "repo",
        UiLang::En => "repos",
        UiLang::Ru if (11..=14).contains(&(n % 100)) => "репозиториев",
        UiLang::Ru => match n % 10 {
            1 => "репозиторий",
            2..=4 => "репозитория",
            _ => "репозиториев",
        },
    }
}
#[test]
fn cache_repository_counts() {
    for (n, word) in [
        (1, "репозиторий"),
        (2, "репозитория"),
        (5, "репозиториев"),
        (11, "репозиториев"),
        (14, "репозиториев"),
        (21, "репозиторий"),
    ] {
        assert_eq!(repo_word(n, UiLang::Ru), word);
    }
}
