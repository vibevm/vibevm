//! Pure rendering; snapshots contain no filesystem handles, transports or credentials.
use super::{CacheUi, ChatKind, Pane, RestoreMode};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::{DangerModal, format_bytes},
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect, text::Line, widgets::Widget};
use ratatui_widgets::{block::Block, clear::Clear, paragraph::Paragraph};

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
    pub(crate) fn draw(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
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
        self.draw_repos(left, buf, theme, lang);
        self.draw_packages(right, buf, theme, lang);
        buf.set_stringn(area.x, area.y + area.height - 1,
            lang.tr("Tab: pane  Space: select  a/u: all/none  d: delete  w: warm  R: restore  r: refresh  Esc: back", "Tab: панель  Пробел: выбор  a/u: всё/снять  d: очистить  w: снимок  R: восстановить  r: обновить  Esc: назад"), usize::from(area.width), theme.dim());
        if let Some(review) = &self.review {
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
            .render(area, buf, theme, &review.danger);
        }
        if self.wizard.is_some() {
            self.draw_wizard(area, buf, theme, lang);
        }
    }
    fn draw_repos(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        let block = Block::bordered()
            .title(lang.tr("Repositories / Buckets", "Репозитории / Категории"))
            .border_style(if self.pane == Pane::Repos {
                theme.selection()
            } else {
                theme.dim()
            });
        let inner = block.inner(area);
        block.render(area, buf);
        if inner.height == 0 {
            return;
        }
        buf.set_stringn(
            inner.x,
            inner.y,
            lang.tr(
                "[ ] Repo | Account | META | Cached | Size",
                "[ ] Репо | Аккаунт | META | В кэше | Размер",
            ),
            usize::from(inner.width),
            theme.dim(),
        );
        let height = usize::from(inner.height.saturating_sub(1));
        let start = self.repo.saturating_sub(height.saturating_sub(1));
        for (i, repo) in self
            .snapshot
            .repos
            .iter()
            .enumerate()
            .skip(start)
            .take(height)
        {
            let ready = repo.packages.iter().filter(|p| p.archive_present).count();
            let generation = repo
                .generation
                .map_or_else(|| "—".into(), |g| g.to_string());
            let row = format!(
                "[{}] {} | {} | {} | {}/{} | {}",
                if self.repos.contains(&i) { "✓" } else { " " },
                text(&repo.label),
                text(&repo.account),
                generation,
                ready,
                repo.packages.len(),
                format_bytes(repo.total_bytes, lang)
            );
            buf.set_stringn(
                inner.x,
                inner.y + 1 + (i - start) as u16,
                row,
                usize::from(inner.width),
                if i == self.repo {
                    theme.selection()
                } else {
                    theme.text()
                },
            );
        }
        if self.snapshot.repos.is_empty() && inner.height > 1 {
            buf.set_stringn(
                inner.x,
                inner.y + 1,
                lang.tr("No cached repositories", "Нет репозиториев в кэше"),
                usize::from(inner.width),
                theme.dim(),
            );
        }
    }
    fn draw_packages(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        let block = Block::bordered()
            .title(lang.tr("Cached packages", "Пакеты в кэше"))
            .border_style(if self.pane == Pane::Packages {
                theme.selection()
            } else {
                theme.dim()
            });
        let inner = block.inner(area);
        block.render(area, buf);
        if inner.height == 0 {
            return;
        }
        buf.set_stringn(
            inner.x,
            inner.y,
            lang.tr(
                "[ ] group/name | Version | Size | Cover | Status",
                "[ ] группа/имя | Версия | Размер | Обложка | Статус",
            ),
            usize::from(inner.width),
            theme.dim(),
        );
        let Some(repo) = self.current() else {
            return;
        };
        let height = usize::from(inner.height.saturating_sub(1));
        let start = self.package.saturating_sub(height.saturating_sub(1));
        for (i, p) in repo.packages.iter().enumerate().skip(start).take(height) {
            let checked =
                self.repos.contains(&self.repo) || self.packages.contains(&(self.repo, i));
            let row = format!(
                "[{}] {}/{} | {} | {} | {} | {}",
                if checked { "✓" } else { " " },
                text(&p.group),
                text(&p.name),
                text(&p.version),
                format_bytes(p.archive_bytes, lang),
                if p.cover_present {
                    lang.tr("Yes", "Да")
                } else {
                    "—"
                },
                if p.archive_present {
                    lang.tr("Cached", "В кэше")
                } else {
                    lang.tr("Missing", "Отсутствует")
                }
            );
            buf.set_stringn(
                inner.x,
                inner.y + 1 + (i - start) as u16,
                row,
                usize::from(inner.width),
                if i == self.package && self.pane == Pane::Packages {
                    theme.selection()
                } else {
                    theme.text()
                },
            );
        }
    }
    fn draw_wizard(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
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
    }
}
