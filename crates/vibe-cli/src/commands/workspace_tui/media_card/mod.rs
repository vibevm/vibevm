#![deny(unsafe_code)]
use std::{ffi::OsStr, process::Command};

fn local_with(mut present: impl FnMut(&str) -> bool) -> bool {
    !["SSH_CONNECTION", "SSH_TTY", "SSH_CLIENT"]
        .into_iter()
        .any(&mut present)
}

pub(super) fn local() -> bool {
    local_with(|key| std::env::var_os(key).is_some_and(|s| !s.is_empty()))
}

pub(super) fn refusal(ru: bool) -> &'static str {
    if ru {
        "Запуск приложений через SSH недоступен."
    } else {
        "Opening external apps is unavailable over SSH."
    }
}

pub(super) fn open_default(target: &OsStr) -> std::io::Result<()> {
    if !local() {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    let opener = if cfg!(windows) {
        "explorer.exe"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let mut child = Command::new(opener).arg(target).spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[test]
fn ssh_gate_checks_each_marker_without_spawning() {
    assert!(local_with(|_| false));
    for key in ["SSH_CLIENT", "SSH_TTY", "SSH_CONNECTION"] {
        assert!(!local_with(|name| name == key));
    }
    assert_ne!(refusal(true), refusal(false));
}

mod header;
#[cfg(test)]
mod tests;
use super::{
    Buffer, Event, Rect, UiLang, clipboard,
    files_bridge::{options, parent, regular},
};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEventKind, KeyModifiers};
use std::{
    io::Read,
    path::{Path, PathBuf},
};
const LIMIT: u64 = 64 * 1024;

enum Kind {
    Audio,
    Video,
    Image,
    Document,
}
impl Kind {
    fn parse(ext: &str) -> Option<Self> {
        match ext {
            "mp3" | "wav" | "m4a" | "aac" | "ogg" | "oga" | "flac" | "opus" => Some(Self::Audio),
            "mp4" | "m4v" | "mov" | "webm" => Some(Self::Video),
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" => Some(Self::Image),
            "pdf" => Some(Self::Document),
            _ => None,
        }
    }
}
fn size(bytes: u64) -> String {
    let mut value = bytes as f64;
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    for unit in ["KiB", "MiB", "GiB", "TiB", "PiB", "EiB"] {
        value /= 1024.;
        if value < 1024. {
            return format!("{value:.1} {unit}");
        }
    }
    format!("{bytes} B")
}

pub(super) struct Card {
    path: PathBuf,
    kind: Kind,
    ext: String,
    size: String,
    detail: String,
    status: String,
}
impl Card {
    pub(super) fn load(path: &Path) -> anyhow::Result<Option<Self>> {
        let ext = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        let Some(kind) = Kind::parse(&ext) else {
            return Ok(None);
        };
        let path = std::path::absolute(path)?;
        parent(&path)?;
        regular(&path.symlink_metadata()?)?;
        let file = options().read(true).open(&path)?;
        let (len, _) = regular(&file.metadata()?)?;
        let mut prefix = Vec::new();
        file.take(LIMIT).read_to_end(&mut prefix)?;
        let detail = header::detail(&ext, &prefix, len).unwrap_or_else(|| "—".into());
        Ok(Some(Self {
            path,
            kind,
            ext,
            size: size(len),
            detail,
            status: String::new(),
        }))
    }
    pub(super) fn input(&mut self, event: &Event, lang: UiLang, local_session: bool) -> bool {
        self.input_with_copy(event, lang, local_session, |p| {
            clipboard::write_with_lang(p, lang).is_ok()
        })
    }
    fn input_with_copy(
        &mut self,
        event: &Event,
        lang: UiLang,
        local_session: bool,
        copy: impl FnOnce(&str) -> bool,
    ) -> bool {
        let Event::Key(k) = event else { return false };
        if k.kind != KeyEventKind::Press || !KeyModifiers::SHIFT.contains(k.modifiers) {
            return false;
        }
        self.status = match k.code {
            KeyCode::Char('c' | 'C' | 'с' | 'С') => {
                if self.path.to_str().is_some_and(copy) {
                    lang.tr("Path copied", "Путь скопирован")
                } else {
                    lang.tr("Copy failed", "Не удалось скопировать")
                }
            }
            _ if !k.modifiers.is_empty() => return false,
            KeyCode::Esc => return true,
            KeyCode::Enter if !local_session => refusal(lang == UiLang::Ru),
            KeyCode::Enter => {
                if self.path.symlink_metadata().is_ok_and(|m| m.is_file())
                    && open_default(self.path.as_os_str()).is_ok()
                {
                    lang.tr("Opened", "Открыто")
                } else {
                    lang.tr("Cannot open file", "Не удалось открыть файл")
                }
            }
            _ => return false,
        }
        .into();
        false
    }
    pub(super) fn draw(&self, area: Rect, buf: &mut Buffer, lang: UiLang, local_session: bool) {
        let area = area.intersection(buf.area);
        if area.is_empty() {
            return;
        }
        for y in area.top()..area.bottom() {
            for x in area.left()..area.right() {
                buf[(x, y)].reset();
            }
        }
        let name = self
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .replace(char::is_control, "�");
        let kind = match self.kind {
            Kind::Audio => lang.tr("Audio", "Аудио"),
            Kind::Video => lang.tr("Video", "Видео"),
            Kind::Image => lang.tr("Image", "Изображение"),
            Kind::Document => lang.tr("Document", "Документ"),
        };
        let label = match self.kind {
            Kind::Image => lang.tr("Dimensions", "Разрешение"),
            Kind::Document => lang.tr("Version", "Версия"),
            _ => lang.tr("Duration", "Длительность"),
        };
        let mut rows = vec![
            format!("{}: {name}", lang.tr("File", "Файл")),
            format!(
                "{}: {kind} · {}",
                lang.tr("Type", "Тип"),
                self.ext.to_ascii_uppercase()
            ),
            format!("{}: {}", lang.tr("Size", "Размер"), self.size),
            format!("{label}: {}", self.detail),
            lang.tr("C  Copy path", "С  Копировать путь").into(),
        ];
        if local_session {
            rows.push(
                lang.tr(
                    "Enter  Open with default app",
                    "Enter  Открыть в программе по умолчанию",
                )
                .into(),
            );
        }
        rows.push(lang.tr("Esc  Close", "Esc  Закрыть").into());
        rows.push(self.status.clone());
        for (y, row) in (area.top()..area.bottom()).zip(rows) {
            buf.set_stringn(
                area.x,
                y,
                row,
                area.width as usize,
                ratatui_core::style::Style::default(),
            );
        }
    }
}

#[test]
fn svg_card_copies_uppercase_path_without_stealing_modified_keys() {
    use ratatui_crossterm::crossterm::event::KeyEvent;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("icon.svg");
    std::fs::write(&path, "<svg/>").unwrap();
    let mut card = Card::load(&path).unwrap().unwrap();
    assert!(matches!(card.kind, Kind::Image));
    for c in ['C', 'С', 'c', 'с'] {
        for mods in [
            KeyModifiers::NONE,
            KeyModifiers::SHIFT,
            KeyModifiers::CONTROL,
            KeyModifiers::ALT,
        ] {
            let event = Event::Key(KeyEvent::new(KeyCode::Char(c), mods));
            let mut copied = None;
            card.input_with_copy(&event, UiLang::En, false, |p| {
                copied = Some(PathBuf::from(p));
                true
            });
            assert_eq!(
                copied.as_ref(),
                KeyModifiers::SHIFT.contains(mods).then_some(&path)
            );
        }
    }
}
