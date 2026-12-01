use std::collections::BTreeMap;

use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use super::{
    actions::{ActionKind, ActionTarget, PendingAction},
    form_fields::{self, Field, FieldKind},
    forms_render,
};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::{DangerModal, DangerModalState, DangerOutcome},
    },
};

pub(super) enum FormEvent {
    Keep,
    Cancel,
    Submit(PendingAction),
}

pub(super) struct Form {
    pub(super) kind: ActionKind,
    target: ActionTarget,
    pub(super) fields: Vec<Field>,
    pub(super) focus: usize,
    pub(super) error: Option<String>,
    danger: Option<DangerModalState>,
}

impl Form {
    pub(super) fn new(kind: ActionKind, target: ActionTarget, lang: UiLang) -> Self {
        let fields = form_fields::fields(kind, &target, lang);
        Self {
            kind,
            target,
            fields,
            focus: 0,
            error: None,
            danger: matches!(
                kind,
                ActionKind::Forget
                    | ActionKind::DeleteRemote
                    | ActionKind::RemoveVersion
                    | ActionKind::DeleteMessages
            )
            .then(DangerModalState::new),
        }
    }

    pub(super) fn target_label(&self) -> String {
        let repo = super::safe(&self.target.repo);
        if let Some(coord) = &self.target.coordinate {
            format!("{repo} · {}", super::safe(coord))
        } else {
            repo
        }
    }
    pub(super) fn image_preview_path(&self) -> Option<&str> {
        self.fields
            .iter()
            .find(|f| f.id == "image")
            .and_then(|f| match &f.kind {
                FieldKind::Text { value, .. } if !value.is_empty() => Some(value.as_str()),
                _ => None,
            })
    }

    pub(super) fn handle(&mut self, key: KeyEvent, lang: UiLang) -> FormEvent {
        if let Some(state) = &mut self.danger {
            return match state.handle_key(key) {
                DangerOutcome::Pending => FormEvent::Keep,
                DangerOutcome::Cancelled => FormEvent::Cancel,
                DangerOutcome::Confirmed => {
                    self.danger = None;
                    self.submit(lang)
                }
            };
        }
        if key.kind == KeyEventKind::Release {
            return FormEvent::Keep;
        }
        if key.code == KeyCode::Esc {
            return FormEvent::Cancel;
        }
        if key.code == KeyCode::Enter
            || (key.code == KeyCode::Char('s') && key.modifiers.contains(KeyModifiers::CONTROL))
        {
            return self.submit(lang);
        }
        match key.code {
            KeyCode::Up | KeyCode::BackTab => self.focus = self.focus.saturating_sub(1),
            KeyCode::Tab if key.modifiers.contains(KeyModifiers::SHIFT) => {
                self.focus = self.focus.saturating_sub(1)
            }
            KeyCode::Down | KeyCode::Tab => {
                self.focus = (self.focus + 1).min(self.fields.len().saturating_sub(1))
            }
            _ => {
                if let Some(field) = self.fields.get_mut(self.focus) {
                    match &mut field.kind {
                        FieldKind::Text { value, .. } => match key.code {
                            KeyCode::Backspace => {
                                value.pop();
                            }
                            KeyCode::Char(c)
                                if !c.is_control()
                                    && !key
                                        .modifiers
                                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                            {
                                value.push(c)
                            }
                            _ => {}
                        },
                        FieldKind::Toggle(value)
                            if matches!(
                                key.code,
                                KeyCode::Left | KeyCode::Right | KeyCode::Char(' ')
                            ) =>
                        {
                            *value = !*value
                        }
                        FieldKind::Choice { options, index } if !options.is_empty() => match key
                            .code
                        {
                            KeyCode::Left => *index = (*index + options.len() - 1) % options.len(),
                            KeyCode::Right | KeyCode::Char(' ') => {
                                *index = (*index + 1) % options.len()
                            }
                            _ => {}
                        },
                        _ => {}
                    }
                }
            }
        }
        self.error = None;
        FormEvent::Keep
    }

    fn submit(&mut self, lang: UiLang) -> FormEvent {
        if let Some(i)=self.fields.iter().position(|f|matches!(&f.kind,FieldKind::Text{value,required:true,..} if value.trim().is_empty())) {
            self.focus=i;self.error=Some(lang.tr("Required field","Обязательное поле").into());return FormEvent::Keep;
        }
        let mut values: BTreeMap<String, String> = self
            .fields
            .iter()
            .map(|f| (f.id.to_owned(), f.value()))
            .collect();
        if matches!(
            self.kind,
            ActionKind::Forget
                | ActionKind::DeleteRemote
                | ActionKind::RemoveVersion
                | ActionKind::DeleteMessages
        ) {
            values.insert("confirm".into(), "true".into());
        }
        if self.kind == ActionKind::DeleteRemote
            && let Some(peer) = &self.target.peer_id
        {
            values.insert("confirm_peer".into(), peer.clone());
        }
        if self.kind == ActionKind::Gc {
            values.insert("dry_run".into(), "true".into());
        }
        let filled = |k: &str| values.get(k).is_some_and(|s| !s.trim().is_empty());
        let error = match self.kind {
            ActionKind::Publish
                if values.get("delete_old").is_some_and(|s| s == "true")
                    && !values.get("replace").is_some_and(|s| s == "true") =>
            {
                Some(lang.tr(
                    "Deleting old posts requires replacement",
                    "Для удаления старых сообщений включите замену",
                ))
            }
            ActionKind::EditCaption if filled("message") == filled("message_file") => {
                Some(lang.tr(
                    "Enter a message or a message file, not both",
                    "Укажите текст или файл сообщения, но не оба",
                ))
            }
            ActionKind::Export if filled("path") == filled("post") => Some(lang.tr(
                "Choose an output path or destination chat",
                "Укажите путь к файлу или чат назначения",
            )),
            ActionKind::UpdateMeta if !filled("description") && !filled("image") => Some(lang.tr(
                "Supply a description or cover image",
                "Укажите описание или обложку",
            )),
            ActionKind::EditSettings
                if filled("depth")
                    && values
                        .get("depth")
                        .is_none_or(|d| d.parse::<u32>().is_err()) =>
            {
                Some(lang.tr(
                    "Depth must be a non-negative integer",
                    "Глубина должна быть неотрицательным целым числом",
                ))
            }
            _ => None,
        };
        if let Some(msg) = error {
            self.error = Some(msg.into());
            return FormEvent::Keep;
        }
        FormEvent::Submit(self.kind.pending(self.target.clone(), values))
    }

