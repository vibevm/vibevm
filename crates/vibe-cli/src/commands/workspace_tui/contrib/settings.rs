#![deny(unsafe_code)]
//! Area and package publish preferences; callers own scope and persistence.
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::system::{form::Form, modal::*},
    },
    workspace_tui::tui_store::contrib::{PublishSettings, PublishTarget},
};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::path::PathBuf;

#[path = "settings_message.rs"]
mod message;
#[path = "settings_preview.rs"]
mod preview;
#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;

/// Never serialize this value: inline captions are memory-only drafts.
pub(crate) struct SettingsDraft {
    pub settings: PublishSettings,
    pub inline_text: String,
}

pub(crate) enum SettingsEvent {
    Keep,
    Cancel,
    Save(SettingsDraft),
}

pub(crate) struct SettingsEditor {
    settings: PublishSettings,
    base_dir: PathBuf,
    suggestions: Vec<PublishTarget>,
    suggestion: usize,
    target_kind: usize,
    target_value: String,
    caption: message::Caption,
    min_ms: String,
    max_ms: String,
    focus: usize,
    error: Option<String>,
    preview: preview::CoverPreview,
}

const FIELD_COUNT: usize = 14;

impl SettingsEditor {
    pub(crate) fn new(
        mut settings: PublishSettings,
        base_dir: PathBuf,
        suggestions: Vec<PublishTarget>,
    ) -> Self {
        settings.sanitize();
        if settings.targets.is_empty() && !settings.target_alias.is_empty() {
            settings.targets.push(PublishTarget::Spot {
                alias: settings.target_alias.clone(),
            });
        }
        let caption = message::Caption::new(settings.message_source, settings.message_file.clone());
        let mut editor = Self {
            min_ms: settings.min_ms.to_string(),
            max_ms: settings.max_ms.to_string(),
            settings,
            base_dir,
            suggestions: suggestions
                .into_iter()
                .filter(PublishTarget::is_safe)
                .collect(),
            suggestion: 0,
            target_kind: 0,
            target_value: String::new(),
            caption,
            focus: 0,
            error: None,
            preview: preview::CoverPreview::default(),
        };
        editor.refresh_preview();
        editor
    }

    pub(crate) fn with_inline_text(mut self, text: String) -> Self {
        self.caption.inline = text;
        self
    }

    /// Call on the event-loop tick, including when no key is pressed; never from draw.
    pub(crate) fn refresh_preview(&mut self) -> bool {
        let path =
            (!self.settings.image.is_empty()).then(|| self.base_dir.join(&self.settings.image));
        self.preview.refresh(path)
    }

    pub(crate) fn handle(&mut self, key: KeyEvent, lang: UiLang) -> SettingsEvent {
        if key.kind == KeyEventKind::Release {
            return SettingsEvent::Keep;
        }
        if self.caption.editing() {
            self.caption.handle(key, &self.base_dir, lang);
            return SettingsEvent::Keep;
        }
        if key.code == KeyCode::Esc
            || (key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('w'))
        {
            return SettingsEvent::Cancel;
        }
        if key.code == KeyCode::Enter {
            if self.focus == 12 {
                return self.submit();
            }
            if self.focus == 13 {
                return SettingsEvent::Cancel;
            }
        }
        self.error = None;
        match key.code {
            KeyCode::Tab | KeyCode::Down if !key.modifiers.contains(KeyModifiers::SHIFT) => {
                self.focus = (self.focus + 1) % FIELD_COUNT;
            }
            KeyCode::BackTab | KeyCode::Up | KeyCode::Tab => {
                self.focus = (self.focus + FIELD_COUNT - 1) % FIELD_COUNT;
            }
            _ => self.edit_field(key, lang),
        }
        self.refresh_preview();
        SettingsEvent::Keep
    }

