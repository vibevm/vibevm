#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::clipboard;
use ratatui_crossterm::crossterm::event::{MouseButton, MouseEventKind};
use std::path::Path;

pub(super) fn relative(path: &Path) -> String {
    let root = path
        .parent()
        .and_then(|p| vibe_wt::RepoContext::discover(p).ok())
        .and_then(|r| r.worktree_root);
    root.and_then(|r| path.strip_prefix(r).ok())
        .or_else(|| path.file_name().map(Path::new))
        .unwrap_or(path)
        .to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/")
}
fn git(path: &Path, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("git")
        .current_dir(path.parent()?)
        .args(args)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}
pub(in super::super) fn forge(path: &Path) -> Option<String> {
    let raw = git(path, &["remote", "get-url", "origin"])?;
    let raw = raw.trim_end_matches('/').trim_end_matches(".git");
    let url = if let Some(v) = raw.strip_prefix("git@") {
        v.replacen(':', "/", 1)
    } else {
        raw.strip_prefix("https://")
            .or_else(|| raw.strip_prefix("ssh://git@"))?
            .to_owned()
    };
    let (host, project) = url.split_once('/')?;
    if !host
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || b".-".contains(&c))
        || project.contains(['?', '#', '@'])
    {
        return None;
    }
    let sha = git(path, &["rev-parse", "--verify", "HEAD"])?;
    let rel = relative(path)
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"/._-".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect::<String>();
    let prefix = if host.contains("gitlab") {
        "-/blob"
    } else {
        "blob"
    };
    Some(format!("https://{url}/{prefix}/{sha}/{rel}"))
}
fn context(path: &str, start: usize, text: &str) -> Option<String> {
    if !text.contains('\n') || text.len() > clipboard::MAX_COPY_BYTES {
        return None;
    }
    let text = text.strip_suffix('\n').unwrap_or(text);
    let end = start + text.matches('\n').count();
    let lines = if end == start {
        format!("Line: {start}")
    } else {
        format!("Lines: {start}-{end}")
    };
    let lang = match path.rsplit_once('.').map(|(_, e)| e) {
        Some("ts" | "typescript") => "ts",
        Some("js" | "javascript") => "js",
        Some("rs") => "rust",
        Some("txt" | "plaintext") | None => "",
        Some(ext) if ext.chars().all(char::is_alphanumeric) => ext,
        _ => "",
    };
    Some(format!(
        "File: {path}\n{lines}\n\n{}",
        clipboard::fenced(text, lang)
    ))
}
impl WorkspaceApp {
    pub(super) fn collect_preview_transfer(&mut self) {
        let Some(session) = &mut self.file_edit else {
            return;
        };
        let Markdown(e) = &mut session.editor else {
            return;
        };
        let Some((pocket, text)) = e.take_preview_quote() else {
            return;
        };
        let content = &mut self.omni.search.content;
        let item = super::super::search_clip::clip(None, None, text);
        if pocket {
            content.clips.insert(0, item);
            content.clips.truncate(100)
        } else {
            content.message = Some(item)
        }
    }
}
impl FileEditSession {
    fn span(&self) -> (usize, usize) {
        let r = match &self.editor {
            Source(e) => e.widget.selections().primary().range(),
            Markdown(e) => e.edit_range(),
        };
        let rope = self.editor.stats_rope();
        (
            rope.char_to_line(r.start) + 1,
            rope.char_to_line(r.end.saturating_sub(1).max(r.start)) + 1,
        )
    }
    fn copy_line(&mut self, name: &str, line: usize, lang: UiLang) {
        let (a, b) = self.span();
        let text = match name {
            "gutter.copy.abs" => format!("{}:{line}", self.path.display()),
            "gutter.copy.rel" => format!("{}:{line}", relative(&self.path)),
            "gutter.copy.remote_url" => {
                let Some(url) = forge(&self.path) else { return };
                if a < b && (a..=b).contains(&line) {
                    format!("{url}#L{a}-L{b}")
                } else {
                    format!("{url}#L{line}")
                }
            }
            _ => {
                let Some(text) = self
                    .editor
                    .selected()
                    .and_then(|t| context(&relative(&self.path), a, &t))
                else {
                    return;
                };
                text
            }
        };
        self.shell.set_notice(
            clipboard::write(&text)
                .map(|r| r.label(lang))
                .unwrap_or_else(|_| lang.tr("Copy failed", "Не удалось скопировать").into()),
        );
    }
    pub(super) fn transfer(&mut self, name: &str, lang: UiLang) -> bool {
        let name = name.rsplit('/').next().unwrap_or(name);
        match name {
            "copy.with.context"
            | "gutter.copy.abs"
            | "gutter.copy.rel"
            | "gutter.copy.remote_url" => {
                self.copy_line(name, self.location().position.line + 1, lang)
            }
            "paste.plain" => {
                if clipboard::ClipboardMode::current() == clipboard::ClipboardMode::Local
                    && let Ok(text) = arboard::Clipboard::new().and_then(|mut c| c.get_text())
                    && text.len() <= clipboard::MAX_COPY_BYTES
                {
                    match &mut self.editor {
                        Source(e) => e.handle_paste(&text),
                        Markdown(e) => {
                            e.paste_plain(&text);
                        }
                    }
                }
            }
            "preview.quote_selection" => {
                if let Markdown(e) = &mut self.editor {
                    e.quote_preview(false)
                }
            }
            _ => return false,
        }
        true
    }
    pub(super) fn gutter_event(&mut self, event: &Event, lang: UiLang) -> bool {
        let Source(e) = &self.editor else {
            return false;
        };
        if let Some((line, remote)) = self.gutter_menu {
            if let Event::Key(key) = event {
                let name = match key.code {
                    K::Char('1') | K::Enter => "gutter.copy.abs",
                    K::Char('2') => "gutter.copy.rel",
                    K::Char('3') if remote => "gutter.copy.remote_url",
                    K::Esc => "",
                    _ => return true,
                };
                self.gutter_menu = None;
                self.shell.notice = None;
                if !name.is_empty() {
                    self.copy_line(name, line, lang)
                }
                return true;
            }
            return matches!(event, Event::Mouse(_) | Event::Paste(_));
        }
        if let Event::Mouse(m) = event
            && matches!(
                m.kind,
                MouseEventKind::Down(MouseButton::Left | MouseButton::Right)
            )
            && e.show_line_numbers
            && e.last_body_rect.contains((m.column, m.row).into())
            && m.column - e.last_body_rect.x
                < (e.document().len_lines().ilog10() as u16 + 1).max(3) + 1
            && let Some((_, row)) = e.widget.first_wrap_rows().find(|&(y, _)| y == m.row)
        {
            let remote = forge(&self.path).is_some();
            self.gutter_menu = Some((row + 1, remote));
            let mut menu = lang
                .tr(
                    "1 Absolute path  2 Relative path",
                    "1 Полный путь  2 Относительный путь",
                )
                .to_owned();
            if remote {
                menu.push_str(lang.tr("  3 Copy link (Git)", "  3 Копировать ссылку (Git)"))
            }
            menu.push_str("  Esc");
            self.shell.set_notice(menu);
            return true;
        }
        false
    }
}
#[test]
fn adaptive_context() {
    assert!(context("a", 1, "x").is_none());
    assert_eq!(
        context("a.ts", 2, "```\n").unwrap(),
        "File: a.ts\nLine: 2\n\n````ts\n```\n````"
    );
    assert!(
        context("a.txt", 4, "a\nb\n")
            .unwrap()
            .contains("Lines: 4-5\n\n```\n")
    );
}