    pub(super) fn draw(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        preview: &super::preview::View,
        raw: bool,
    ) {
        if let Some(state) = &self.danger {
            let scope = match self.kind {
                ActionKind::Forget => lang.tr(
                    "Local configuration only; remote data is retained",
                    "Только локальная конфигурация; удалённые данные сохранятся",
                ),
                ActionKind::DeleteRemote => lang.tr(
                    "Deletes the remote Telegram channel or supergroup",
                    "Удалит канал или супергруппу в Telegram",
                ),
                ActionKind::RemoveVersion => lang.tr(
                    "Unpublishes this version from META",
                    "Удалит эту версию из META",
                ),
                _ => lang.tr(
                    "Deletes this package's Telegram post messages",
                    "Удалит сообщения этого пакета в Telegram",
                ),
            };
            DangerModal::new(
                self.kind.label(lang),
                vec![
                    format!("{}: {}", lang.tr("Target", "Цель"), self.target_label()),
                    format!(
                        "{}: {}",
                        lang.tr("Channel", "Канал"),
                        super::safe(&self.target.channel)
                    ),
                    format!("{} · {}", scope, super::safe(&self.target.scope)),
                ],
                lang.tr("No is selected by default", "По умолчанию выбрано Нет"),
                lang,
            )
            .render(area, buf, theme, state);
            return;
        }
        forms_render::draw(self, area, buf, theme, lang, preview, raw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn printable_input_and_required_validation() {
        let mut form = Form::new(ActionKind::CreateSpot, ActionTarget::default(), UiLang::En);
        assert!(matches!(
            form.handle(key(KeyCode::Enter), UiLang::En),
            FormEvent::Keep
        ));
        assert!(form.error.is_some());
        for c in "qc12/ad".chars() {
            assert!(matches!(
                form.handle(key(KeyCode::Char(c)), UiLang::En),
                FormEvent::Keep
            ));
        }
        assert_eq!(form.fields[0].value(), "qc12/ad");
        form.handle(key(KeyCode::Down), UiLang::En);
        form.handle(key(KeyCode::Char('T')), UiLang::En);
        form.handle(key(KeyCode::Down), UiLang::En);
        form.handle(key(KeyCode::Right), UiLang::En);
        assert_eq!(form.fields[2].value(), "plain");
        assert!(matches!(
            form.handle(key(KeyCode::Enter), UiLang::En),
            FormEvent::Submit(PendingAction::CreateSpot(_))
        ));
    }

    #[test]
    fn publish_confirmation_preserves_flags_and_image_hook() {
        let mut f = Form::new(ActionKind::Publish, ActionTarget::default(), UiLang::Ru);
        let toggle = |form: &mut Form, id: &str| {
            form.focus = form.fields.iter().position(|v| v.id == id).unwrap();
            form.handle(key(KeyCode::Right), UiLang::Ru);
        };
        toggle(&mut f, "delete_old");
        assert!(matches!(f.submit(UiLang::Ru), FormEvent::Keep));
        toggle(&mut f, "replace");
        let FormEvent::Submit(PendingAction::Publish(v)) = f.submit(UiLang::Ru) else {
            panic!("expected publication")
        };
        assert_eq!(v.values["replace"], "true");
        assert_eq!(v.values["delete_old"], "true");
        assert_eq!(v.values["package_dir"], ".");
        assert_eq!(f.image_preview_path(), None);
    }
    #[test]
    fn install_project_choice_depends_on_project() {
        let mut target = ActionTarget::default();
        let form = Form::new(ActionKind::Install, target.clone(), UiLang::En);
        assert!(
            matches!(&form.fields[0].kind, FieldKind::Choice { options, .. } if options.len() == 1)
        );
        target.has_project = true;
        let form = Form::new(ActionKind::Install, target, UiLang::Ru);
        assert!(
            matches!(&form.fields[0].kind, FieldKind::Choice { options, .. } if options.len() == 2)
        );
    }
}

#[cfg(test)]
#[path = "danger_tests.rs"]
mod danger_tests;
