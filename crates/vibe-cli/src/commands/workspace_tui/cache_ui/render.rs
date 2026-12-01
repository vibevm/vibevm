//! Pure rendering; snapshots contain no filesystem handles, transports or credentials.
use super::{CacheUi, ChatKind, Pane, RestoreMode};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::{
            Column, DangerModal, DataTable, Width, format_bytes,
            hit_map::{HitMap, HitTarget},
        },
    },
};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    text::{Line, Span},
    widgets::Widget,
};
use ratatui_widgets::{block::Block, borders::BorderType, clear::Clear, paragraph::Paragraph};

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
        Clear.render(area, buf);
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
        let header = format!(
            "{} | {} | {} {} | {ready}/{count} {} | {}: {}",
            lang.tr("Local Cache", "Локальный кэш"),
            format_bytes(total, lang),
            self.snapshot.repos.len(),
            lang.tr("repos", "репозиториев"),
            lang.tr("ready", "готово"),
            lang.tr("Selected", "Выбрано"),
            format_bytes(self.plan().0.bytes, lang)
        );
        buf.set_stringn(
            area.x,
            area.y,
            header,
            usize::from(area.width),
            theme.title(),
        );
        if let Some(repo) = self.current() {
            let detail = format!(
                "META: {} | {}: {} | {}: {}",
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
        self.draw_repos(left, buf, theme, lang, hits);
        self.draw_packages(right, buf, theme, lang, hits);
        buf.set_stringn(area.x, area.y + area.height - 1,
            lang.tr("Tab: pane  Space: select  a/u: all/none  d: delete  w: warm  R: restore  r: refresh  Esc: back", "Tab: панель  Пробел: выбор  a/u: всё/снять  d: очистить  w: снимок  R: восстановить  r: обновить  Esc: назад"), usize::from(area.width), theme.dim());
        if let Some(review) = &self.review {
            hits.block(area);
            let lines = review
                .labels
                .iter()
                .skip(review.offset)
                .take(4)
                .map(|s| text(s))
                .collect();
            DangerModal::new(
                format!(
                    "{} — {}",
                    lang.tr("Delete exact selection", "Удалить выбранное"),
                    format_bytes(review.plan.bytes, lang)
                ),
                lines,
                format!(
                    "{} {}/{} · {}",
                    lang.tr("Review", "Просмотр"),
                    review.offset / 4 + 1,
                    review.labels.len().div_ceil(4),
                    lang.tr(
                        "↑/↓: all targets · Enter: choice",
                        "↑/↓: все цели · Enter: выбор"
                    )
                ),
                lang,
            )
            .render_with_hits(area, buf, theme, &review.danger, hits);
        }
        if self.wizard.is_some() {
            hits.block(area);
            self.draw_wizard(area, buf, theme, lang, hits);
        }
    }
    fn draw_repos(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        hits: &mut HitMap,
    ) {
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .style(theme.panel())
            .title(lang.tr("Repositories / Buckets", "Репозитории / Категории"))
            .border_style(if self.pane == Pane::Repos {
                theme.accent()
            } else {
                theme.border()
            });
        let inner = block.inner(area);
        block.render(area, buf);
        hits.push(area, HitTarget::Pane(10));
        let rows = self
            .snapshot
            .repos
            .iter()
            .enumerate()
            .map(|(i, repo)| {
                let ready = repo.packages.iter().filter(|p| p.archive_present).count();
                vec![
                    Line::styled(
                        if self.repos.contains(&i) {
                            "[✓]"
                        } else {
                            "[ ]"
                        },
                        theme.accent(),
                    ),
                    Line::styled(text(&repo.label), theme.title()),
                    Line::styled(text(&repo.account), theme.dim()),
                    Line::raw(
                        repo.generation
                            .map_or_else(|| "—".into(), |g| g.to_string()),
                    ),
                    Line::raw(format!("{ready}/{}", repo.packages.len())),
                    Line::styled(format_bytes(repo.total_bytes, lang), theme.success()),
                ]
            })
            .collect();
        let columns = vec![
            Column::new("", Width::Fixed(3)),
            Column::new(lang.tr("Repository", "Репозиторий"), Width::Fill(1)),
            Column::new(lang.tr("Account", "Аккаунт"), Width::Fixed(10)).visible_at(54),
            Column::new("META", Width::Fixed(5)).right().visible_at(44),
            Column::new(lang.tr("Cached", "В кэше"), Width::Fixed(7))
                .right()
                .visible_at(36),
            Column::new(lang.tr("Size", "Размер"), Width::Fixed(10)).right(),
        ];
        let geometry = DataTable::new(columns, rows)
            .selected(self.repo)
            .render(inner, buf, theme);
        for (rect, index) in geometry.rows {
            hits.push(rect, HitTarget::Row { pane: 10, index });
            if rect.width >= 3 {
                hits.push(
                    Rect::new(rect.x, rect.y, 3, 1),
                    HitTarget::ToggleRow { pane: 10, index },
                );
            }
        }
    }
    fn draw_packages(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        hits: &mut HitMap,
    ) {
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .style(theme.panel())
            .title(lang.tr("Cached packages", "Пакеты в кэше"))
            .border_style(if self.pane == Pane::Packages {
                theme.accent()
            } else {
                theme.border()
            });
        let inner = block.inner(area);
        block.render(area, buf);
        hits.push(area, HitTarget::Pane(11));
        let Some(repo) = self.current() else {
            return;
        };
        let rows = repo
            .packages
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let checked =
                    self.repos.contains(&self.repo) || self.packages.contains(&(self.repo, i));
                vec![
                    Line::styled(if checked { "[✓]" } else { "[ ]" }, theme.accent()),
                    Line::from(vec![
                        Span::styled(format!("{}/", text(&p.group)), theme.dim()),
                        Span::styled(text(&p.name), theme.title()),
                    ]),
                    Line::styled(text(&p.version), theme.success()),
                    Line::raw(format_bytes(p.archive_bytes, lang)),
                    Line::styled(if p.cover_present { "✓" } else { "—" }, theme.dim()),
                    Line::styled(
                        if p.archive_present {
                            lang.tr("Cached", "В кэше")
                        } else {
                            lang.tr("Missing", "Отсутствует")
                        },
                        if p.archive_present {
                            theme.success()
                        } else {
                            theme.warning()
                        },
                    ),
                ]
            })
            .collect();
        let columns = vec![
            Column::new("", Width::Fixed(3)),
            Column::new(lang.tr("Package", "Пакет"), Width::Fill(1)),
            Column::new(lang.tr("Version", "Версия"), Width::Fixed(9)).right(),
            Column::new(lang.tr("Size", "Размер"), Width::Fixed(10))
                .right()
                .visible_at(36),
            Column::new(lang.tr("Cover", "Обложка"), Width::Fixed(7)).visible_at(64),
            Column::new(lang.tr("Status", "Статус"), Width::Fixed(11)),
        ];
        let mut table = DataTable::new(columns, rows);
        if self.pane == Pane::Packages {
            table = table.selected(self.package);
        }
        let geometry = table.render(inner, buf, theme);
        for (rect, index) in geometry.rows {
            hits.push(rect, HitTarget::Row { pane: 11, index });
            if rect.width >= 3 {
                hits.push(
                    Rect::new(rect.x, rect.y, 3, 1),
                    HitTarget::ToggleRow { pane: 11, index },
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
        let width = area.width.min(90);
        let height = area.height.min(23);
        let popup = Rect::new(
            area.x + (area.width - width) / 2,
            area.y + (area.height - height) / 2,
            width,
            height,
        );
        Clear.render(popup, buf);
        let block = Block::bordered()
            .title(lang.tr(
                "Restore / Migrate Repository",
                "Восстановление / перенос репозитория",
            ))
            .style(theme.surface());
        let inner = block.inner(popup);
        block.render(popup, buf);
        let ready = repo.packages.iter().filter(|p| p.archive_present).count();
        let account = self.snapshot.accounts.get(w.account).map_or(
            lang.tr("No configured accounts", "Нет настроенных аккаунтов"),
            String::as_str,
        );
        let mode = match w.mode {
            RestoreMode::Raw => "raw",
            RestoreMode::Plain => "plain",
            RestoreMode::Encrypted => "encrypted",
        };
        let kind = match w.kind {
            ChatKind::PrivateChannel => "private-channel",
            ChatKind::PublicChannel => "public-channel",
            ChatKind::Supergroup => "supergroup",
        };
        let fields = [
            format!(
                "{}: {} ◀ ▶",
                lang.tr("Target account", "Целевой аккаунт"),
                text(account)
            ),
            format!(
                "{}: {}",
                lang.tr("New alias", "Новый псевдоним"),
                text(&w.alias)
            ),
            format!(
                "{}: {}",
                lang.tr("Channel title", "Название канала"),
                text(&w.title)
            ),
            format!("{}: {mode} ◀ ▶", lang.tr("Mode", "Режим")),
            format!("{}: {kind} ◀ ▶", lang.tr("Chat kind", "Тип чата")),
            format!(
                "{}: {}",
                lang.tr("Public @handle", "Публичный @адрес"),
                text(&w.handle)
            ),
            format!(
                "{}: {}",
                lang.tr("Export fresh access path", "Путь экспорта нового доступа"),
                text(&w.export)
            ),
            format!(
                "[{}] {}",
                if w.partial { "✓" } else { " " },
                lang.tr(
                    "Allow partial restore",
                    "Разрешить частичное восстановление"
                )
            ),
            lang.tr(
                "Fresh repository identity and key; source credentials are never copied.",
                "Новые идентификатор и ключ; исходные учётные данные не копируются.",
            )
            .into(),
            lang.tr("[ OK — restore ]", "[ OK — восстановить ]").into(),
            lang.tr("[ Cancel ]", "[ Отмена ]").into(),
        ];
        let mut lines = vec![
            Line::styled(
                format!(
                    "{}: {} · {ready}/{} {}",
                    lang.tr("Source", "Источник"),
                    text(&repo.label),
                    repo.packages.len(),
                    lang.tr("locally recoverable", "доступно локально")
                ),
                theme.title(),
            ),
            Line::raw(lang.tr(
                "Archives are re-verified before any upload.",
                "Архивы проверяются повторно перед загрузкой.",
            )),
        ];
        if ready < repo.packages.len() {
            lines.push(Line::styled(
                lang.tr(
                    "Missing packages: explicit partial consent required",
                    "Есть пропуски: требуется согласие на частичное восстановление",
                ),
                theme.danger_badge(),
            ));
        }
        let prefix = lines.len();
        lines.extend(fields.into_iter().enumerate().map(|(i, s)| {
            Line::styled(
                s,
                if i == w.focus {
                    theme.selection()
                } else {
                    theme.text()
                },
            )
        }));
        lines.push(Line::raw(lang.tr(
            "Tab: next  ←/→/Space: choose  Enter: explicit OK only  Esc: back",
            "Tab: далее  ←/→/Пробел: выбор  Enter: только на OK  Esc: назад",
        )));
        if w.invalid {
            lines.push(Line::styled(
                lang.tr(
                    "Check account, unique alias, title, handle and partial consent.",
                    "Проверьте аккаунт, уникальное имя, название, адрес и согласие.",
                ),
                theme.danger_badge(),
            ));
        }
        let scroll = (prefix + w.focus + 1).saturating_sub(usize::from(inner.height));
        Paragraph::new(lines)
            .scroll((scroll as u16, 0))
            .render(inner, buf);
        hits.push(inner, HitTarget::Pane(16));
        for index in 0..=10 {
            let position = prefix + index;
            if position >= scroll && position - scroll < usize::from(inner.height) {
                hits.push(
                    Rect::new(
                        inner.x,
                        inner.y + (position - scroll) as u16,
                        inner.width,
                        1,
                    ),
                    HitTarget::Row { pane: 16, index },
                );
            }
        }
    }
}
