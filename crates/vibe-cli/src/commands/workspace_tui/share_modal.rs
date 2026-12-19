#![deny(unsafe_code)]
//! Share only explicitly public, validated sources; never retain raw configuration.
use super::clipboard::{self, ClipboardMode};
use super::contrib::widgets::*;
use crate::commands::tree::tui::ui::hit_map::{HitMap, HitTarget};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::system::{modal::*, wrap::wrap_text},
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

#[derive(Debug)]
struct ShareRow {
    slot: u8,
    value: String,
}

pub(super) struct ShareModal {
    rows: Vec<ShareRow>,
    private: bool,
    torrent: bool,
    selected: usize,
    scroll: u16,
    clipboard: ClipboardMode,
    copied: Option<std::time::Instant>,
}

/// The caller must establish that the source is public (and not encrypted).
/// Syntax alone cannot establish that an arbitrary Git repository is public.
pub(super) fn public_source(source: &str) -> Option<String> {
    if source.len() > 512 || source.contains(['?', '#', '%', '@', '\\']) {
        return None;
    }
    if let Some(path) = source.strip_prefix("https://t.me/") {
        if !(2..=32).contains(&path.len())
            || !path.as_bytes().first()?.is_ascii_alphabetic()
            || !path.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || matches!(path.to_ascii_lowercase().as_str(), "c" | "s" | "joinchat")
        {
            return None;
        }
        let canonical = format!("https://t.me/{}", path.to_ascii_lowercase());
        return vibe_registry::spot::social::format_social_telegram_url(&canonical)
            .map(|_| canonical);
    }
    let (host, path) = source.strip_prefix("https://")?.split_once('/')?;
    if !matches!(
        host,
        "github.com" | "gitlab.com" | "codeberg.org" | "bitbucket.org"
    ) {
        return None;
    }
    let parts: Vec<_> = path.split('/').collect();
    if parts.len() != 2 || parts.iter().any(|s| !atom(s, 100)) {
        return None;
    }
    Some(source.to_owned())
}

fn atom(s: &str, max: usize) -> bool {
    !s.is_empty()
        && s.len() <= max
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        && s != "."
        && s != ".."
}

fn coordinate(s: &str) -> bool {
    let Some((package, version)) = s.split_once('@') else {
        return false;
    };
    let Some((group, name)) = package.split_once('/') else {
        return false;
    };
    atom(group, 128) && atom(name, 128) && atom(version, 64)
}

impl ShareModal {
    /// A magnet shares only a validated content hash, never arbitrary URI fields.
    pub(super) fn torrent(hash: &str, magnet: &str) -> Self {
        let mut modal = Self::new(None, None);
        modal.torrent = true;
        modal.private = false;
        if vibe_registry::spot::torrent::config::validate_info_hash(hash).is_err() {
            return modal;
        }
        let safe = crate::commands::torrent_output::safe_magnet(magnet);
        let prefix = format!("magnet:?xt=urn:btih:{hash}");
        let magnet = if safe == prefix || safe.starts_with(&format!("{prefix}&")) {
            safe
        } else {
            prefix
        };
        modal.rows = vec![
            ShareRow {
                slot: 1,
                value: magnet,
            },
            ShareRow {
                slot: 2,
                value: hash.to_owned(),
            },
            ShareRow {
                slot: 3,
                value: format!("vibe torrent seed --infohash {hash}"),
            },
        ];
        modal
    }

    pub(super) fn repository(alias: &str, source: Option<&str>) -> Self {
        let public = source.and_then(public_source);
        let command = atom(alias, 128).then(|| match &public {
            Some(url) if url.starts_with("https://t.me/") => {
                format!("vibe registry spot add {alias} {url}")
            }
            Some(url) => format!("vibe registry add {alias} {url}"),
            None => format!("vibe registry spot export-access {alias} access.zip --zip"),
        });
        Self::new(public, command)
    }

