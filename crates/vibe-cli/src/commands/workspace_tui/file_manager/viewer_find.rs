#![deny(unsafe_code)]
//! A fresh receiver per search keeps stale matches out of a restarted modal.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::*;
use crate::commands::tree::tui::ui::system::modal::ListRow;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};
type Match = (PathBuf, Option<usize>);
pub enum FindOutcome {
    Stay,
    Panelize(Vec<PathBuf>),
    Chdir(PathBuf),
    View(PathBuf),
    Edit(PathBuf, Option<usize>),
    Close,
}
pub struct FindFileModal {
    root: PathBuf,
    fields: [String; 2],
    focus: usize,
    cursor: usize,
    results: Vec<Match>,
    rx: Option<mpsc::Receiver<Match>>,
    cancel: Arc<AtomicBool>,
}
fn matches_mask(mask: &[char], name: &str) -> bool {
    let mut matched = vec![false; mask.len() + 1];
    matched[0] = true;
    for (i, c) in mask.iter().enumerate() {
        matched[i + 1] = matched[i] && *c == '*';
    }
    for c in name.chars() {
        let mut prev = std::mem::take(&mut matched[0]);
        for (i, &m) in mask.iter().enumerate() {
            let next = if m == '*' {
                matched[i] || matched[i + 1]
            } else {
                prev && (m == '?' || m == c)
            };
            prev = std::mem::replace(&mut matched[i + 1], next);
        }
    }
    matched[mask.len()]
}
fn line(path: &Path, query: &str) -> Option<usize> {
    let mut text = String::new();
    Viewer::regular(path)
        .ok()?
        .take(4 << 20)
        .read_to_string(&mut text)
        .ok()?;
    text.lines()
        .position(|s| s.to_lowercase().contains(query))
        .map(|n| n + 1)
}
#[rustfmt::skip]
fn walk(root: PathBuf, [pattern, content]: [String; 2], cancel: Arc<AtomicBool>, tx: mpsc::Sender<Match>) {
    let mask = pattern.chars().collect::<Vec<_>>();
    let query = content.to_lowercase();
    let mut stack = vec![root];
    let mut count = 0;
    while let Some(dir) = stack.pop() {
        if cancel.load(Relaxed) { return; }
        if !fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir() && !vibe_reflink::is_symlink_or_junction(&m)) { continue; }
        let Ok(entries) = fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            if cancel.load(Relaxed) { return; }
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else { continue };
            if vibe_reflink::is_symlink_or_junction(&meta) { continue; }
            if meta.is_dir() {
                if entry.file_name() != ".git" { stack.push(path); }
                continue;
            }
            if !meta.is_file() || !matches_mask(&mask, &entry.file_name().to_string_lossy()) { continue; }
            let number = if query.is_empty() { None } else {
                let Some(n) = line(&path, &query) else { continue };
                Some(n)
            };
            count += 1;
            if tx.send((path,number)).is_err() || count == 2000 { return; }
        }
    }
}
impl Drop for FindFileModal {
    fn drop(&mut self) {
        self.cancel.store(true, Relaxed);
    }
}
impl FindFileModal {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            fields: ["*".into(), String::new()],
            focus: 0,
            cursor: 0,
            results: vec![],
            rx: None,
            cancel: Arc::default(),
        }
    }
    pub fn running(&self) -> bool {
        self.rx.is_some()
    }
    fn start(&mut self) {
        self.cancel.store(true, Relaxed);
        self.cancel = Arc::default();
        self.results.clear();
        self.cursor = 0;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let (root, fields, cancel) = (self.root.clone(), self.fields.clone(), self.cancel.clone());
        std::thread::spawn(move || walk(root, fields, cancel, tx));
    }
    pub fn tick(&mut self) -> bool {
        let Some(rx) = &self.rx else { return false };
        let before = self.results.len();
        loop {
            match rx.try_recv() {
                Ok(item) => self.results.push(item),
                Err(mpsc::TryRecvError::Empty) => return before != self.results.len(),
                Err(_) => {
                    self.rx = None;
                    return true;
                }
            }
        }
    }
    #[rustfmt::skip]
    pub fn handle_key(&mut self, k: KeyEvent) -> FindOutcome {
        let field = &mut self.fields[self.focus];
        match k.code {
            K::Esc | K::F(10) => {
                self.cancel.store(true, Relaxed);
                self.rx = None;
                return FindOutcome::Close;
            }
            K::Tab | K::BackTab => self.focus ^= 1,
            K::Char(c) if field.len()<1024 => { field.push(c); self.results.clear(); self.cursor=0; }
            K::Backspace => { field.pop(); self.results.clear(); self.cursor=0; }
            K::Up => self.cursor = self.cursor.saturating_sub(1),
            K::Down => self.cursor = (self.cursor+1).min(self.results.len().saturating_sub(1)),
            K::F(7) => self.start(),
            K::Enter if self.results.is_empty() => self.start(),
            K::F(5) => return FindOutcome::Panelize(self.results.iter().map(|r| r.0.clone()).collect()),
            K::Enter | K::F(3|4) => if let Some((path,line)) = self.results.get(self.cursor) {
                return match k.code {
                    K::F(3) => FindOutcome::View(path.clone()),
                    K::F(4) => FindOutcome::Edit(path.clone(), *line),
                    _ => FindOutcome::Chdir(path.parent().unwrap_or(&self.root).into()),
                };
            },
            _ => {}
        }
        if matches!(k.code,K::Char(_)|K::Backspace) {
            self.cancel.store(true, Relaxed);
            self.rx = None;
        }
        FindOutcome::Stay
    }
    pub fn draw(&self, area: Rect, b: &mut Buffer, t: &Theme, h: &mut HitMap, l: UiLang) {
        let title = format!(
            "{} ({}) {}",
            l.tr("Find File", "Найти файл"),
            self.results.len(),
            if self.running() {
                l.tr("searching...", "поиск...")
            } else {
                ""
            }
        );
        let mut m = dialog::spec(ModalKind::Form, &title);
        let labels = [l.tr("Name", "Имя"), l.tr("Content", "Содержимое")];
        m.blocks.push(ModalBlock::Fields(
            self.fields
                .iter()
                .enumerate()
                .map(|(i, v)| dialog::field(labels[i], v, self.focus == i))
                .collect(),
        ));
        let count = usize::from(area.height.min(26).saturating_sub(9)).max(1);
        let start = (self.cursor + 1).saturating_sub(count);
        let lines: Vec<_> = self
            .results
            .iter()
            .skip(start)
            .take(count)
            .map(|(p, n)| {
                let name = p.strip_prefix(&self.root).unwrap_or(p).display();
                sanitize(&n.map_or_else(|| name.to_string(), |n| format!("{name}:{n}")))
            })
            .collect();
        m.blocks.push(ModalBlock::ListRows(
            lines
                .iter()
                .enumerate()
                .map(|(i, label)| ListRow {
                    label,
                    active: i + start == self.cursor,
                })
                .collect(),
        ));
        let find = l.tr("Find", "Найти");
        let mut hints = vec![
            (
                K::Enter,
                "Enter",
                if self.results.is_empty() {
                    find
                } else {
                    l.tr("Open folder", "Открыть папку")
                },
            ),
            (K::Esc, "Esc", l.tr("Cancel", "Отмена")),
            (K::Tab, "Tab", l.tr("Field", "Поле")),
            (K::F(7), "F7", find),
        ];
        if !self.results.is_empty() {
            hints.extend([
                (K::F(3), "F3", l.tr("View", "Просмотр")),
                (K::F(4), "F4", l.tr("Edit", "Правка")),
                (K::F(5), "F5", l.tr("Panelize", "Выборка")),
            ]);
        }
        dialog::paint(area, b, t, h, m, &[], &hints);
    }
}
