#![deny(unsafe_code)]
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use super::{
    data::PackageRow,
    message_source::{MessageMode, MessageSource},
    publish_defaults::PublishDefaults,
};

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
        ui::{DangerModalState, DangerOutcome},
    },
};

#[path = "forms_text.rs"]
mod text;
pub(super) use text::{TextEdit, edit_text};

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
    pub(super) text_edit: Option<TextEdit>,
    danger: Option<DangerModalState>,
    prompt: u64,
    pub(super) message: MessageSource,
    root: PathBuf,
    selected: Option<PackageRow>,
    rows: Vec<PackageRow>,
    pub(super) defaults: Option<PublishDefaults>,
}

impl Form {
    pub(super) fn new(kind: ActionKind, target: ActionTarget, lang: UiLang) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT_PROMPT: AtomicU64 = AtomicU64::new(1);
        let fields = form_fields::fields(kind, &target, lang);
        Self {
            kind,
            target,
            fields,
            focus: 0,
            error: None,
            text_edit: None,
            message: MessageSource::new(""),
            root: PathBuf::from("."),
            selected: None,
            rows: Vec::new(),
            defaults: None,
            prompt: NEXT_PROMPT.fetch_add(1, Ordering::Relaxed),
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

    pub(super) fn new_in(
        kind: ActionKind,
        target: ActionTarget,
        lang: UiLang,
        root: &Path,
        selected: Option<&PackageRow>,
        rows: &[PackageRow],
    ) -> Self {
        let mut form = Self::new(kind, target, lang);
        form.root = root.to_path_buf();
        form.selected = selected.cloned();
        form.rows = rows.to_vec();
        if kind == ActionKind::Publish {
            form.defaults = Some(PublishDefaults::open(
                root,
                &form.target.repo,
                selected,
                rows,
            ));
            form.apply_defaults();
        }
        if kind == ActionKind::EditCaption
            && let Some(row) = selected
        {
            form.message.text_buffer = row.description.clone();
        }
        form.refresh_base();
        form
    }

    fn apply_defaults(&mut self) {
        let Some(d) = &self.defaults else {
            return;
        };
        for field in &mut self.fields {
            match &mut field.kind {
                FieldKind::Text { value, .. } => {
                    let source = match field.id {
                        "package_dir" => Some(&d.package_dir),
                        "image" => Some(&d.image),
                        "filename" => Some(&d.filename),
                        _ => None,
                    };
                    if let Some(source) = source {
                        *value = source.clone();
                    }
                }
                FieldKind::Toggle(value) => {
                    *value = match field.id {
                        "zip" => d.zip,
                        "replace" => d.replace,
                        "delete_old" => d.delete_old,
                        "new_meta" => d.new_meta,
                        _ => *value,
                    }
                }
                _ => {}
            }
        }
        self.message.text_buffer = d.text_buffer.clone();
        self.message.file_path = d.message_file.clone();
        self.message.mode = if d.message_source == "file" {
            MessageMode::File
        } else {
            MessageMode::Text
        };
        self.message.refresh_file();
    }

    pub(super) fn publish_defaults_snapshot(&self) -> Option<PublishDefaults> {
        let mut d = self.defaults.clone()?;
        for field in &self.fields {
            match field.id {
                "package_dir" => d.package_dir = field.value(),
                "image" => d.image = field.value(),
                "filename" => d.filename = field.value(),
                "zip" => d.zip = field.value() == "true",
                "replace" => d.replace = field.value() == "true",
                "delete_old" => d.delete_old = field.value() == "true",
                "new_meta" => d.new_meta = field.value() == "true",
                _ => {}
            }
        }
        d.text_buffer = self.message.text_buffer.clone();
        d.message_file = self.message.file_path.clone();
        d.message_source = if self.message.mode == MessageMode::File {
            "file"
        } else {
            "text"
        }
        .into();
        Some(d)
    }

    fn refresh_base(&mut self) {
        let dir = self
            .fields
            .iter()
            .find(|f| f.id == "package_dir")
            .map(Field::value)
            .unwrap_or_default();
        self.message.set_base_dir(self.root.join(dir));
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
        if key.kind != KeyEventKind::Press {
            return FormEvent::Keep;
        }
        if let Some(state) = &mut self.danger {
            let outcome = state.handle_key(key);
            return self.danger_outcome(outcome, lang);
        }
        if self.message.editor_active() {
            self.message.handle(key, lang);
            return FormEvent::Keep;
        }
        if let Some(Field {
            kind: FieldKind::Text { value, .. },
            ..
        }) = self.fields.get_mut(self.focus)
            && edit_text(value, &mut self.text_edit, key)
        {
            self.refresh_defaults();
            self.refresh_base();
            self.error = None;
            return FormEvent::Keep;
        }
        if self
            .fields
            .get(self.focus)
            .is_some_and(|f| matches!(f.kind, FieldKind::Message))
            && self.message.handle(key, lang)
        {
            return FormEvent::Keep;
        }
        if key.code == KeyCode::Esc {
            return FormEvent::Cancel;
        }
        if key.code == KeyCode::Enter {
            if self.focus == self.fields.len() {
                return self.submit(lang);
            }
            if self.focus == self.fields.len() + 1 {
                return FormEvent::Cancel;
            }
        }
        match key.code {
            KeyCode::Up | KeyCode::BackTab => self.move_focus(false),
            KeyCode::Tab if key.modifiers.contains(KeyModifiers::SHIFT) => self.move_focus(false),
            KeyCode::Down | KeyCode::Tab => self.move_focus(true),
            _ => {
                if let Some(field) = self.fields.get_mut(self.focus) {
                    match &mut field.kind {
                        FieldKind::Toggle(value)
                            if matches!(
                                key.code,
                                KeyCode::Left
                                    | KeyCode::Right
                                    | KeyCode::Enter
                                    | KeyCode::Char(' ')
                            ) =>
                        {
                            *value = !*value
                        }
                        FieldKind::Choice { options, index } if !options.is_empty() => match key
                            .code
                        {
                            KeyCode::Left => *index = (*index + options.len() - 1) % options.len(),
                            KeyCode::Right | KeyCode::Enter | KeyCode::Char(' ') => {
                                *index = (*index + 1) % options.len()
                            }
                            _ => {}
                        },
                        _ => {}
                    }
                }
            }
        }
        self.refresh_defaults();
        self.refresh_base();
        self.error = None;
        FormEvent::Keep
    }

    fn refresh_defaults(&mut self) {
        let dir = self
            .fields
            .iter()
            .find(|f| f.id == "package_dir")
            .map(Field::value);
        if let (Some(dir), Some(mut defaults)) = (dir, self.publish_defaults_snapshot())
            && self.defaults.as_ref().is_some_and(|d| d.package_dir != dir)
        {
            let previous = self.defaults.clone();
            let edited = defaults.clone();
            defaults.redetect(
                &self.root,
                &dir,
                &self.target.repo,
                self.selected.as_ref(),
                &self.rows,
            );
            let automatic = defaults.clone();
            if let Some(old) = previous {
                macro_rules! preserve {
                    ($($field:ident),*) => { $(if edited.$field != old.$field { defaults.$field = edited.$field; })* };
                }
                preserve!(
                    text_buffer,
                    message_source,
                    message_file,
                    image,
                    filename,
                    zip,
                    replace,
                    delete_old,
                    new_meta
                );
            }
            self.defaults = Some(defaults);
            self.apply_defaults();
            self.defaults = Some(automatic);
        }
    }

    pub(super) fn field_visible(&self, field: &Field) -> bool {
        if self.kind == ActionKind::CreateSpot && field.id == "tracker" {
            return self
                .fields
                .iter()
                .any(|f| f.id == "data_transport" && f.value() == "torrent");
        }
        if self.kind != ActionKind::Export {
            return true;
        }
        let file = self
            .fields
            .iter()
            .find(|f| f.id == "destination")
            .is_none_or(|f| f.value() == "file");
        match field.id {
            "path" => file,
            "post" | "message_source" => !file,
            _ => true,
        }
    }

    fn move_focus(&mut self, forward: bool) {
        let count = self.fields.len() + 2;
        for step in 1..=count {
            let index = if forward {
                (self.focus + step) % count
            } else {
                (self.focus + count - step) % count
            };
            if index >= self.fields.len() || self.field_visible(&self.fields[index]) {
                self.focus = index;
                break;
            }
        }
    }

    pub(super) fn validation_error(
        &self,
        values: &BTreeMap<String, String>,
        lang: UiLang,
    ) -> Option<&'static str> {
        let filled = |k: &str| values.get(k).is_some_and(|s| !s.trim().is_empty());
        match self.kind {
            ActionKind::CreateSpot
                if filled("tracker") && !super::transport::valid_tracker(&values["tracker"]) =>
            {
                Some(lang.tr(
                    "Tracker must be an HTTP, HTTPS or UDP URL",
                    "Трекер должен быть URL HTTP, HTTPS или UDP",
                ))
            }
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
                    "Enter a message or choose a message file",
                    "Введите текст или выберите файл сообщения",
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
        }
    }
    fn submit(&mut self, lang: UiLang) -> FormEvent {
        if let Some(i)=self.fields.iter().position(|f|matches!(&f.kind,FieldKind::Text{value,required:true,..} if value.trim().is_empty())) {
            self.focus=i;self.error=Some(lang.tr("Required field","Обязательное поле").into());return FormEvent::Keep;
        }
        let mut values: BTreeMap<String, String> = self
            .fields
            .iter()
            .filter(|f| self.field_visible(f) && !matches!(f.kind, FieldKind::Message))
            .map(|f| (f.id.to_owned(), f.value()))
            .collect();
        let export_file = self.kind == ActionKind::Export
            && values.get("destination").is_some_and(|v| v == "file");
        if self.kind == ActionKind::Export {
            values.remove(if export_file { "post" } else { "path" });
        }
        if !export_file && let Err(error) = self.message.append_values(&mut values) {
            self.error = Some(error);
            return FormEvent::Keep;
        }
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
        let error = self.validation_error(&values, lang);
        if let Some(msg) = error {
            self.error = Some(msg.into());
            return FormEvent::Keep;
        }
        FormEvent::Submit(self.kind.pending(self.target.clone(), values))
    }