    /// `message_id` must come from the same verified public channel's package entry.
    /// A missing ID means there is no verified public package post to share.
    pub(super) fn package(coord: &str, source: Option<&str>, message_id: Option<i64>) -> Self {
        let public = source.and_then(public_source).and_then(|url| {
            if url.starts_with("https://t.me/") {
                message_id
                    .filter(|id| *id > 0)
                    .map(|id| format!("{url}/{id}"))
            } else {
                Some(url)
            }
        });
        let command = coordinate(coord).then(|| format!("vibe install {coord}"));
        Self::new(public, command)
    }

    fn new(public: Option<String>, command: Option<String>) -> Self {
        let private = public.is_none();
        let mut rows = Vec::new();
        if let Some(url) = public {
            let social = vibe_registry::spot::social::format_social_telegram_url(&url)
                .unwrap_or_else(|| url.clone());
            rows.push(ShareRow {
                slot: 1,
                value: url,
            });
            rows.push(ShareRow {
                slot: 2,
                value: social,
            });
        }
        if let Some(command) = command {
            rows.push(ShareRow {
                slot: 3,
                value: command,
            });
        }
        Self {
            rows,
            private,
            torrent: false,
            selected: 0,
            scroll: 0,
            clipboard: ClipboardMode::current(),
            copied: None,
        }
    }

    /// Returns true only when the modal should close. No copy on key repeats.
    pub(super) fn handle(&mut self, key: KeyEvent, _lang: UiLang) -> bool {
        self.handle_with(key, clipboard::copy)
    }

