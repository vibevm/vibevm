#![deny(unsafe_code)]
//! Allowlisted, render-only task results. The shell owns execution and success toasts.
mod projection;
mod safety;
#[cfg(test)]
mod tests;

use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use serde_json::Value;

use super::super::tg_i18n::UiLang;
use super::super::tree::tui::{
    theme::Theme,
    ui::{
        DangerModalState, DangerOutcome, StatusState,
        hit_map::{HitMap, HitTarget},
        system::modal::*,
    },
};
use super::contrib::widgets::*;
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
                "The operation failed or returned an unsupported result. Details hidden for safety. Check for changes before retrying.",
                "Операция не выполнена или формат ответа неизвестен. Подробности скрыты для безопасности. Перед повтором проверьте, что изменилось.",
            ).into(),
        )];
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> ResultEvent {
        if key.kind != KeyEventKind::Press {
            return ResultEvent::Stay;
        }
        if let Some(state) = self.danger.as_mut() {
            let outcome = state.handle_key(key);
            return self.danger_outcome(outcome);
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

    pub(crate) fn mouse_focus(&self, pane: u8) -> bool {
        pane == 14 && self.danger.is_none()
    }
    pub(crate) fn mouse_select(&mut self, pane: u8, index: usize) -> bool {
        if !self.mouse_focus(pane) || index >= self.rows.len() {
            return false;
        }
        self.scroll = index;
        true
    }

    pub fn mouse_danger(&mut self, prompt: u64, approve: bool) -> ResultEvent {
        let outcome = self
            .danger
            .as_ref()
            .map_or(DangerOutcome::Pending, |state| {
                state.mouse_action(prompt, approve)
            });
        self.danger_outcome(outcome)
    }
    fn danger_outcome(&mut self, outcome: DangerOutcome) -> ResultEvent {
        match outcome {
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
        }
    }

    #[cfg(test)]
    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        self.render_with_hits(area, buf, theme, &mut HitMap::default());
    }
    pub fn render_with_hits(&self, area: Rect, buf: &mut Buffer, theme: &Theme, hits: &mut HitMap) {
        hits.block(area);
        if area.width < 8 || area.height < 6 {
            return;
        }
        let lang = self.lang;
        let result = lang.tr("Result", "Результат");
        let error_heading;
        let heading = if self.failed {
            error_heading = format!("! {}", self.title);
            &error_heading
        } else {
            result
        };
        let mut blocks = vec![ModalBlock::Heading(heading)];
        if let Some(badge) = &self.badge {
            blocks.push(ModalBlock::Note(badge));
        }
        if let Some((label, state)) = &self.status {
            blocks.push(
                if matches!(state, StatusState::Danger | StatusState::Warning) {
                    ModalBlock::Warning(label)
                } else {
                    ModalBlock::Heading(label)
                },
            );
        }
        let labels = self
            .rows
            .iter()
            .map(|(key, value)| format!("{key}  {value}"))
            .collect::<Vec<_>>();
        if self.failed {
            for (_, value) in &self.rows {
                blocks.push(ModalBlock::Paragraph(value));
            }
        } else {
            blocks.push(ModalBlock::ListRows(
                labels
                    .iter()
                    .map(|label| ListRow {
                        label,
                        active: false,
                    })
                    .collect(),
            ));
        }
        let close = lang.tr("close", "закрыть");
        let mut hint_entries = vec![hint("Enter", close), hint("Esc", close)];
        if !self.failed {
            hint_entries.push(hint("↑/↓", lang.tr("Scroll", "Прокрутка")));
        }
        if self.gc.is_some() {
            hint_entries.insert(
                0,
                hint(
                    "d",
                    lang.tr("Delete previewed posts", "Удалить показанные посты"),
                ),
            );
        }
        let spec = ModalSpec {
            kind: ModalKind::Message,
            title: if self.failed { result } else { &self.title },
            blocks,
            buttons: vec![button(lang.tr("Close", "Закрыть"))],
            focused_button: 0,
            max_width: 96,
            max_height: 26,
            hint_entries,
        };
        let layout = Modal::paint_scrolled(area, &spec, self.scroll, theme, buf);
        if self.failed && layout.offset == 0 && !layout.body.is_empty() {
            buf.set_style(
                Rect {
                    height: 1,
                    ..layout.body
                },
                theme.danger(),
            );
        }
        hits.push(layout.body, HitTarget::Pane(14));
        for rect in layout.buttons {
            hits.push(rect, HitTarget::Key(KeyCode::Enter, KeyModifiers::NONE));
        }
        for (index, rect) in layout.items {
            hits.push(rect, HitTarget::Row { pane: 14, index });
        }
        if let (Some(state), Some(gc)) = (&self.danger, &self.gc) {
            hits.block(area);
            let repo = safety::safe_text(&gc.repo);
            let count = gc.orphan_msg_ids.len().to_string();
            let spec = danger(
                lang,
                state,
                lang.tr("Delete posts", "Удалить посты"),
                vec![
                    ModalBlock::Heading(lang.tr(
                        "Delete only the previewed posts?",
                        "Удалить только показанные посты?",
                    )),
                    ModalBlock::KeyValue(vec![
                        (lang.tr("Repository", "Репозиторий"), &repo),
                        (lang.tr("Posts", "Постов"), &count),
                    ]),
                    ModalBlock::Note(lang.tr(
                        "A changed plan must be previewed again.",
                        "При изменении плана нужен новый предпросмотр.",
                    )),
                    ModalBlock::Warning(lang.tr(
                        "Remote deletion cannot be undone.",
                        "Удаление в Telegram необратимо.",
                    )),
                ],
            );
            let layout = Modal::paint(area, &spec, theme, buf);
            danger_hits(&layout, &spec, state, theme, hits);
        }
    }
}

#[test]
fn result_error_is_an_actionable_message_not_a_destructive_prompt() {
    let theme = Theme::default();
    let area = Rect::new(0, 0, 80, 24);
    for lang in [UiLang::En, UiLang::Ru] {
        let mut buf = Buffer::empty(area);
        ResultView::error("private", lang).render(area, &mut buf, &theme);
        let mut text = String::new();
        for cell in buf.content() {
            text.push_str(cell.symbol());
            match cell.symbol() {
                "╭" | "╮" | "╯" | "╰" => assert_eq!(Some(cell.fg), theme.border().fg),
                "!" => assert_eq!(Some(cell.fg), theme.danger().fg),
                _ => {}
            }
        }
        assert!(text.contains("╭") && !text.contains("⚠") && !text.contains("private"));
        for part in [
            lang.tr("! Operation failed", "! Ошибка операции"),
            lang.tr("unsupported result", "формат ответа неизвестен"),
            lang.tr("Check for changes", "проверьте, что изменилось"),
        ] {
            assert!(text.contains(part), "{text}");
        }
    }
}
