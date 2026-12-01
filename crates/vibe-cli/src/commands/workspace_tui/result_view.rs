//! Allowlisted, render-only task results. The shell owns execution and success toasts.
mod projection;
mod safety;
#[cfg(test)]
mod tests;

use ratatui_core::{buffer::Buffer, layout::Rect, text::Line};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind};
use serde_json::Value;

use super::super::tg_i18n::UiLang;
use super::super::tree::tui::{
    theme::Theme,
    ui::{
        Badge, DangerModal, DangerModalState, DangerOutcome, SectionHeader, StatusPill,
        StatusState, Window, inner_pad,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ResultKind {
    InfoAndLink,
    Gc,
    TgStatus,
    Publish,
    Warm,
    CachePrune,
    Restore,
    Copy,
    Deploy,
    Share,
    ExportAccess,
    CreateSpot,
    Install,
}

/// Capability for the shell: pass `expected_plan` to GC, never rerun unbound `gc --yes`.
/// The backend must compare its fresh plan with the fingerprint before deleting anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct GcApproval {
    pub repo: String,
    pub expected_plan: String,
    pub meta_generation: u64,
    pub orphan_msg_ids: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ResultEvent {
    Stay,
    Close,
    PruneGc(GcApproval),
}

pub(super) struct ResultView {
    kind: ResultKind,
    lang: UiLang,
    title: String,
    rows: Vec<(String, String)>,
    badge: Option<String>,
    status: Option<(String, StatusState)>,
    failed: bool,
    gc: Option<GcApproval>,
    danger: Option<DangerModalState>,
    scroll: usize,
}

impl ResultView {
    pub fn new(kind: ResultKind, payloads: &[Value], lang: UiLang) -> Self {
        let title = match kind {
            ResultKind::InfoAndLink => lang.tr("Repository info and link", "Сведения и ссылка"),
            ResultKind::Gc => lang.tr("Orphaned posts", "Лишние посты"),
            ResultKind::TgStatus => lang.tr("Telegram account health", "Состояние Telegram"),
            ResultKind::Publish => lang.tr("Package published", "Пакет опубликован"),
            ResultKind::Warm => lang.tr("Cache snapshot", "Снимок кэша"),
            ResultKind::CachePrune => lang.tr("Local cache cleanup", "Очистка локального кэша"),
            ResultKind::Copy => lang.tr("Package copy summary", "Итоги копирования пакетов"),
            ResultKind::Restore => lang.tr("Restored repository", "Восстановленный репозиторий"),
            ResultKind::Deploy => lang.tr("Deployment summary", "Итоги публикации"),
            ResultKind::Share => lang.tr("Archive shared", "Архив отправлен"),
            ResultKind::ExportAccess => lang.tr("Access exported", "Доступ экспортирован"),
            ResultKind::CreateSpot => lang.tr("Repository created", "Репозиторий создан"),
            ResultKind::Install => lang.tr("Installation result", "Результат установки"),
        };
        let mut view = Self {
            kind,
            lang,
            title: title.into(),
            rows: Vec::new(),
            badge: None,
            status: None,
            failed: false,
            gc: None,
            danger: None,
            scroll: 0,
        };
        projection::populate(&mut view, payloads);
        if view.rows.is_empty() {
            view.mark_error();
        }
        view
    }

    /// Arbitrary errors can contain bare session material: do not echo or classify them.
    pub fn error(_raw_error: &str, lang: UiLang) -> Self {
        let mut view = Self::new(ResultKind::InfoAndLink, &[], lang);
        view.mark_error();
        view
    }

    fn mark_error(&mut self) {
        self.failed = true;
        self.gc = None;
        self.badge = None;
        self.status = None;
        self.title = self.lang.tr("Operation failed", "Ошибка операции").into();
        self.rows = vec![(
            self.lang.tr("Error", "Ошибка").into(),
            self.lang.tr(
                "The operation failed or returned an unsupported result. Details hidden for safety.",
                "Операция не выполнена или формат ответа неизвестен. Подробности скрыты для безопасности.",
            ).into(),
        )];
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> ResultEvent {
        if key.kind != KeyEventKind::Press {
            return ResultEvent::Stay;
        }
        if let Some(state) = self.danger.as_mut() {
            return match state.handle_key(key) {
                DangerOutcome::Pending => ResultEvent::Stay,
                DangerOutcome::Cancelled => {
                    self.danger = None;
                    ResultEvent::Stay
                }
                DangerOutcome::Confirmed => {
                    self.danger = None;
                    self.gc
                        .take()
                        .map(ResultEvent::PruneGc)
                        .unwrap_or(ResultEvent::Stay)
                }
            };
        }
        match key.code {
            KeyCode::Esc | KeyCode::Enter => ResultEvent::Close,
            KeyCode::Char('d') if self.gc.is_some() => {
                self.danger = Some(DangerModalState::new());
                ResultEvent::Stay
            }
            KeyCode::Down | KeyCode::PageDown => {
                self.scroll = self
                    .scroll
                    .saturating_add(1)
                    .min(self.rows.len().saturating_sub(1));
                ResultEvent::Stay
            }
            KeyCode::Up | KeyCode::PageUp => {
                self.scroll = self.scroll.saturating_sub(1);
                ResultEvent::Stay
            }
            _ => ResultEvent::Stay,
        }
    }

    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        if area.width < 8 || area.height < 6 {
            return;
        }
        let inner = Window::centered(
            area,
            buf,
            Line::styled(format!(" {} ", self.title), theme.title()),
            area.width.min(96),
            area.height.min(26),
            theme,
        );
        // Window owns geometry; repaint only its border style for error results.
        if self.failed {
            for x in inner.x.saturating_sub(1)..=inner.right() {
                for y in [inner.y.saturating_sub(1), inner.bottom()] {
                    buf[(x, y)].set_style(theme.danger_border());
                }
            }
            for y in inner.y..inner.bottom() {
                for x in [inner.x.saturating_sub(1), inner.right()] {
                    buf[(x, y)].set_style(theme.danger_border());
                }
            }
        }
        let content = inner_pad(inner);
        if content.width == 0 || content.height < 3 {
            return;
        }
        let row = |offset: u16| Rect::new(content.x, content.y + offset, content.width, 1);
        SectionHeader::new(self.lang.tr("Result", "Результат")).render(row(0), buf, theme);
        if let Some(badge) = &self.badge {
            Badge::accent(badge).render(row(1), buf, theme);
        }
        if let Some((label, state)) = &self.status {
            StatusPill::new(label, *state).render(row(2), buf, theme);
        }
        let available = usize::from(content.height.saturating_sub(5));
        let label_width = self
            .rows
            .iter()
            .map(|(k, _)| k.chars().count())
            .max()
            .unwrap_or(0);
        for (i, (key, value)) in self
            .rows
            .iter()
            .skip(self.scroll)
            .take(available)
            .enumerate()
        {
            let text = format!("{key:label_width$}  {value}");
            buf.set_stringn(
                content.x,
                content.y + 3 + i as u16,
                text,
                usize::from(content.width),
                if self.failed {
                    theme.danger()
                } else {
                    theme.text()
                },
            );
        }
        let footer = if self.gc.is_some() {
            self.lang.tr(
                "[d] Delete previewed orphans  |  Esc Close  |  ↑↓ Scroll",
                "[d] Удалить показанные посты  |  Esc Закрыть  |  ↑↓ Прокрутка",
            )
        } else {
            self.lang.tr(
                "Enter / Esc Close  |  ↑↓ Scroll",
                "Enter / Esc Закрыть  |  ↑↓ Прокрутка",
            )
        };
        buf.set_stringn(
            content.x,
            content.bottom() - 1,
            footer,
            usize::from(content.width),
            theme.dim(),
        );
        if let (Some(state), Some(gc)) = (&self.danger, &self.gc) {
            DangerModal::new(
                self.lang.tr(
                    "Delete only the previewed posts?",
                    "Удалить только показанные посты?",
                ),
                vec![
                    safety::safe_text(&gc.repo),
                    format!(
                        "{}: {}",
                        self.lang.tr("Posts", "Постов"),
                        gc.orphan_msg_ids.len()
                    ),
                    self.lang
                        .tr(
                            "A changed plan must be previewed again.",
                            "При изменении плана нужен новый предпросмотр.",
                        )
                        .into(),
                ],
                self.lang.tr(
                    "Remote deletion cannot be undone.",
                    "Удаление в Telegram необратимо.",
                ),
                self.lang,
            )
            .render(area, buf, theme, state);
        }
    }
}
