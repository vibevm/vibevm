#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::ui::{diff::*, system::panel::Panel};
use crate::commands::tree::tui::{theme::Tier, ui::system::wrap};
use ratatui_crossterm::crossterm::event::{KeyModifiers as M, MouseButton, MouseEvent};
use std::{
    cell::{Cell, RefCell},
    sync::Arc,
};
use vibe_wt::{WtEnv, git_client as git};
#[path = "viewer_diff_revert.rs"]
mod revert;
#[cfg(test)]
#[path = "viewer_diff_tests.rs"]
mod tests;
#[derive(Clone)]
pub enum DiffSideSpec {
    Snapshot {
        label: String,
        bytes: Arc<[u8]>,
    },
    File(PathBuf),
    Empty {
        label: String,
    },
    Revision {
        worktree_root: PathBuf,
        rev: String,
        rel_path: String,
        label: String,
    },
}
impl DiffSideSpec {
    fn label(&self) -> String {
        match self {
            Self::File(p) => sanitize(&p.to_string_lossy()),
            Self::Snapshot { label, .. } | Self::Empty { label } | Self::Revision { label, .. } => {
                sanitize(label)
            }
        }
    }
    fn path(&self) -> &Path {
        match self {
            Self::File(p) => p,
            Self::Snapshot { label, .. } | Self::Empty { label } => Path::new(label),
            Self::Revision { rel_path, .. } => Path::new(rel_path),
        }
    }
    pub(crate) fn read(&self, limit: usize) -> Result<git::RevisionBlob> {
        let limit = limit.min(HARD_DIFF_MAX_BYTES);
        match self {
            Self::Snapshot { bytes, .. } => Some(git::RevisionBlob {
                bytes: bytes[..bytes.len().min(limit)].to_vec(),
                truncated: bytes.len() > limit,
                total_bytes: bytes.len() as u64,
                is_binary: false,
                is_protected_secret: false,
            }),
            Self::Empty { .. } => Some(git::RevisionBlob {
                bytes: vec![],
                truncated: false,
                total_bytes: 0,
                is_binary: false,
                is_protected_secret: false,
            }),
            Self::File(p) => {
                if fs::symlink_metadata(p)?.is_symlink() {
                    let mut bytes = link_text(p)?;
                    let total_bytes = bytes.len() as u64;
                    bytes.truncate(limit);
                    return Ok(git::RevisionBlob {
                        bytes,
                        total_bytes,
                        truncated: total_bytes > limit as u64,
                        is_binary: false,
                        is_protected_secret: vibe_wt::ops_trash::is_protected_secret_or_config_path(
                            p,
                        ),
                    });
                }
                let (root, name) = parts(p)?;
                git::read_worktree_file_bounded(root, name, limit)?
            }
            Self::Revision {
                worktree_root,
                rev,
                rel_path,
                ..
            } => git::read_revision_blob_bounded(worktree_root, rev, rel_path, limit)?,
        }
        .ok_or_else(|| anyhow::anyhow!("Missing file: {}", self.label()))
    }
}
fn parts(p: &Path) -> Result<(&Path, &str)> {
    let root = p
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    Ok((
        root,
        p.file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| anyhow::anyhow!("Invalid file name"))?,
    ))
}
type Bytes = Arc<(Vec<u8>, Vec<u8>)>;
struct Loaded {
    view: DiffViewState,
    bytes: Bytes,
    writable: bool,
}
fn comparison(pair: &[DiffSideSpec; 2]) -> Result<Option<ComparisonSummary>> {
    let [
        DiffSideSpec::Revision {
            worktree_root,
            rev: base,
            ..
        },
        right,
    ] = pair
    else {
        return Ok(None);
    };
    if let DiffSideSpec::Revision {
        worktree_root: other,
        ..
    } = right
        && other != worktree_root
    {
        return Ok(None);
    }
    let repo = vibe_wt::RepoContext::discover(worktree_root)?;
    let resolves = |rev: &str| -> Result<bool> {
        let output = repo.git(
            worktree_root,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                "--end-of-options",
                &format!("{rev}^{{commit}}"),
            ],
        )?;
        match output.status_code {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            _ => anyhow::bail!(
                "Cannot resolve revision: {}",
                sanitize(&String::from_utf8_lossy(&output.stderr))
            ),
        }
    };
    let valid = resolves(base)?;
    let against_head = matches!(right, DiffSideSpec::Revision {rev,..} if rev == "HEAD");
    if valid && !against_head {
        return Ok(None);
    }
    Ok(match (valid, resolves("HEAD")?) {
        (true, true) => None,
        (false, true) => Some(ComparisonSummary::InvalidBase(sanitize(base))),
        (false, false) => Some(ComparisonSummary::UnbornHead),
        (true, false) => Some(ComparisonSummary::ReadyEmpty),
    })
}
fn load(pair: &[DiffSideSpec; 2], prefs: DiffPrefs, show: bool) -> Result<Loaded> {
    if let Some(summary) = comparison(pair)? {
        let mut view = DiffViewState::new(DiffLimitState::Empty(String::new()), prefs, None);
        view.summary = Some(summary);
        return Ok(Loaded {
            view,
            bytes: Default::default(),
            writable: false,
        });
    }
    let limit = if show {
        HARD_DIFF_MAX_BYTES
    } else {
        DEFAULT_DIFF_MAX_BYTES
    };
    let a = pair[0].read(limit)?;
    let b = pair[1].read(limit)?;
    let size = a.total_bytes.max(b.total_bytes);
    let mut summary = None;
    let source = if a.truncated || b.truncated {
        DiffLimitState::TooLarge {
            bytes: size as usize,
            lines: 0,
            hard_capped: size > HARD_DIFF_MAX_BYTES as u64,
        }
    } else if let Some(lfs) = ComparisonSummary::pointers(&a.bytes, &b.bytes) {
        summary = Some(lfs);
        DiffLimitState::Empty(String::new())
    } else {
        compare_blobs(&a.bytes, &b.bytes, prefs.whitespace, show)
    };
    let writable = matches!(source, DiffLimitState::Ready(_))
        && !matches!(&pair[0], DiffSideSpec::File(p) if p.is_symlink())
        && matches!(&pair[1],DiffSideSpec::File(p) if fs::symlink_metadata(p).is_ok_and(|m|m.is_file()&&!m.permissions().readonly()));
    let mut view = DiffViewState::new(source, prefs, Some(pair[1].path()));
    view.summary = summary;
    Ok(Loaded {
        view,
        bytes: Arc::new((a.bytes, b.bytes)),
        writable,
    })
}
pub struct PairViewer {
    pub(crate) detail: Option<crate::commands::tree::tui::ui::diff::blame::BlameGutterRow>,
    pub(crate) pair: [DiffSideSpec; 2],
    pub(crate) view: RefCell<DiffViewState>,
    bytes: Bytes,
    writable: bool,
    rx: Option<mpsc::Receiver<Result<Loaded>>>,
    show: bool,
    notice: Option<String>,
    lang: Cell<UiLang>,
    edit: Option<(PathBuf, Option<usize>)>,
    prompt: Option<revert::Prompt>,
    env: WtEnv,
}
impl PairViewer {
    pub fn start_pair(left: DiffSideSpec, right: DiffSideSpec, prefs: DiffPrefs) -> Self {
        let mut this = Self {
            detail: None,
            pair: [left, right],
            view: RefCell::new(DiffViewState::new(
                DiffLimitState::Loading(String::new()),
                prefs,
                None,
            )),
            bytes: Default::default(),
            writable: false,
            rx: None,
            show: false,
            notice: None,
            lang: Cell::new(UiLang::En),
            edit: None,
            prompt: None,
            env: WtEnv::from_process(),
        };
        this.reload();
        this
    }
    pub(crate) fn external_spec(&self) -> Option<[DiffSideSpec; 2]> {
        (self.prompt.is_none() && !self.busy()).then(|| self.pair.clone())
    }
    pub(crate) fn reload(&mut self) {
        let prefs = self.view.get_mut().prefs;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let pair = self.pair.clone();
        let show = self.show;
        self.bytes = Default::default();
        self.writable = false;
        *self.view.get_mut() = DiffViewState::new(
            DiffLimitState::Loading(self.lang.get().tr("Loading…", "Загрузка…").into()),
            prefs,
            None,
        );
        std::thread::spawn(move || {
            let _ = tx.send(load(&pair, prefs, show));
        });
    }
    pub fn busy(&self) -> bool {
        self.rx.is_some()
    }
    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.rx else { return false };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(e) => Err(e.into()),
        };
        self.rx = None;
        match result {
            Ok(data) => {
                *self.view.get_mut() = data.view;
                self.bytes = data.bytes;
                self.writable = data.writable;
            }
            Err(e) => {
                let v = self.view.get_mut();
                *v = DiffViewState::new(
                    DiffLimitState::Empty(sanitize(&e.to_string())),
                    v.prefs,
                    None,
                );
            }
        }
        true
    }
    #[cfg(test)]
    pub fn wait_ready(&mut self) {
        let start = std::time::Instant::now();
        while self.busy() {
            assert!(start.elapsed().as_secs() < 10);
            self.poll();
            std::thread::yield_now();
        }
    }
    #[cfg(test)]
    pub fn open(l: &Path, r: &Path) -> Result<Self> {
        let mut d = Self::start_pair(
            DiffSideSpec::File(l.into()),
            DiffSideSpec::File(r.into()),
            Default::default(),
        );
        d.wait_ready();
        let v = d.view.get_mut();
        if v.summary.is_none()
            && let DiffLimitState::Empty(s) = v.source()
        {
            anyhow::bail!("{s}")
        };
        v.set_viewport(Rect::new(0, 0, 78, 20));
        Ok(d)
    }
    #[cfg(test)]
    pub(in crate::commands::workspace_tui::file_manager) fn top_for_test(&self) -> usize {
        self.view.borrow().cursor
    }
    pub fn take_edit(&mut self) -> Option<(PathBuf, Option<usize>)> {
        self.edit.take()
    }
    pub fn handle_key(&mut self, k: KeyEvent) -> bool {
        if self.prompt.is_some() {
            self.prompt_key(k);
            return false;
        }
        if k.modifiers.intersects(M::ALT | M::CONTROL) {
            return false;
        }
        self.notice = None;
        let l = self.lang.get();
        let v = self.view.get_mut();
        match k.code {
            K::Char('b') => {
                if let Some(i) = self
                    .pair
                    .iter()
                    .position(|s| matches!(s, DiffSideSpec::Revision { .. }))
                {
                    v.blame_side_is_old = i == 0;
                    v.toggle_blame(l);
                    v.blame_rows.clear();
                } else {
                    self.notice = Some(l.tr("Select a revision", "Выберите ревизию").into());
                }
            }
            K::Enter if v.blame_enabled => self.detail = v.blame_at(v.cursor).cloned(),
            K::Esc | K::F(10) | K::Char('q') => return true,
            K::Char('e' | 'u' | 'U') | K::F(8) if !self.writable => {
                self.notice = Some(
                    l.tr(
                        "Right side is not writable",
                        "Правая сторона недоступна для записи",
                    )
                    .into(),
                )
            }
            K::Char('e') => {
                self.edit = Some((self.pair[1].path().to_owned(), v.current_right_line()))
            }
            K::Char('u' | 'U') | K::F(8) => self.revert(k.code),
            K::Down | K::Char('j') => v.down(),
            K::Up | K::Char('k') => v.up(),
            K::Home => v.home(),
            K::End => v.end(),
            K::PageDown => v.page_down(),
            K::PageUp => v.page_up(),
            K::Right | K::Char('l') => v.pan_right(),
            K::Left | K::Char('h') => v.pan_left(),
            K::Char('v') => self.notice = v.toggle_mode(0, false, l),
            K::Char('w') => v.toggle_word_diff(),
            K::Char('W') if self.rx.is_none() => {
                v.prefs.whitespace = v.next_whitespace();
                self.reload();
            }
            K::Enter
                if matches!(
                    v.source(),
                    DiffLimitState::TooLarge {
                        hard_capped: false,
                        ..
                    }
                ) =>
            {
                self.show = true;
                self.reload();
            }
            K::Char('z') | K::Enter => {
                v.toggle_fold();
            }
            K::Char('Z' | 'f') | K::F(2) => v.toggle_all_folds(),
            K::Char('+') => v.adjust_context(1),
            K::Char('-') => v.adjust_context(-1),
            K::F(7) if k.modifiers.contains(M::SHIFT) => {
                v.prev_hunk();
            }
            K::F(6) | K::Char('[' | 'p') => {
                v.prev_hunk();
            }
            K::F(7) | K::Char(']' | 'n') => {
                v.next_hunk();
            }
            _ => {}
        }
        false
    }
    pub fn mouse(&mut self, m: MouseEvent) -> bool {
        if self.prompt.is_some() {
            return true;
        }
        let v = self.view.get_mut();
        if matches!(m.kind, MouseEventKind::Down(MouseButton::Left))
            && let Some(row) = v.blame_hit(m.column, m.row)
        {
            self.detail = Some(row.clone());
            return true;
        }
        match m.kind {
            MouseEventKind::ScrollUp => v.wheel(-3),
            MouseEventKind::ScrollDown => v.wheel(3),
            MouseEventKind::Down(MouseButton::Left) => match v.click(m.column, m.row) {
                None => return false,
                Some(DiffHit::ShowAnyway) => {
                    self.show = true;
                    self.reload();
                }
                _ => {}
            },
            _ => return false,
        }
        true
    }
    pub fn draw(&self, a: Rect, b: &mut Buffer, t: &Theme, h: &mut HitMap, l: UiLang) {
        if a.is_empty() {
            return;
        }
        self.lang.set(l);
        let title = format!("{} → {}", self.pair[0].label(), self.pair[1].label());
        let mut inner = Panel::paint(
            Rect {
                height: a.height - 1,
                ..a
            },
            &title,
            true,
            t,
            b,
        );
        let mut v = self.view.borrow_mut();
        if !inner.is_empty() {
            let mode = if DiffLayout::for_width(inner.width, v.prefs.view_mode).split() {
                l.tr("Side-by-side", "Рядом")
            } else {
                l.tr("Unified", "Единый")
            };
            let words = if v.prefs.word_diff {
                l.tr("highlighted", "подсвечены")
            } else {
                l.tr("off", "скрыты")
            };
            let spaces = match v.prefs.whitespace {
                WhitespaceMode::None => l.tr("exact", "учитываются"),
                WhitespaceMode::Trailing => l.tr("ignore trailing", "без хвостовых"),
                WhitespaceMode::All => l.tr("ignore all", "игнорируются"),
                WhitespaceMode::BlankLines => l.tr("ignore blank", "без пустых"),
            };
            let n = v.prefs.context_lines;
            let unit = match l {
                UiLang::Ru => crate::commands::tg_i18n::ru_plural(n, "строка", "строки", "строк"),
                UiLang::En if n == 1 => "line",
                UiLang::En => "lines",
            };
            let status = format!(
                "{mode} · {}: {words} · {}: {spaces} · {}: {n} {unit}",
                l.tr("words", "слова"),
                l.tr("whitespace", "пробелы"),
                l.tr("context", "контекст")
            );
            b.set_stringn(
                inner.x,
                inner.y,
                &wrap::display(self.notice.as_ref().unwrap_or(&status), t.tier()),
                inner.width as usize,
                t.text(),
            );
            inner.y += 1;
            inner.height -= 1;
        }
        v.draw(inner, true, l, t, b);
        bar(
            a,
            b,
            t,
            h,
            l,
            [
                ("2", l.tr("folds", "складки")),
                ("6", l.tr("prev", "назад")),
                ("7", l.tr("next", "далее")),
                (
                    "8",
                    if t.tier() == Tier::T0 {
                        l.tr("! revert file", "! откатить файл")
                    } else {
                        l.tr("⚠ revert file", "⚠ откатить файл")
                    },
                ),
                ("10", l.tr("close", "закрыть")),
            ],
        );
        if let Some(p) = &self.prompt {
            p.draw(a, t, b, l);
        }
    }
}
