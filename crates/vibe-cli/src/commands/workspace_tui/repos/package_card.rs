//! A pinned package profile. Rendering never loads files or contacts a backend.
use std::path::{Path, PathBuf};

use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use super::{
    actions::{ActionTarget, PendingAction},
    data::{PackageRow, RepoEntry},
    message_source::MessageSource,
};
use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme};

#[path = "package_card_batch.rs"]
mod batch;
#[path = "package_card_render.rs"]
mod render;
#[cfg(test)]
#[path = "package_card_tests.rs"]
mod tests;

pub(super) enum CardEvent {
    Keep,
    Close,
    Install,
    Remove,
    Share,
    Cover,
    Zoom,
    Save(Vec<PendingAction>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dialog {
    Discard,
    Save,
}

pub(super) struct PackageCard {
    repo: RepoEntry,
    package: PackageRow,
    target: ActionTarget,
    root: PathBuf,
    message: MessageSource,
    description: String,
    image: String,
    replace: bool,
    package_dir: String,
    zip: bool,
    delete_old: bool,
    new_meta: bool,
    editing: bool,
    pub(super) tree_link: bool,
    pub(super) tree_key: (String, Option<KeyEvent>),
    pub(super) local_hint: Option<ratatui_core::text::Span<'static>>,
    focus: usize,
    text_edit: Option<super::forms::TextEdit>,
    scroll: u16,
    dialog: Option<Dialog>,
    // Destructive/discard and remote apply both default to cancellation.
    confirm: bool,
    error: Option<String>,
    draft: Option<super::super::tui_store::packs::FileDraft>,
    discarded: bool,
}

impl PackageCard {
    pub(super) fn new(
        repo: RepoEntry,
        package: PackageRow,
        mut target: ActionTarget,
        package_dir: PathBuf,
    ) -> Self {
        // Never allow a later selection change to redirect a card action.
        // target.repo is the raw declaration alias, not its sanitized display label.
        target.coordinate = Some(format!(
            "{}/{}@{}",
            package.group, package.name, package.version
        ));
        target.scope = repo.source_scope.clone();
        target.is_spot = matches!(
            repo.kind,
            super::data::RepoKind::SpotRaw
                | super::data::RepoKind::SpotPlain
                | super::data::RepoKind::SpotEncrypted
        );
        target.registry_identity = repo
            .registry
            .as_ref()
            .and_then(super::actions::registry_identity);
        let mut message = MessageSource::new(package.description.clone());
        message.set_base_dir(package_dir.clone());
        Self {
            description: package.description.clone(),
            package_dir: package_dir.to_string_lossy().into_owned(),
            root: package_dir,
            repo,
            package,
            target,
            message,
            image: String::new(),
            replace: false,
            zip: false,
            delete_old: false,
            new_meta: false,
            editing: false,
            tree_link: false,
            tree_key: (
                "g".into(),
                Some(KeyEvent::new(KeyCode::Char('g'), KeyModifiers::NONE)),
            ),
            local_hint: None,
            focus: 0,
            text_edit: None,
            scroll: 0,
            dialog: None,
            confirm: false,
            error: None,
            draft: None,
            discarded: false,
        }
    }

    pub(super) fn package_ref(&self) -> Option<super::super::tui_store::packs::PackageRef> {
        let reference = super::super::tui_store::packs::PackageRef {
            repo: self.target.repo.clone(),
            scope: self.target.scope.clone(),
            registry_identity: self.target.registry_identity.clone()?,
            group: self.package.group.clone(),
            name: self.package.name.clone(),
            version: self.package.version.clone(),
        };
        reference.valid().then_some(reference)
    }

    pub(super) fn set_draft(&mut self, draft: super::super::tui_store::packs::FileDraft) {
        self.draft = Some(draft);
    }

    pub(super) fn discarded(&self) -> bool {
        self.discarded
    }

    /// Only dedicated file controls cross the persistence boundary, never editor buffers.
    pub(super) fn file_draft(&self) -> super::super::tui_store::packs::FileDraft {
        use super::message_source::MessageMode;
        let resolve = |raw: &str| (!raw.trim().is_empty()).then(|| self.root.join(raw));
        let mut files = if self.editing {
            super::super::tui_store::packs::FileDraft {
                cover: resolve(&self.image),
                caption: (self.message.mode == MessageMode::File)
                    .then(|| resolve(&self.message.file_path))
                    .flatten(),
            }
        } else {
            self.draft.clone().unwrap_or_default()
        };
        files.sanitize();
        files
    }

    fn restore_draft(&mut self) {
        let Some(mut files) = self.draft.take() else {
            return;
        };
        files.sanitize();
        if let Some(path) = files.cover
            && crate::commands::tg_message::validate_image_file(&path, false).is_ok()
        {
            self.image = path.to_string_lossy().into_owned();
        }
        if let Some(path) = files.caption {
            let mut message = MessageSource::new(self.package.description.clone());
            message.set_base_dir(self.root.clone());
            message.file_path = path.to_string_lossy().into_owned();
            message.mode = super::message_source::MessageMode::File;
            if message.append_values(&mut Default::default()).is_ok() {
                self.message = message;
            }
        }
    }

    pub(super) fn in_view(&self) -> bool {
        !self.editing && self.dialog.is_none()
    }
    pub(super) fn clean_local_view(&self) -> bool {
        self.in_view() && !self.dirty()
    }
    pub(super) fn target(&self) -> &ActionTarget {
        &self.target
    }
    pub(super) fn package(&self) -> &PackageRow {
        &self.package
    }
    pub(super) fn repo(&self) -> &RepoEntry {
        &self.repo
    }
    pub(super) fn preview_path(&self) -> Option<&str> {
        (!self.image.trim().is_empty()).then_some(self.image.as_str())
    }
    pub(super) fn preview_root(&self) -> &Path {
        &self.root
    }
    fn writable(&self) -> bool {
        self.target.is_spot
            && matches!(self.repo.source_scope.as_str(), "user" | "global")
            && self.repo.registry.is_some()
            && self.package.repo == self.repo.name
    }
    fn caption_changed(&self) -> bool {
        use super::message_source::MessageMode;
        match self.message.mode {
            MessageMode::Text => self.message.text_buffer != self.package.description,
            MessageMode::File => !self.message.file_path.trim().is_empty(),
        }
    }
    fn changes(&self, lang: UiLang) -> Vec<String> {
        let mut changes = Vec::new();
        if self.caption_changed() {
            changes.push(
                lang.tr("Update post caption", "Изменить подпись поста")
                    .into(),
            );
        }
        if self.description != self.package.description {
            changes.push(
                lang.tr("Update META description", "Изменить описание META")
                    .into(),
            );
        }
        if !self.image.is_empty() {
            changes.push(lang.tr("Update cover image", "Изменить обложку").into());
        }
        if self.replace {
            changes.push(format!(
                "{}: {}",
                lang.tr("Replace archive from", "Заменить архив из"),
                super::safe(&self.package_dir)
            ));
        }
        if self.new_meta {
            changes.push(
                lang.tr("Publish new META post", "Опубликовать новый пост META")
                    .into(),
            );
        }
        changes
    }
    fn dirty(&self) -> bool {
        !self.changes(UiLang::En).is_empty()
            || self.message.text_buffer != self.package.description
            || !self.message.file_path.is_empty()
            || self.zip
            || self.delete_old
    }
    fn fields(&self) -> usize {
        if self.replace { 10 } else { 7 }
    }
    fn save_focus(&self) -> usize {
        self.fields() - 2
    }

    pub(super) fn handle(&mut self, key: KeyEvent, lang: UiLang) -> CardEvent {
        if key.kind != KeyEventKind::Press {
            return CardEvent::Keep;
        }
        if self.dialog.is_some() {
            return self.handle_dialog(key, lang);
        }
        if self.message.editor_active() {
            self.message.handle(key, lang);
            return CardEvent::Keep;
        }
        if self.editing {
            let value = match self.focus {
                1 => Some(&mut self.description),
                2 => Some(&mut self.image),
                4 if self.replace => Some(&mut self.package_dir),
                _ => None,
            };
            if let Some(value) = value
                && super::forms::edit_text(value, &mut self.text_edit, key)
            {
                self.error = None;
                return CardEvent::Keep;
            }
            if self.focus == 0 && self.message.handle(key, lang) {
                return CardEvent::Keep;
            }
        }
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        if key.code == KeyCode::Esc || (control && key.code == KeyCode::Char('w')) {
            if self.dirty() {
                self.dialog = Some(Dialog::Discard);
                self.confirm = false;
                return CardEvent::Keep;
            }
            if self.editing {
                self.editing = false;
                return CardEvent::Keep;
            }
            return CardEvent::Close;
        }
        if !self.editing {
            return match key.code {
                KeyCode::Char('e') if self.writable() => {
                    self.restore_draft();
                    self.discarded = false;
                    self.focus = 0;
                    self.editing = true;
                    CardEvent::Keep
                }
                KeyCode::Char('I') => CardEvent::Install,
                KeyCode::Char('d') | KeyCode::Delete if self.writable() => CardEvent::Remove,
                KeyCode::Char('s') if !control => CardEvent::Share,
                KeyCode::Char('v') => CardEvent::Cover,
                KeyCode::Char('V') => CardEvent::Zoom,
                KeyCode::Down | KeyCode::PageDown => {
                    self.scroll = self.scroll.saturating_add(1);
                    CardEvent::Keep
                }
                KeyCode::Up | KeyCode::PageUp => {
                    self.scroll = self.scroll.saturating_sub(1);
                    CardEvent::Keep
                }
                _ => CardEvent::Keep,
            };
        }
        if self.focus == self.save_focus() && key.code == KeyCode::Enter {
            self.request_save(lang);
            return CardEvent::Keep;
        }
        if self.focus == self.save_focus() + 1 && key.code == KeyCode::Enter {
            if self.dirty() {
                self.dialog = Some(Dialog::Discard);
                self.confirm = false;
            } else {
                self.editing = false;
            }
            return CardEvent::Keep;
        }
        match key.code {
            KeyCode::Up | KeyCode::BackTab => {
                self.focus = (self.focus + self.fields() - 1) % self.fields()
            }
            KeyCode::Tab if key.modifiers.contains(KeyModifiers::SHIFT) => {
                self.focus = (self.focus + self.fields() - 1) % self.fields()
            }
            KeyCode::Down | KeyCode::Tab => self.focus = (self.focus + 1) % self.fields(),
            _ if self.focus == 0 => {
                self.message.handle(key, lang);
            }
            _ => self.edit_field(key),
        }
        self.error = None;
        CardEvent::Keep
    }

    fn edit_field(&mut self, key: KeyEvent) {
        let toggle = matches!(
            key.code,
            KeyCode::Left | KeyCode::Right | KeyCode::Enter | KeyCode::Char(' ')
        );
        let new_meta_focus = if self.replace { 7 } else { 4 };
        if self.focus == 3 && toggle {
            self.replace = !self.replace;
            return;
        }
        if self.focus == new_meta_focus && toggle {
            self.new_meta = !self.new_meta;
            return;
        }
        if self.replace && self.focus == 5 && toggle {
            self.zip = !self.zip;
            return;
        }
        if self.replace && self.focus == 6 && toggle {
            self.delete_old = !self.delete_old;
        }
    }

    fn request_save(&mut self, lang: UiLang) {
        match self.build_batch(lang) {
            Ok(actions) if !actions.is_empty() => {
                self.dialog = Some(Dialog::Save);
                self.confirm = false;
                self.error = None;
            }
            Ok(_) => {
                self.error = Some(
                    lang.tr("No changes to apply", "Нет изменений для сохранения")
                        .into(),
                )
            }
            Err(error) => self.error = Some(error),
        }
    }

    fn handle_dialog(&mut self, key: KeyEvent, lang: UiLang) -> CardEvent {
        match key.code {
            KeyCode::Esc => {
                self.dialog = None;
                self.confirm = false;
            }
            KeyCode::Left | KeyCode::Right | KeyCode::Tab | KeyCode::BackTab => {
                self.confirm = !self.confirm
            }
            KeyCode::Enter if !self.confirm => self.dialog = None,
            KeyCode::Enter => {
                let dialog = self.dialog.take();
                self.confirm = false;
                if dialog == Some(Dialog::Discard) {
                    self.discarded = true;
                    self.draft = None;
                    if self.editing {
                        self.description = self.package.description.clone();
                        self.message = MessageSource::new(self.package.description.clone());
                        self.message.set_base_dir(self.root.clone());
                        self.image.clear();
                        self.replace = false;
                        self.zip = false;
                        self.delete_old = false;
                        self.new_meta = false;
                        self.text_edit = None;
                        self.editing = false;
                        return CardEvent::Keep;
                    }
                    return CardEvent::Close;
                }
                // Revalidate after confirmation, without discarding the draft.
                match self.build_batch(lang) {
                    Ok(actions) if !actions.is_empty() => return CardEvent::Save(actions),
                    Err(error) => self.error = Some(error),
                    _ => {}
                }
            }
            _ => {}
        }
        CardEvent::Keep
    }

    pub(super) fn draw_editor_overlay(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
    ) -> bool {
        self.message.draw_editor(area, buf, theme, lang)
    }

    pub(super) fn editor_mouse(
        &mut self,
        event: ratatui_crossterm::crossterm::event::MouseEvent,
    ) -> bool {
        self.message.handle_editor_mouse(event)
    }

    #[cfg(test)]
    pub(super) fn draw(
        &mut self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        preview: &super::preview::View,
    ) {
        if self.message.draw_editor(area, buf, theme, lang) {
            return;
        }
        render::draw(self, area, buf, theme, lang, preview);
    }
}

#[path = "package_card_mouse.rs"]
mod mouse;
