#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::agents_stage::Stage;
use chat::preferences::Chat;

#[derive(Default)]
pub(super) struct Input {
    pub active: bool,
    pub back: usize,
    draft: String,
    prefs: Chat,
    notice: String,
}

impl Input {
    pub fn open(&mut self, stage: &Stage, id: &SetMember) {
        self.prefs = match stage.sessions.get(id) {
            Some(s) if s.local && s.root.is_absolute() => Chat::for_workspace(&s.root),
            _ => Chat::resolved(Default::default()),
        };
        self.active = true;
        self.notice.clear();
    }

    fn suggestion(&self, l: UiLang) -> Option<String> {
        self.prefs.suggestion(
            "",
            Some(
                l.tr("Summarize the changes", "Подведи итог изменений")
                    .into(),
            ),
            |_| None,
        )
    }

    pub fn key(&mut self, stage: &mut Stage, id: &SetMember, k: KeyEvent) {
        let l = if stage.ru { UiLang::Ru } else { UiLang::En };
        self.notice.clear();
        match k.code {
            K::Esc => self.active = false,
            K::Backspace => {
                self.draft.pop();
            }
            K::Tab if self.draft.is_empty() => self.draft = self.suggestion(l).unwrap_or_default(),
            K::Char(c) if (k.modifiers - M::SHIFT).is_empty() && self.draft.len() < 262144 => {
                self.draft.push(c)
            }
            K::Enter if k.kind == KeyEventKind::Press => {
                let key = match k.modifiers {
                    M::NONE => "enter",
                    M::CONTROL | M::SUPER => "mod-enter",
                    M::SHIFT => "shift-enter",
                    _ => return,
                };
                if key != self.prefs.shortcut() {
                    if self.draft.len() < 262144 {
                        self.draft.push('\n');
                    }
                    return;
                }
                if self.draft.trim().is_empty() {
                    return;
                }
                let state = stage.sessions.get(id).and_then(|s| s.attention);
                if !stage.live(id)
                    || !matches!(
                        state,
                        Some(
                            AttentionState::Idle | AttentionState::Review | AttentionState::Working
                        )
                    )
                    || state == Some(AttentionState::Working) && !self.prefs.queue_follow_ups()
                {
                    self.notice = l
                        .tr("Not ready · draft kept", "Не готов · черновик сохранён")
                        .into();
                    return;
                }
                // The Stage delivery engine owns the busy queue and generation fence.
                stage.compose(None);
                let message = stage.message.as_mut().unwrap();
                message.draft = std::mem::take(&mut self.draft);
                message.mode = 1;
                stage.compose_key(KeyEvent::new(K::Enter, M::CONTROL));
                if self.prefs.scroll_on_send() {
                    self.back = 0;
                }
                self.active = false;
            }
            _ => {}
        }
    }

    pub fn draw(&self, p: &mut Paint, footer: Rect, provider: &str) {
        let l = p.lang;
        let t = p.theme;
        p.clear(footer);
        let mode = if self.prefs.markdown_enabled() {
            "Markdown"
        } else {
            l.tr("Plain", "Текст")
        };
        let key = match self.prefs.shortcut() {
            "mod-enter" => "Ctrl/Cmd+Enter",
            "shift-enter" => "Shift+Enter",
            _ => "Enter",
        };
        let details = format!(
            "{provider} · {} {}",
            self.draft.chars().count(),
            l.tr("chars", "зн.")
        );
        let header = self.prefs.compose(
            &format!("{key} · {} · {mode}", l.tr("Send", "Отправить")),
            &details,
        );
        p.line(footer, 0, header.replace('\n', " · "), t.text());
        let draft = if self.prefs.markdown_enabled() {
            chat::markdown::plain_text(&chat::markdown::render(&self.draft))
        } else {
            self.draft.clone()
        };
        p.line(
            footer,
            1,
            format!("> {}_", draft.replace('\n', " ↵ ")),
            t.text(),
        );
        if !self.notice.is_empty() {
            p.line(footer, 2, &self.notice, t.role_fg_bold(Role::Warning));
        } else if self.draft.is_empty()
            && let Some(s) = self.suggestion(l)
        {
            p.line(footer, 2, format!("Tab · {s}"), t.dim());
        }
    }
}
