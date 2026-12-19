#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::{theme::Theme, ui::diff::*};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent};
use std::{
    cell::{Cell, RefCell},
    sync::mpsc,
};

pub(crate) struct Preview {
    pub(super) rel_path: String,
    pub(super) is_secret_masked: bool,
    pub(super) focused: bool,
    root: PathBuf,
    view: RefCell<DiffViewState>,
    rx: Option<mpsc::Receiver<DiffViewState>>,
    lang: Cell<UiLang>,
    notice: Option<String>,
}
fn load(root: &Path, path: &str, show: bool, prefs: DiffPrefs) -> WtResult<DiffLimitState> {
    let limit = if show {
        HARD_DIFF_MAX_BYTES
    } else {
        DEFAULT_DIFF_MAX_BYTES
    };
    let snapshot = git_client::inspect_repo_snapshot(root)?;
    if snapshot
        .changes
        .entries
        .iter()
        .any(|e| e.rel_path == path && (e.is_symlink || e.is_submodule))
    {
        return Ok(DiffLimitState::Binary);
    }
    let old = if let Some(rev) = snapshot.head_oid {
        git_client::read_revision_blob_bounded(root, &rev, path, limit)?
    } else {
        None
    };
    let new = git_client::read_worktree_file_bounded(root, path, limit)?;
    let size = old
        .iter()
        .chain(new.iter())
        .map(|b| b.total_bytes)
        .max()
        .unwrap_or(0);
    if size > limit as u64 {
        return Ok(DiffLimitState::TooLarge {
            bytes: size as usize,
            lines: 0,
            hard_capped: size > HARD_DIFF_MAX_BYTES as u64,
        });
    }
    let clean = |blob: Option<git_client::RevisionBlob>| {
        let mut s = String::from_utf8(blob.map(|b| b.bytes).unwrap_or_default()).ok()?;
        if s.contains('\0') {
            return None;
        }
        s.retain(|c| !c.is_control() || c == '\n');
        Some(s)
    };
    Ok(match (clean(old), clean(new)) {
        (Some(a), Some(b)) => DiffDocument::compare(&a, &b, prefs.whitespace, show),
        _ => DiffLimitState::Binary,
    })
}
impl Preview {
    fn start(&mut self, show: bool) {
        let root = self.root.clone();
        let path = self.rel_path.clone();
        let prefs = self.view.get_mut().prefs;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let source =
                vibe_wt::git::audit::without_preview_writes(|| load(&root, &path, show, prefs))
                    .unwrap_or_else(|e| {
                        DiffLimitState::Empty(crate::commands::workspace_tui::repos::safe_text(
                            &e.to_string(),
                        ))
                    });
            let _ = tx.send(DiffViewState::new(source, prefs, Some(Path::new(&path))));
        });
    }
    pub(super) fn draw(&self, a: Rect, b: &mut Buffer, t: &Theme, l: UiLang) {
        self.lang.set(l);
        self.view.borrow_mut().draw(a, self.focused, l, t, b);
        if let Some(s) = &self.notice
            && !a.is_empty()
        {
            b.set_stringn(a.x, a.y, s, a.width as usize, t.warning());
        }
    }
    pub(super) fn key(&mut self, k: KeyEvent) {
        self.notice = None;
        let v = self.view.get_mut();
        match k.code {
            K::Up | K::Char('k') => v.up(),
            K::Down | K::Char('j') => v.down(),
            K::PageDown => v.page_down(),
            K::PageUp => v.page_up(),
            K::Home => v.home(),
            K::End => v.end(),
            K::Left => v.pan_left(),
            K::Right => v.pan_right(),
            K::Char('w') => v.toggle_word_diff(),
            K::Char('v') => self.notice = v.toggle_mode(0, false, self.lang.get()),
            K::Char(']') => {
                v.next_hunk();
            }
            K::Char('[') => {
                v.prev_hunk();
            }
            K::Enter
                if self.rx.is_none()
                    && matches!(
                        v.source(),
                        DiffLimitState::TooLarge {
                            hard_capped: false,
                            ..
                        }
                    ) =>
            {
                self.start(true);
            }
            K::Char('z') | K::Enter => {
                v.toggle_fold();
            }
            _ => {}
        }
    }
}
impl ChangesProviderState {
    pub(super) fn open_diff(&mut self, path: &str) {
        let masked = !self.reveal_secrets
            && vibe_wt::ops_trash::is_protected_secret_or_config_path(Path::new(path));
        let mut p = Preview {
            rel_path: path.into(),
            root: self.worktree_root.clone(),
            is_secret_masked: masked,
            focused: self.diff_preview.as_ref().is_some_and(|p| p.focused),
            view: RefCell::new(DiffViewState::new(
                DiffLimitState::Loading("…".into()),
                Default::default(),
                None,
            )),
            rx: None,
            lang: Cell::new(UiLang::En),
            notice: None,
        };
        if !masked {
            p.start(false);
        }
        self.diff_preview = Some(p);
        self.error = None;
    }
    pub(crate) fn poll(&mut self) -> bool {
        let Some(p) = self.diff_preview.as_mut() else {
            return false;
        };
        let Some(rx) = &p.rx else { return false };
        match rx.try_recv() {
            Ok(v) => *p.view.get_mut() = v,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(e) => {
                *p.view.get_mut() = DiffViewState::new(
                    DiffLimitState::Empty(e.to_string()),
                    Default::default(),
                    None,
                )
            }
        }
        p.rx = None;
        true
    }
    #[cfg(test)]
    pub(crate) fn poll_diff_ready_for_test(&mut self) {
        let start = std::time::Instant::now();
        while self.diff_preview.as_ref().is_some_and(|p| p.rx.is_some()) {
            self.poll();
            assert!(start.elapsed().as_secs() < 10);
            std::thread::yield_now();
        }
    }
}

#[test]
fn async_preview_focus_scroll_and_close() {
    use crate::commands::tree::tui::theme::{PaletteName, Tier};
    let dir = tempfile::tempdir().unwrap();
    assert!(
        std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(dir.path())
            .status()
            .unwrap()
            .success()
    );
    std::fs::write(dir.path().join("code.rs"), "hello\x1bworld\n".repeat(100)).unwrap();
    let mut s = ChangesProviderState::for_commit(dir.path()).unwrap();
    let key = |s: &mut ChangesProviderState, k| {
        s.handle_key(KeyEvent::new(
            k,
            ratatui_crossterm::crossterm::event::KeyModifiers::NONE,
        ))
    };
    key(&mut s, K::Char('d'));
    s.poll_diff_ready_for_test();
    key(&mut s, K::Tab);
    for (w, h, t) in [(120, 36, Tier::T3), (80, 24, Tier::T0)] {
        let area = Rect::new(0, 0, w, h);
        let mut b = Buffer::empty(area);
        s.draw(
            area,
            &mut b,
            &Theme::new(PaletteName::MisanthropicDark, t),
            UiLang::En,
        );
        let text = b.content.iter().map(|c| c.symbol()).collect::<String>();
        assert!(!text.contains('\x1b'));
        assert!(text.contains("helloworld"), "{text}");
    }
    key(&mut s, K::PageDown);
    assert!(s.diff_preview.as_ref().unwrap().view.borrow().scroll > 0);
    assert!(matches!(
        key(&mut s, K::Esc),
        ChangesOverlayAction::Continue
    ));
    assert!(s.diff_preview.is_none());
    assert!(matches!(
        key(&mut s, K::Esc),
        ChangesOverlayAction::Cancelled
    ));
}