    #[cfg(test)]
    pub(super) fn draw(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        preview: &super::preview::View,
        raw: bool,
    ) {
        self.draw_impl(area, buf, theme, lang, preview, raw, None);
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "render context plus optional hit recorder"
    )]
    fn draw_impl(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        preview: &super::preview::View,
        raw: bool,
        hits: Option<&mut crate::commands::tree::tui::ui::hit_map::HitMap>,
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
            use super::surface::*;
            let label = self.kind.label(lang);
            let title = format!(
                "{}: {label}",
                lang.tr("DANGER ZONE", "ЗОНА ПОВЫШЕННОЙ ОПАСНОСТИ")
            );
            let mut modal = spec(ModalKind::Danger, &title, 88);
            let target = self.target_label();
            let channel = super::safe(&self.target.channel);
            let origin = super::surface::scope(&self.target.scope, lang);
            modal.blocks = vec![
                ModalBlock::KeyValue(vec![
                    (lang.tr("Target", "Цель"), &target),
                    (lang.tr("Channel", "Канал"), &channel),
                    (lang.tr("Scope", "Область"), &origin),
                ]),
                ModalBlock::Warning(scope),
            ];
            modal.buttons = vec![
                button(lang.tr("Cancel", "Отмена")),
                ModalButton {
                    destructive: true,
                    ..button(label)
                },
            ];
            modal.focused_button = usize::from(state.confirmed_selected);
            modal.hint_entries = vec![
                hint("Tab", lang.tr("Select", "Выбрать")),
                hint("Enter", lang.tr("Activate", "Нажать")),
                hint("Esc", lang.tr("Cancel", "Отмена")),
            ];
            let layout = Modal::paint(area, &modal, theme, buf);
            if let Some(hits) = hits {
                hits.block(area);
                for (i, r) in layout.buttons.iter().enumerate() {
                    if usize::from(r.width)
                        >= ratatui_core::text::Line::raw(modal.buttons[i].label).width() + 4
                    {
                        hits.push(
                            *r,
                            crate::commands::tree::tui::ui::hit_map::HitTarget::Danger {
                                prompt: self.prompt,
                                approve: i == 1,
                            },
                        );
                    }
                }
            }
            return;
        }
        if let Some(hits) = hits {
            hits.block(area);
            forms_render::draw_with_hits(self, area, buf, theme, lang, preview, raw, hits);
        } else {
            forms_render::draw(self, area, buf, theme, lang, preview, raw);
        }
        self.message.draw_editor(area, buf, theme, lang);
    }
}

#[cfg(test)]
#[path = "forms_field_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "danger_tests.rs"]
mod danger_tests;

#[cfg(test)]
#[path = "forms_source_tests.rs"]
mod source_tests;

#[path = "forms_mouse.rs"]
mod mouse;

#[cfg(test)]
#[path = "forms_transport_tests.rs"]
mod transport_tests;
