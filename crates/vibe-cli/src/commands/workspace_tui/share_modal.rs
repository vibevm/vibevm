//! Share only explicitly public, validated sources; never retain raw configuration.
use super::clipboard::{self, ClipboardMode};
use crate::commands::tree::tui::ui::hit_map::{HitMap, HitTarget};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::{SectionHeader, Window},
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect, text::Line, widgets::Widget};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui_widgets::paragraph::{Paragraph, Wrap};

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
                self.selected = self.selected.saturating_sub(1);
                false
            }
            KeyCode::Down | KeyCode::Tab => {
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
        let inner = Window::centered(
            area,
            buf,
            Line::styled(lang.tr(" Share ", " Поделиться "), theme.title()),
            area.width.min(92),
            area.height.min(26),
            theme,
        );
        hits.block(
            Rect::new(
                inner.x.saturating_sub(1),
                inner.y.saturating_sub(1),
                inner.width.saturating_add(2),
                inner.height.saturating_add(2),
            )
            .intersection(area),
        );
        if inner.height < 3 || inner.width == 0 {
            return;
        }
        SectionHeader::new(if self.torrent {
            lang.tr("Torrent sharing", "Поделиться торрентом")
        } else {
            lang.tr("Safe shareable links", "Безопасные ссылки")
        })
        .render(Rect { height: 1, ..inner }, buf, theme);
        let mut lines = Vec::new();
        if self.private {
            lines.push(Line::styled(
                lang.tr(
                    "Private / no verified public link",
                    "Закрытый / нет проверенной публичной ссылки",
                ),
                theme.title(),
            ));
            lines.push(Line::raw(lang.tr(
                "No invites displayed. [x] Export access file from repository actions.",
                "Инвайты скрыты. [x] Экспорт файла доступа в действиях репозитория.",
            )));
        }
        let mut copy_lines = Vec::new();
        for (i, row) in self.rows.iter().enumerate() {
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
            copy_lines.push((lines.len(), row.slot));
            lines.push(Line::styled(
                format!(
                    "{} [{}] {label} {button}",
                    if self.selected == i { ">" } else { " " },
                    row.slot
                ),
                if self.selected == i {
                    theme.selection()
                } else {
                    theme.title()
                },
            ));
            lines.push(Line::styled(row.value.clone(), theme.text()));
            lines.push(Line::raw(""));
        }
        let note = if self
            .copied
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(2))
        {
            lang.tr("Copied!", "Скопировано!")
        } else {
            match self.clipboard {
                ClipboardMode::Local => lang.tr(
                    "↑/↓ select · Enter/c copy · Esc close",
                    "↑/↓ выбор · Enter/c копировать · Esc закрыть",
                ),
                ClipboardMode::Osc52 => lang.tr(
                    "Remote terminal · OSC 52 request (terminal may deny)",
                    "Удалённый терминал · запрос OSC 52 (терминал может отклонить)",
                ),
                ClipboardMode::Unavailable => lang.tr(
                    "Clipboard unavailable — copy text manually",
                    "Буфер обмена недоступен — скопируйте текст вручную",
                ),
            }
        };
        let body = Rect {
            y: inner.y + 1,
            height: inner.height - 2,
            ..inner
        };
        let paragraph = Paragraph::new(lines.clone()).wrap(Wrap { trim: false });
        let max_scroll = paragraph
            .line_count(body.width)
            .saturating_sub(usize::from(body.height))
            .min(u16::MAX as usize) as u16;
        let scroll = usize::from(self.scroll.min(max_scroll));
        if self.clipboard != ClipboardMode::Unavailable {
            for (line, slot) in copy_lines {
                let offset = Paragraph::new(lines[..line].to_vec())
                    .wrap(Wrap { trim: false })
                    .line_count(body.width);
                if offset >= scroll && offset - scroll < usize::from(body.height) {
                    hits.push(
                        Rect::new(body.x, body.y + (offset - scroll) as u16, body.width, 1),
                        HitTarget::Key(KeyCode::Char(char::from(b'0' + slot)), KeyModifiers::NONE),
                    );
                }
            }
        }
        paragraph
            .scroll((self.scroll.min(max_scroll), 0))
            .render(body, buf);
        buf.set_stringn(
            inner.x,
            inner.y + inner.height - 1,
            note,
            usize::from(inner.width),
            theme.text(),
        );
    }
}

#[cfg(test)]
#[path = "share_modal/tests.rs"]
mod tests;
