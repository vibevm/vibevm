//! Area and package publish preferences; callers own scope and persistence.
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{theme::Theme, ui::Window},
    workspace_tui::tui_store::contrib::{PublishSettings, PublishTarget},
};
use ratatui_core::{buffer::Buffer, layout::Rect, text::Line};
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
        self.caption.validate(&self.base_dir)?;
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
        let inner = Window::centered(
            area,
            buf,
            Line::from(lang.tr("Publish settings", "Настройки публикации")),
            area.width.saturating_sub(4).min(110),
            area.height.saturating_sub(2).min(30),
            theme,
        );
        if inner.is_empty() {
            return;
        }
        let inner = inner.inner(ratatui_core::layout::Margin::new(2, 1));
        let preview_width = if inner.width >= 76 {
            inner.width / 3
        } else {
            0
        };
        let form_width = inner.width.saturating_sub(preview_width);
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
        let rows = vec![
            format!(
                "{}: {}",
                lang.tr("Target type", "Тип цели"),
                ["Spot", "Local path", "Configured Git"][self.target_kind]
            ),
            format!(
                "{}: {}",
                lang.tr("Alias / path", "Алиас / путь"),
                self.target_value
            ),
            format!(
                "{}: {}",
                lang.tr(
                    "Enter: Add · Delete: remove last",
                    "Enter: добавить · Delete: удалить последнюю"
                ),
                targets
            ),
            format!(
                "{}: {}",
                lang.tr("Suggested · Enter: add", "Предложение · Enter: добавить"),
                suggestion
            ),
            toggle(lang.tr("Replace", "Заменять"), self.settings.replace),
            toggle(
                lang.tr("Delete old", "Удалять старые"),
                self.settings.delete_old,
            ),
            toggle("ZIP", self.settings.zip),
            toggle(lang.tr("New META", "Новый META"), self.settings.new_meta),
            format!(
                "{}: {}",
                lang.tr("Cover file", "Файл обложки"),
                self.settings.image
            ),
            String::new(),
            format!(
                "{}: {}",
                lang.tr("Min delay ms", "Мин. задержка мс"),
                self.min_ms
            ),
            format!(
                "{}: {}",
                lang.tr("Max delay ms", "Макс. задержка мс"),
                self.max_ms
            ),
            lang.tr(
                "[ OK ] · Enter: save settings",
                "[ OK ] · Enter: сохранить настройки",
            )
            .into(),
            lang.tr(
                "[ Cancel ] · Esc: cancel · Tab: next",
                "[ Отмена ] · Esc: отмена · Tab: далее",
            )
            .into(),
        ];
        // Keep focused rows visible even in a short terminal. Caption occupies two rows.
        let start = self
            .focus
            .saturating_sub(usize::from(inner.height.saturating_sub(4) / 2));
        let mut y = inner.y;
        for (index, row) in rows.iter().enumerate().skip(start) {
            if y >= inner.bottom().saturating_sub(1) {
                break;
            }
            let rect = Rect::new(
                inner.x,
                y,
                form_width,
                2.min(inner.bottom().saturating_sub(y)),
            );
            if index == 9 {
                self.caption
                    .draw(rect, buf, theme, lang, self.focus == index);
                y = y.saturating_add(3);
            } else {
                let clean: String = row.chars().filter(|c| !c.is_control()).collect();
                buf.set_stringn(
                    inner.x,
                    y,
                    clean,
                    usize::from(form_width),
                    if self.focus == index {
                        theme.selection()
                    } else {
                        theme.text()
                    },
                );
                y = y.saturating_add(2);
            }
        }
        if preview_width > 0 {
            self.preview.draw(
                Rect::new(
                    inner.x + form_width,
                    inner.y,
                    preview_width,
                    inner.height.saturating_sub(2),
                ),
                buf,
                theme,
                lang,
            );
        }
        if let Some(error) = &self.error {
            buf.set_stringn(
                inner.x,
                inner.bottom() - 1,
                error,
                usize::from(inner.width),
                theme.dim(),
            );
        }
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

fn toggle(label: &str, value: bool) -> String {
    format!("[{}] {label}", if value { "x" } else { " " })
}
fn target_label(target: &PublishTarget) -> String {
    match target {
        PublishTarget::Spot { alias } => format!("Spot:{alias}"),
        PublishTarget::Local { path } => format!("Local:{path}"),
        PublishTarget::Git { alias } => format!("Git:{alias}"),
    }
}