    fn edit_field(&mut self, key: KeyEvent, lang: UiLang) {
        let switch = matches!(
            key.code,
            KeyCode::Left | KeyCode::Right | KeyCode::Char(' ') | KeyCode::Enter
        );
        match self.focus {
            0 if switch => {
                self.target_kind =
                    (self.target_kind + if key.code == KeyCode::Left { 2 } else { 1 }) % 3;
            }
            1 => edit_text(&mut self.target_value, key),
            2 if key.code == KeyCode::Enter => self.add_target(),
            2 if matches!(key.code, KeyCode::Backspace | KeyCode::Delete) => {
                self.settings.targets.pop();
            }
            3 if !self.suggestions.is_empty() => {
                if switch && key.code != KeyCode::Enter {
                    self.suggestion = (self.suggestion
                        + if key.code == KeyCode::Left {
                            self.suggestions.len() - 1
                        } else {
                            1
                        })
                        % self.suggestions.len();
                } else if key.code == KeyCode::Enter {
                    let target = self.suggestions[self.suggestion].clone();
                    if !self.settings.targets.contains(&target) {
                        self.settings.targets.push(target);
                    }
                }
            }
            4 if switch => self.settings.replace = !self.settings.replace,
            5 if switch => self.settings.delete_old = !self.settings.delete_old,
            6 if switch => self.settings.zip = !self.settings.zip,
            7 if switch => self.settings.new_meta = !self.settings.new_meta,
            8 => edit_text(&mut self.settings.image, key),
            9 => {
                self.caption.handle(key, &self.base_dir, lang);
            }
            10 => edit_text(&mut self.min_ms, key),
            11 => edit_text(&mut self.max_ms, key),
            _ => {}
        }
    }

    fn add_target(&mut self) {
        let value = self.target_value.trim().to_owned();
        let target = match self.target_kind {
            1 => PublishTarget::Local { path: value },
            2 => PublishTarget::Git { alias: value },
            _ => PublishTarget::Spot { alias: value },
        };
        if !target.is_safe() {
            self.error = Some("Use a safe local path or alias, never a URL or credentials".into());
        } else if matches!(&target, PublishTarget::Git { .. })
            && !self.suggestions.contains(&target)
        {
            self.error = Some("Git target must be a configured registry alias".into());
        } else if !self.settings.targets.contains(&target) {
            self.settings.targets.push(target);
            self.target_value.clear();
        }
    }

    fn submit(&mut self) -> SettingsEvent {
        match self.validate() {
            Ok(settings) => SettingsEvent::Save(SettingsDraft {
                settings,
                inline_text: self.caption.inline.clone(),
            }),
            Err(error) => {
                self.error = Some(error);
                SettingsEvent::Keep
            }
        }
    }

    fn validate(&self) -> Result<PublishSettings, String> {
        let settings = self.valid_fields()?;
        self.caption.validate(&self.base_dir)?;
        Ok(settings)
    }
    fn valid_fields(&self) -> Result<PublishSettings, String> {
        if !self.target_value.trim().is_empty() {
            return Err("Add the typed target with Enter before saving".into());
        }
        let mut settings = self.settings.clone();
        if settings.targets.is_empty() {
            return Err("Choose at least one publish target".into());
        }
        if settings.targets.len() > 32 {
            return Err("At most 32 publish targets are supported".into());
        }
        if settings.delete_old && !settings.replace {
            return Err("Delete old requires Replace".into());
        }
        settings.min_ms = self
            .min_ms
            .parse()
            .map_err(|_| "Minimum delay must be an integer")?;
        settings.max_ms = self
            .max_ms
            .parse()
            .map_err(|_| "Maximum delay must be an integer")?;
        if settings.min_ms > settings.max_ms || settings.max_ms > 60_000 {
            return Err("Delay bounds must be ordered within 0..60000 ms".into());
        }
        settings.message_source = self.caption.mode;
        settings.message_file = self.caption.file.clone();
        let original = settings.clone();
        settings.sanitize();
        if settings.targets != original.targets
            || settings.image != original.image
            || settings.message_file != original.message_file
        {
            return Err(
                "Unsafe target or file reference; URLs and credentials cannot be stored".into(),
            );
        }
        if self.caption.mode
            == crate::commands::workspace_tui::tui_store::contrib::MessageMode::File
            && self.caption.file.is_empty()
        {
            return Err("Choose a caption file or switch to text".into());
        }
        Ok(settings)
    }

