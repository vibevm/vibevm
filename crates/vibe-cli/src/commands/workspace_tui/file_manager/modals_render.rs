specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::*;
use FileManagerAction as A;
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};

use crate::commands::tree::tui::{
    theme::Theme,
    ui::{Window, hit_map::HitTarget},
};
use ops::{
    TransferKind,
    dialogs::CopyMoveDialog,
    links::{ChmodModal, LinkModal},
};
const KEYS: [K; 5] = [
    K::Char('o'),
    K::Char('s'),
    K::Char('a'),
    K::Char('k'),
    K::Esc,
];
impl FileManagerWidget {
    pub(super) fn open_prompt(&mut self, k: &KeyEvent) {
        let p = &self.panes[self.focus];
        self.modal = match k.code {
            K::F(4) => Modal::NewFile(Prompt::new(String::new())),
            K::F(7) => Modal::Mkdir(Prompt::new(String::new())),
            K::F(6) if k.modifiers.contains(M::SHIFT) => {
                let Some((path, _)) = p.selected().filter(|_| !p.up()) else {
                    return;
                };
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                Modal::Rename(path.clone(), Prompt::new(name.into()))
            }
            _ => {
                let sources = p.sources();
                if sources.is_empty() {
                    return;
                }
                let dst = if self.mode == FileManagerMode::DualPane {
                    self.root(1 - self.focus)
                } else {
                    &p.root
                };
                let kind = if k.code == K::F(5) {
                    TransferKind::Copy
                } else {
                    TransferKind::Move
                };
                let field = Prompt::new(dst.display().to_string());
                Modal::CopyMove(sources, CopyMoveDialog(kind, field))
            }
        };
    }
    pub(super) fn attributes(&mut self, c: char) {
        let p = &self.panes[self.focus];
        let Some((path, _)) = p.selected().filter(|_| !p.up()) else {
            return;
        };
        self.modal = if c == 'c' {
            let mode = p.meta.get(path).map_or(0o644, |m| m.unix_mode & 0o7777);
            Modal::Chmod(path.clone(), ChmodModal(Prompt::new(format!("{mode:o}"))))
        } else {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            Modal::Link(
                path.clone(),
                LinkModal(Prompt::new(format!("{name}.link")), c == 'l'),
            )
        }
    }
    pub(super) fn append_name(&mut self) {
        let p = &self.panes[self.focus];
        let Some(name) = p.selected().and_then(|r| r.0.file_name()?.to_str()) else {
            return;
        };
        if p.up() || name.chars().any(char::is_control) {
            return;
        }
        #[cfg(not(windows))]
        let quoted = format!("'{}'", name.replace('\'', "'\\''"));
        #[cfg(windows)]
        let quoted = if name.contains(['%', '!', '"']) {
            return;
        } else {
            format!("\"{name}\"")
        };
        self.cmdline_active = true;
        self.cmdline.edit(K::End);
        if !self.cmdline.0.is_empty() && !self.cmdline.0.ends_with(' ') {
            self.cmdline.0.push(' ');
        }
        self.cmdline.0.push_str(&quoted);
    }
    pub(super) fn edit_field(&mut self) -> Option<&mut Prompt> {
        match &mut self.modal {
            Modal::None if self.cmdline_active => Some(&mut self.cmdline),
            Modal::Rename(_, v)
            | Modal::NewFile(v)
            | Modal::Mkdir(v)
            | Modal::CopyMove(_, CopyMoveDialog(_, v))
            | Modal::Link(_, LinkModal(v, _))
            | Modal::Chmod(_, ChmodModal(v)) => Some(v),
            _ => None,
        }
    }
    pub(super) fn dialog_key(&mut self, k: KeyEvent) -> Option<A> {
        use ops::ConflictChoice::*;
        let key = if k.code == K::F(10) { K::Esc } else { k.code };
        if let Modal::Conflict {
            selected, reply_tx, ..
        } = &mut self.modal
        {
            let idx = match key {
                K::Left | K::Right | K::Tab => {
                    *selected = (*selected + if key == K::Left { 4 } else { 1 }) % 5;
                    return None;
                }
                K::Enter => *selected,
                _ => KEYS.iter().position(|&x| x == key)?,
            };
            let _ = reply_tx.send([Overwrite, Skip, OverwriteAll, SkipAll, Abort][idx]);
            self.hits.clear();
            self.modal = Modal::None;
            return None;
        }
        if let Some(t) = &self.transfer {
            if key == K::Esc {
                t.state.2.store(true, Relaxed);
            }
            return None;
        }
        if self.cmdline_active && key == K::Enter && k.modifiers.contains(M::ALT) {
            self.append_name();
            return None;
        }
        if !matches!(key, K::Enter | K::Esc) {
            self.edit_field()?.edit(key);
            return None;
        }
        if self.cmdline_active {
            self.cmdline_active = false;
            let cmd = std::mem::replace(&mut self.cmdline, Prompt::new(String::new())).value();
            return (key == K::Enter && !cmd.trim().is_empty())
                .then(|| A::RequestShellCmd(self.active_root().into(), cmd));
        }
        let modal = std::mem::replace(&mut self.modal, Modal::None);
        if key == K::Esc {
            return None;
        }
        let p = &mut self.panes[self.focus];
        Some(A::RequestFsOp(match modal {
            Modal::CopyMove(src, d) => match d.plan(src, &p.root) {
                Ok(plan) => return Some(A::RequestTransfer(plan)),
                Err(e) => {
                    self.status = e.to_string();
                    return None;
                }
            },
            Modal::Rename(path, v) => FsOp::Rename(path, v.value().into()),
            Modal::Chmod(path, m) => FsOp::Chmod(path, m),
            Modal::Link(path, m) => FsOp::Link(path, m),
            Modal::NewFile(v) => {
                let text = v.value();
                let name = text.trim();
                let path = p.root.join(name);
                if let Err(e) = ops_guard::relative_subpath(name.as_ref())
                    .and_then(|_| ops_guard::parents(&path))
                {
                    self.status = e.to_string();
                    return None;
                }
                return Some(A::EditFile(path, None));
            }
            Modal::Mkdir(v) => {
                let name = v.value();
                p.pending_focus = Path::new(&name).iter().next().map(|n| p.root.join(n));
                FsOp::MkdirNested(p.root.clone(), name.into())
            }
            _ => return None,
        }))
    }
    pub(super) fn draw_dialog(&mut self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        let choices = [
            "[Overwrite]",
            "[Skip]",
            "[Overwrite all]",
            "[Skip all]",
            "[Abort]",
        ];
        let mut labels: &[&str] = &[];
        let mut focus = 0;
        let (title, text) = match &self.modal {
            Modal::Conflict { path, selected, .. } => {
                labels = &choices;
                focus = *selected;
                ("Destination exists", path.display().to_string())
            }
            Modal::None if self.transfer.is_some() => {
                let Some(Transfer { state: s, .. }) = &self.transfer else {
                    return;
                };
                labels = &["[Cancel (Esc)]"];
                (
                    "Transfer",
                    format!(
                        "Transferring ({} / {})",
                        s.0.load(Relaxed),
                        s.1.load(Relaxed)
                    ),
                )
            }
            Modal::CopyMove(_, CopyMoveDialog(TransferKind::Copy, v)) => ("Copy to:", v.display()),
            Modal::CopyMove(_, CopyMoveDialog(_, v)) => ("Move to:", v.display()),
            Modal::Rename(_, v) => ("Rename to:", v.display()),
            Modal::NewFile(v) => ("New file:", v.display()),
            Modal::Mkdir(v) => ("Directory name:", v.display()),
            Modal::Chmod(_, ChmodModal(v)) => ("Chmod:", v.display()),
            Modal::Link(_, LinkModal(v, hard)) => {
                (if *hard { "Hardlink:" } else { "Symlink:" }, v.display())
            }
            _ => return,
        };
        self.hits.clear();
        let r = Window::centered(
            area,
            buf,
            title,
            72.min(area.width),
            5.min(area.height),
            theme,
        );
        if r.is_empty() {
            return;
        }
        let text = render::safe(&text);
        let width = r.width as usize;
        let mut start = 0;
        if labels.is_empty() {
            if let Some(cursor) = text.rfind('|') {
                let mut cells = 1;
                for (i, c) in text[..cursor].char_indices().rev() {
                    cells += ratatui_core::text::Span::raw(&text[i..i + c.len_utf8()]).width();
                    if cells > width {
                        start = i + c.len_utf8();
                        break;
                    }
                }
            }
            if r.height >= 3 {
                buf.set_stringn(
                    r.x,
                    r.bottom() - 1,
                    "[ Enter: OK ]   [ Esc: Cancel ]",
                    width,
                    theme.dim(),
                );
            }
        }
        buf.set_stringn(r.x, r.y, &text[start..], width, theme.text());
        if r.height < 2 {
            return;
        }
        let mut x = r.x;
        for (i, label) in labels.iter().enumerate() {
            if x >= r.right() {
                break;
            }
            let width = (label.len() as u16).min(r.right() - x);
            let style = if i == focus {
                theme.selection()
            } else {
                theme.text()
            };
            buf.set_stringn(x, r.bottom() - 1, label, width as usize, style);
            let key = if labels.len() == 1 { K::Esc } else { KEYS[i] };
            self.hits.push(
                Rect::new(x, r.bottom() - 1, width, 1),
                HitTarget::Key(key, M::NONE),
            );
            x = x.saturating_add(width + 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{
        tg_i18n::UiLang,
        tree::tui::settings::{TreeSettings, ui_prefs::read_ui_prefs},
    };
    use ratatui_crossterm::crossterm::event::Event;
    use std::fs;

    fn draw(w: &mut FileManagerWidget) -> String {
        screen(w, Rect::new(0, 0, 90, 12))
    }
    #[test]
    fn polish_01_panelize_resets_cursor_shows_relpath_and_long_f5_prompt_keeps_cursor_and_hint()
    -> anyhow::Result<()> {
        let tmp = tempfile::tempdir()?;
        let left = tmp.path();
        let right = left
            .join("界".repeat(32))
            .join("x".repeat(60))
            .join("deep_tail_dir");
        let rel = Path::new("sub").join("item.rs");
        fs::create_dir_all(&right)?;
        fs::create_dir(left.join("sub"))?;
        fs::write(left.join(&rel), "item")?;
        let mut w = FileManagerWidget::new(FileManagerMode::DualPane, left.into(), Some(right));
        for _ in 0..2 {
            w.panes[0].cursor = 0;
            w.panes[0].set_panelized(vec![left.join(&rel)]);
            assert_eq!(w.panes[0].cursor, 1);
        }
        let area = Rect::new(0, 0, 80, 10);
        assert!(screen(&mut w, area).contains(&rel.display().to_string()));
        w.handle(
            &Event::Key(KeyEvent::new(K::F(5), M::NONE)),
            &mut DirMetaCache::default(),
        );
        let dialog = screen(&mut w, Rect::new(0, 0, 80, 12));
        let row = |y: usize| dialog.chars().skip(80 * y).take(80).collect::<String>();
        assert!(row(5).contains("deep_tail_dir|"), "{dialog}");
        assert!(row(7).contains("[ Enter: OK ]"));
        Ok(())
    }
    fn screen(w: &mut FileManagerWidget, area: Rect) -> String {
        let settings = TreeSettings::new();
        let prefs = settings.load();
        let mut buf = Buffer::empty(area);
        w.draw(
            area,
            &mut buf,
            &settings.theme(&prefs),
            &read_ui_prefs(&prefs).1.into(),
            &DirMetaCache::default(),
            UiLang::En,
        );
        buf.content.iter().map(|c| c.symbol()).collect()
    }
    fn wait(w: &mut FileManagerWidget, until: impl Fn(&FileManagerWidget) -> bool) {
        let end = Instant::now() + std::time::Duration::from_secs(5);
        while !until(w) {
            assert!(Instant::now() < end, "{}", w.status);
            w.tick();
            std::thread::yield_now();
        }
    }
    #[test]
    fn mc_b2_transfer_progress_conflict_modal_prompts_chmod_links_and_cmdline() -> anyhow::Result<()>
    {
        let dir = tempfile::tempdir()?;
        let root = dir.path().canonicalize()?;
        let src = root.join("src.txt");
        let other = root.join("other");
        fs::create_dir(&other)?;
        fs::write(&src, "new")?;
        fs::write(root.join("copy.txt"), "occupied")?;
        let mut w = FileManagerWidget::new(
            FileManagerMode::SinglePane,
            root.clone(),
            Some(other.clone()),
        );
        w.panes[0].update(vec![(src.clone(), false)], false);
        let press = |w: &mut FileManagerWidget, k, m| {
            w.handle(
                &Event::Key(KeyEvent::new(k, m)),
                &mut DirMetaCache::default(),
            )
        };
        let key = |w: &mut FileManagerWidget, k| press(w, k, M::NONE);
        let paste = |w: &mut FileManagerWidget, s: &str| {
            w.handle(&Event::Paste(s.into()), &mut DirMetaCache::default())
        };
        key(&mut w, K::F(5));
        assert!(w.captures());
        paste(&mut w, "/copy.txt");
        assert!(
            matches!(key(&mut w,K::Enter),Some(A::RequestTransfer(plan)) if plan.2==[root.join("copy.txt")])
        );
        press(&mut w, K::F(6), M::SHIFT);
        key(&mut w, K::Left);
        key(&mut w, K::Char('x'));
        assert!(
            matches!(key(&mut w,K::Enter),Some(A::RequestFsOp(FsOp::Rename(p,n))) if p==src && n=="src.txxt")
        );
        press(&mut w, K::F(4), M::SHIFT);
        paste(&mut w, "new.md");
        assert!(matches!(key(&mut w,K::Enter),Some(A::EditFile(p,None)) if p==root.join("new.md")));
        key(&mut w, K::F(7));
        paste(&mut w, "a/b");
        assert!(
            matches!(key(&mut w,K::Enter),Some(A::RequestFsOp(FsOp::MkdirNested(p,n))) if p==root && n=="a/b")
        );
        for c in ['s', 'l', 'c'] {
            press(&mut w, K::Char('x'), M::CONTROL);
            key(&mut w, K::Char(c));
            match key(&mut w, K::Enter) {
                Some(A::RequestFsOp(FsOp::Link(_, ops::links::LinkModal(_, hard)))) => {
                    assert_eq!(hard, c == 'l')
                }
                Some(A::RequestFsOp(FsOp::Chmod(..))) => assert_eq!(c, 'c'),
                _ => panic!("missing chord {c}"),
            }
        }
        press(&mut w, K::Enter, M::ALT);
        assert!(w.captures() && draw(&mut w).contains("$ "));
        assert!(
            matches!(key(&mut w,K::Enter),Some(A::RequestShellCmd(p,s)) if p==root && s.contains("src.txt"))
        );
        w.mode = FileManagerMode::DualPane;
        let dst = other.join("src.txt");
        for answer in [K::Enter, K::Esc] {
            fs::write(&dst, "old")?;
            key(&mut w, K::F(5));
            let Some(A::RequestTransfer(plan)) = key(&mut w, K::Enter) else {
                panic!("missing plan")
            };
            w.execute_transfer(plan, root.clone());
            assert!(w.captures() && draw(&mut w).contains("Transferring"));
            wait(&mut w, |w| matches!(w.modal, Modal::Conflict { .. }));
            assert!(draw(&mut w).contains("[Overwrite]"));
            assert!(matches!(
                key(&mut w, K::F(1)),
                Some(A::OpenSearchEverywhere)
            ));
            key(&mut w, answer);
            wait(&mut w, |w| !w.is_busy());
            assert_eq!(
                fs::read_to_string(&dst)?,
                if answer == K::Enter { "new" } else { "old" }
            );
        }
        use ratatui_crossterm::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
        key(&mut w, K::F(6));
        let Some(A::RequestTransfer(plan)) = key(&mut w, K::Enter) else {
            panic!("missing move")
        };
        assert!(plan.0 == TransferKind::Move);
        w.execute_transfer(plan, root.clone());
        let frame = draw(&mut w);
        let offset = frame[..frame.find("[Cancel (Esc)]").unwrap()]
            .chars()
            .count() as u16;
        let click = Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: offset % 90,
            row: offset / 90,
            modifiers: M::NONE,
        });
        w.handle(&click, &mut DirMetaCache::default());
        assert!(w.transfer.as_ref().unwrap().state.2.load(Relaxed));
        wait(&mut w, |w| !w.is_busy());
        assert_eq!(fs::read_to_string(src)?, "new");
        assert_eq!(fs::read_to_string(dst)?, "old");
        Ok(())
    }
}