    fn handle_with(
        &mut self,
        key: KeyEvent,
        copy: impl FnOnce(&str, ClipboardMode) -> Result<(), ()>,
    ) -> bool {
        if key.kind != KeyEventKind::Press {
            return false;
        }
        if key.code == KeyCode::Esc {
            return true;
        }
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return false;
        }
        let do_copy = match key.code {
            KeyCode::Up | KeyCode::BackTab => {
                self.scroll = 0;
                self.selected = self.selected.saturating_sub(1);
                false
            }
            KeyCode::Down | KeyCode::Tab => {
                self.scroll = 0;
                self.selected = (self.selected + 1).min(self.rows.len().saturating_sub(1));
                false
            }
            KeyCode::PageUp => {
                self.scroll = self.scroll.saturating_sub(5);
                false
            }
            KeyCode::PageDown => {
                self.scroll = self.scroll.saturating_add(5);
                false
            }
            KeyCode::Char(c @ '1'..='3') => {
                if let Some(i) = self.rows.iter().position(|r| r.slot == c as u8 - b'0') {
                    self.selected = i;
                    true
                } else {
                    false
                }
            }
            KeyCode::Enter | KeyCode::Char('c') => true,
            _ => false,
        };
        if do_copy
            && self.clipboard != ClipboardMode::Unavailable
            && let Some(row) = self.rows.get(self.selected)
        {
            if copy(&row.value, self.clipboard).is_ok() {
                self.copied = Some(std::time::Instant::now());
            } else {
                self.clipboard = ClipboardMode::Unavailable;
                self.copied = None;
            }
        }
        false
    }

    #[cfg(test)]
    pub(super) fn draw(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        self.draw_with_hits(area, buf, theme, lang, &mut HitMap::default());
    }

    pub(super) fn draw_with_hits(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        hits: &mut HitMap,
    ) {
        hits.push(area, HitTarget::Key(KeyCode::Esc, KeyModifiers::NONE));
        let enabled = self.clipboard != ClipboardMode::Unavailable && !self.rows.is_empty();
        let note = if self
            .copied
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(2))
        {
            lang.tr("Copied!", "Скопировано!")
        } else if self.rows.is_empty() {
            lang.tr("No public link", "Нет публичной ссылки")
        } else {
            match self.clipboard {
                ClipboardMode::Unavailable => lang.tr(
                    "Clipboard unavailable - copy text manually",
                    "Буфер обмена недоступен - скопируйте текст вручную",
                ),
                ClipboardMode::Osc52 => lang.tr(
                    "OSC 52 request (terminal may deny)",
                    "Запрос OSC 52 (терминал может отклонить)",
                ),
                _ => "",
            }
        };
        let labels = self
            .rows
            .iter()
            .map(|row| {
                let label = match (self.torrent, row.slot) {
                    (true, 1) => lang.tr("Magnet URI", "Magnet-ссылка"),
                    (true, 2) => "InfoHash",
                    (_, 1) => lang.tr("Regular link", "Обычная ссылка"),
                    (_, 2) => lang.tr("Social-friendly link", "Социальная ссылка"),
                    _ => lang.tr("CLI command", "CLI-команда"),
                };
                let button = match self.clipboard {
                    ClipboardMode::Local => lang.tr("[Copy]", "[Копировать]"),
                    ClipboardMode::Osc52 => lang.tr("[Copy (OSC 52)]", "[Копировать (OSC 52)]"),
                    ClipboardMode::Unavailable => "",
                };
                format!("[{}] {label} {button}", row.slot)
            })
            .collect::<Vec<_>>();
        let mut hint_entries = vec![
            hint("Esc", lang.tr("Close", "Закрыть")),
            hint("PgUp/PgDn", lang.tr("Scroll", "Прокрутка")),
        ];
        if enabled {
            hint_entries.insert(0, hint("Enter/c", lang.tr("Copy", "Копировать")));
            hint_entries.push(hint("↑/↓", lang.tr("Select", "Выбор")));
        }
        let mut blocks = vec![ModalBlock::Heading(if self.torrent {
            lang.tr("Torrent sharing", "Поделиться торрентом")
        } else {
            lang.tr("Safe shareable links", "Безопасные ссылки")
        })];
        if !note.is_empty() {
            blocks.push(ModalBlock::Note(note));
        }
        if self.private {
            blocks.push(ModalBlock::Paragraph(lang.tr("Private / no verified public link. No invites displayed. [x] Export access file from repository actions.","Закрытый / нет проверенной публичной ссылки. Приглашения скрыты. [x] Экспорт файла доступа в действиях репозитория.")));
        }
        let mut spec = ModalSpec {
            kind: ModalKind::List,
            title: lang.tr("Share", "Поделиться"),
            blocks,
            buttons: vec![],
            focused_button: 0,
            max_width: 92,
            max_height: 26,
            hint_entries,
        };
        // Measure the actual air budget before breaking long public values into selectable pages.
        let prefix = spec.blocks.len();
        for (row, label) in self.rows.iter().zip(&labels) {
            spec.blocks.push(ModalBlock::Heading(label));
            spec.blocks.push(ModalBlock::Paragraph(&row.value));
        }
        let width = usize::from(Modal::measure(area, &spec, theme).body.width);
        if width == 0 {
            return;
        }
        spec.blocks.truncate(prefix);
        let mut lines = Vec::new();
        let mut actions = Vec::new();
        for (i, (row, label)) in self.rows.iter().zip(&labels).enumerate() {
            actions.push((lines.len(), i));
            lines.push(label.clone());
            lines.extend(wrap_text(&row.value, width));
        }
        spec.blocks.push(ModalBlock::ListRows(
            lines
                .iter()
                .enumerate()
                .map(|(index, label)| ListRow {
                    label,
                    active: self.scroll == 0
                        && actions.get(self.selected).is_some_and(|a| a.0 == index),
                })
                .collect(),
        ));
        let layout = Modal::paint_scrolled(area, &spec, self.scroll.into(), theme, buf);
        hits.block(layout.outer);
        if enabled {
            for (idx, rect) in layout.items {
                if let Some(&(_, i)) = actions.iter().find(|a| a.0 == idx) {
                    let slot = self.rows[i].slot;
                    hits.push(
                        rect,
                        HitTarget::Key(KeyCode::Char(char::from(b'0' + slot)), KeyModifiers::NONE),
                    );
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "share_modal/tests.rs"]
mod tests;