    pub(crate) fn editor_mouse(
        &mut self,
        event: ratatui_crossterm::crossterm::event::MouseEvent,
    ) -> bool {
        self.caption.handle_editor_mouse(event)
    }

    pub(crate) fn draw_editor_overlay(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
    ) {
        self.caption.draw_editor(area, buf, theme, lang);
    }

    pub(crate) fn draw(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        use super::widgets::*;
        let targets = self
            .settings
            .targets
            .iter()
            .map(target_label)
            .collect::<Vec<_>>()
            .join(", ");
        let suggestion = self
            .suggestions
            .get(self.suggestion)
            .map(target_label)
            .unwrap_or_else(|| lang.tr("None (offline)", "Нет (офлайн)").into());
        let yes = |v| {
            if v {
                lang.tr("Yes", "Да")
            } else {
                lang.tr("No", "Нет")
            }
        };
        let fields = [
            (
                lang.tr("Target type", "Тип цели"),
                [
                    "Spot",
                    lang.tr("Local path", "Локальный путь"),
                    lang.tr("Configured Git", "Настроенный Git"),
                ][self.target_kind],
            ),
            (
                lang.tr("Alias / path", "Алиас / путь"),
                self.target_value.as_str(),
            ),
            (lang.tr("Targets", "Цели"), targets.as_str()),
            (lang.tr("Suggestion", "Предложение"), suggestion.as_str()),
            (lang.tr("Replace", "Заменять"), yes(self.settings.replace)),
            (
                lang.tr("Delete old", "Удалять старые"),
                yes(self.settings.delete_old),
            ),
            ("ZIP", yes(self.settings.zip)),
            (
                lang.tr("New META", "Новый META"),
                yes(self.settings.new_meta),
            ),
            (
                lang.tr("Cover file", "Файл обложки"),
                self.settings.image.as_str(),
            ),
            (
                lang.tr("Description", "Описание"),
                lang.tr("File / Text", "Файл / Текст"),
            ),
            ("", ""),
            (
                lang.tr("Min delay ms", "Мин. задержка мс"),
                self.min_ms.as_str(),
            ),
            (
                lang.tr("Max delay ms", "Макс. задержка мс"),
                self.max_ms.as_str(),
            ),
        ];
        let values = fields.map(|(_, v)| v.chars().filter(|c| !c.is_control()).collect::<String>());
        let fields = fields
            .iter()
            .enumerate()
            .map(|(i, (k, _))| field(k, &values[i], i == self.focus + usize::from(self.focus > 9)))
            .collect::<Vec<_>>();
        let mut blocks = vec![ModalBlock::Fields(fields.clone())];
        if !self.settings.image.is_empty() && area.width >= 84 {
            blocks.push(ModalBlock::Note(lang.tr("Cover preview: choose a local image file to display beside the publish settings.","Превью обложки: выберите локальный файл для просмотра рядом с настройками публикации.")));
        }
        let invalid = self.valid_fields().err();
        if let Some(error) = self.error.as_ref().or(invalid.as_ref()) {
            let ru = match error.as_str() {
                "Add the typed target with Enter before saving" => {
                    "Добавьте введённую цель перед сохранением"
                }
                "Choose at least one publish target" => "Укажите хотя бы одну цель публикации",
                "At most 32 publish targets are supported" => "Разрешено не более 32 целей",
                "Delete old requires Replace" => "Для удаления старых включите замену",
                "Minimum delay must be an integer"
                | "Maximum delay must be an integer"
                | "Delay bounds must be ordered within 0..60000 ms" => {
                    "Проверьте задержки: целые числа от 0 до 60000 мс, минимум не больше максимума"
                }
                "Git target must be a configured registry alias" => "Укажите настроенный алиас Git",
                "Caption must be a UTF-8 file up to 64 KiB" => "Требуется файл UTF-8 до 64 КиБ",
                v if v.contains("aption") => {
                    "Выберите доступный файл подписи или переключитесь на текст"
                }
                _ => "Проверьте цель и путь: ссылки и учётные данные запрещены",
            };
            blocks.push(ModalBlock::Warning(if lang == UiLang::Ru {
                ru
            } else {
                error
            }));
        }
        let save = lang.tr("Save settings", "Сохранить настройки");
        let cancel = lang.tr("Cancel", "Отмена");
        let mut hint_entries = vec![hint("Tab", lang.tr("Next", "Далее")), hint("Esc", cancel)];
        match self.focus {
            2 | 3
                if (self.focus == 2 && !self.target_value.trim().is_empty())
                    || (self.focus == 3 && !self.suggestions.is_empty()) =>
            {
                hint_entries.insert(0, hint("Enter", lang.tr("Add target", "Добавить цель")));
            }
            9 => hint_entries.insert(0, hint("←/→", lang.tr("File/text", "Файл/текст"))),
            12 if invalid.is_none() => hint_entries.insert(0, hint("Enter", save)),
            _ => {}
        }
        if self.focus == 2 && !self.settings.targets.is_empty() {
            hint_entries.push(hint("Delete", lang.tr("Remove last", "Убрать последнюю")));
        }
        let spec = ModalSpec {
            kind: ModalKind::Form,
            title: lang.tr("Publish settings", "Настройки публикации"),
            blocks,
            buttons: vec![
                button(cancel),
                ModalButton {
                    enabled: invalid.is_none(),
                    ..button(save)
                },
            ],
            focused_button: match self.focus {
                12 => 1,
                13 => 0,
                _ => usize::MAX,
            },
            max_width: 110,
            max_height: 30,
            hint_entries,
        };
        let layout = Modal::paint_scrolled(
            area,
            &spec,
            if self.focus >= 12 { usize::MAX } else { 0 },
            theme,
            buf,
        );
        let body = layout.body;
        let preview = if body.width >= 70 && !self.settings.image.is_empty() {
            body.width / 3
        } else {
            0
        };
        let form = Rect {
            width: body.width - preview,
            height: body
                .height
                .min(fields.len().saturating_sub(layout.offset) as u16),
            ..body
        };
        if !form.is_empty() {
            for p in (Rect {
                width: body.width,
                ..form
            })
            .positions()
            {
                buf[p].set_symbol(" ");
            }
            Form::paint(form, &fields[layout.offset..], theme, buf);
            self.preview.draw(
                Rect {
                    x: form.right(),
                    width: preview,
                    ..form
                },
                buf,
                theme,
                lang,
            );
        }
        let caption = if layout.offset <= 9 && 9 - layout.offset < usize::from(form.height) {
            let y = form.y + (9 - layout.offset) as u16;
            Rect {
                y,
                height: 2.min(form.bottom() - y),
                ..form
            }
        } else {
            Rect::default()
        };
        for p in caption.positions() {
            buf[p].set_symbol(" ");
        }
        self.caption
            .draw(caption, buf, theme, lang, self.focus == 9);
        self.caption.draw_editor(area, buf, theme, lang);
    }
}

fn edit_text(value: &mut String, key: KeyEvent) {
    match key.code {
        KeyCode::Backspace => {
            value.pop();
        }
        KeyCode::Char(c)
            if !c.is_control()
                && !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
                && value.len() < 2048 =>
        {
            value.push(c)
        }
        _ => {}
    }
}

fn target_label(target: &PublishTarget) -> String {
    match target {
        PublishTarget::Spot { alias } => format!("Spot:{alias}"),
        PublishTarget::Local { path } => format!("Local:{path}"),
        PublishTarget::Git { alias } => format!("Git:{alias}"),
    }
}
