#![deny(unsafe_code)]
//! Read-only bounded panelize presets and guarded saved filters.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{super::tui_store::TuiStoreLayout, *};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent};
use std::fs;

const PRESETS: [&str; 4] = [
    "Modified in Git",
    "Untracked in Git",
    "Large files (>1 MiB)",
    "Rust sources (*.rs)",
];
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub(super) struct SavedPanelizeFilter {
    pub name: String,
    pub glob_pattern: String,
    pub min_bytes: Option<u64>,
}
pub(super) fn load(layout: &TuiStoreLayout) -> anyhow::Result<Vec<SavedPanelizeFilter>> {
    match layout.read_bytes(&layout.files_dir().join("panelize_filters.json")) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e.into()),
    }
}
pub(super) fn save(layout: &TuiStoreLayout, filters: &[SavedPanelizeFilter]) -> anyhow::Result<()> {
    layout.write_bytes(
        &layout.files_dir().join("panelize_filters.json"),
        &serde_json::to_vec(filters)?,
    )?;
    Ok(())
}
fn glob(pattern: &str, name: &str) -> bool {
    let mask: Vec<_> = pattern.chars().collect();
    let mut matched = vec![false; mask.len() + 1];
    matched[0] = true;
    for (i, c) in mask.iter().enumerate() {
        matched[i + 1] = matched[i] && *c == '*';
    }
    for c in name.chars() {
        let mut prev = std::mem::take(&mut matched[0]);
        for (i, m) in mask.iter().enumerate() {
            let next = if *m == '*' {
                matched[i] || matched[i + 1]
            } else {
                prev && (*m == '?' || *m == c)
            };
            prev = std::mem::replace(&mut matched[i + 1], next);
        }
    }
    matched[mask.len()]
}
pub(super) fn matched_paths(
    root: &Path,
    filter: &SavedPanelizeFilter,
) -> anyhow::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0)];
    let mut visited = 0;
    while let Some((dir, depth)) = stack.pop() {
        let meta = fs::symlink_metadata(&dir)?;
        if !meta.is_dir() || vibe_reflink::is_symlink_or_junction(&meta) {
            continue;
        }
        for entry in fs::read_dir(dir)? {
            visited += 1;
            anyhow::ensure!(
                visited <= 100_000,
                "Panelize walk limit exceeded (100000 entries)"
            );
            let entry = entry?;
            let path = entry.path();
            let meta = fs::symlink_metadata(&path)?;
            if vibe_reflink::is_symlink_or_junction(&meta) {
                continue;
            }
            if meta.is_dir() && entry.file_name() != ".git" {
                anyhow::ensure!(depth < 64, "Panelize depth limit exceeded (64)");
                stack.push((path, depth + 1));
            } else if meta.is_file()
                && filter.min_bytes.is_none_or(|n| meta.len() >= n)
                && glob(&filter.glob_pattern, &entry.file_name().to_string_lossy())
            {
                paths.push(path);
            }
        }
    }
    paths.sort();
    Ok(paths)
}
pub(super) fn preset_paths(root: &Path, preset: usize) -> anyhow::Result<Vec<PathBuf>> {
    if preset >= 2 {
        return matched_paths(
            root,
            &SavedPanelizeFilter {
                name: PRESETS[preset].into(),
                glob_pattern: if preset == 3 { "*.rs" } else { "*" }.into(),
                min_bytes: (preset == 2).then_some(1_048_577),
            },
        );
    }
    let (repo, out) = vibe_wt::git::audit::without_preview_writes(|| {
        let repo = vibe_wt::RepoContext::discover(root)?;
        let out = repo.git(
            root,
            &[
                "--no-optional-locks",
                "status",
                "--porcelain=v1",
                "-z",
                "--untracked-files=all",
                "--",
                ".",
            ],
        )?;
        Ok((repo, out))
    })?;
    let top = repo
        .worktree_root
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("No checkout"))?;
    anyhow::ensure!(
        out.success,
        "Git status failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut records = out.stdout.split(|b| *b == 0);
    let mut paths = vec![];
    while let Some(record) = records.next() {
        if record.len() < 4 {
            continue;
        }
        let untracked = &record[..2] == b"??";
        let rename = record[..2].iter().any(|b| matches!(b, b'R' | b'C'));
        if rename {
            records.next();
        }
        if untracked != (preset == 1) || &record[..2] == b"!!" {
            continue;
        }
        #[cfg(unix)]
        let name = {
            use std::os::unix::ffi::OsStrExt;
            std::ffi::OsStr::from_bytes(&record[3..])
        };
        #[cfg(not(unix))]
        let name = std::ffi::OsStr::new(std::str::from_utf8(&record[3..])?);
        let path = top.join(name);
        if path.starts_with(root)
            && fs::symlink_metadata(&path)
                .is_ok_and(|m| m.is_file() && !vibe_reflink::is_symlink_or_junction(&m))
        {
            paths.push(path);
        }
    }
    paths.sort();
    paths.dedup();
    Ok(paths)
}
pub(super) struct PanelizeModal {
    root: PathBuf,
    layout: Option<TuiStoreLayout>,
    saved: Vec<SavedPanelizeFilter>,
    cursor: usize,
    fields: Option<[String; 3]>,
    field: usize,
    error: String,
}
impl PanelizeModal {
    pub(super) fn new(root: PathBuf, layout: Option<TuiStoreLayout>) -> Self {
        let result = layout.as_ref().map(load).transpose();
        let (saved, error) = match result {
            Ok(saved) => (saved.unwrap_or_default(), String::new()),
            Err(e) => (vec![], e.to_string()),
        };
        Self {
            root,
            layout,
            saved,
            cursor: 0,
            fields: None,
            field: 0,
            error,
        }
    }
    fn persist(&self, saved: &[SavedPanelizeFilter]) -> anyhow::Result<()> {
        save(
            self.layout
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("Settings unavailable"))?,
            saved,
        )
    }
    fn save_fields(&mut self) -> anyhow::Result<()> {
        let fields = self
            .fields
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("No saved filter form is open"))?;
        anyhow::ensure!(
            !fields[0].trim().is_empty() && !fields[1].is_empty(),
            "Name and glob are required"
        );
        let filter = SavedPanelizeFilter {
            name: fields[0].trim().into(),
            glob_pattern: fields[1].clone(),
            min_bytes: if fields[2].is_empty() {
                None
            } else {
                Some(fields[2].parse()?)
            },
        };
        let mut saved = self.saved.clone();
        saved.retain(|f| f.name != filter.name);
        saved.push(filter);
        self.persist(&saved)?;
        self.saved = saved;
        self.cursor = 3 + self.saved.len();
        self.fields = None;
        Ok(())
    }
    fn key(&mut self, k: KeyEvent) -> anyhow::Result<Option<(String, Vec<PathBuf>)>> {
        self.error.clear();
        if let Some(fields) = &mut self.fields {
            match k.code {
                K::Esc => self.fields = None,
                K::Tab => self.field = (self.field + 1) % 3,
                K::Backspace => {
                    fields[self.field].pop();
                }
                K::Char(c) if fields[self.field].len() < 256 => fields[self.field].push(c),
                K::Enter => self.save_fields()?,
                _ => {}
            }
            return Ok(None);
        }
        match k.code {
            K::Up => self.cursor = self.cursor.saturating_sub(1),
            K::Down => self.cursor = (self.cursor + 1).min(3 + self.saved.len()),
            K::Char('s') => {
                self.fields = Some([String::new(), "*".into(), String::new()]);
                self.field = 0;
            }
            K::Delete if self.cursor >= 4 => {
                let mut saved = self.saved.clone();
                saved.remove(self.cursor - 4);
                self.persist(&saved)?;
                self.saved = saved;
                self.cursor = self.cursor.min(3 + self.saved.len());
            }
            K::Enter => {
                return Ok(Some(if self.cursor < 4 {
                    (
                        PRESETS[self.cursor].into(),
                        preset_paths(&self.root, self.cursor)?,
                    )
                } else {
                    let f = &self.saved[self.cursor - 4];
                    (f.name.clone(), matched_paths(&self.root, f)?)
                }));
            }
            _ => {}
        }
        Ok(None)
    }
    pub(super) fn draw(
        &self,
        area: ratatui_core::layout::Rect,
        buf: &mut ratatui_core::buffer::Buffer,
        theme: &crate::commands::tree::tui::theme::Theme,
        h: &mut crate::commands::tree::tui::ui::hit_map::HitMap,
        l: UiLang,
    ) {
        use crate::commands::tree::tui::ui::system::modal::{ListRow, ModalBlock, ModalKind};
        let mut m = dialog::spec(
            if self.fields.is_some() {
                ModalKind::Form
            } else {
                ModalKind::List
            },
            l.tr("Panelize", "Выборка"),
        );
        let mut hints = vec![(K::Esc, "Esc", l.tr("Cancel", "Отмена"))];
        let labels;
        if let Some(fields) = &self.fields {
            let names = [
                l.tr("Name", "Имя"),
                l.tr("Glob (* and ?)", "Маска (* и ?)"),
                l.tr("Minimum bytes (optional)", "Минимум байт (необязательно)"),
            ];
            m.blocks.push(ModalBlock::Fields(
                fields
                    .iter()
                    .enumerate()
                    .map(|(i, v)| dialog::field(names[i], v, self.field == i))
                    .collect(),
            ));
            let reason = if fields[0].trim().is_empty() || fields[1].is_empty() {
                Some(l.tr("Name and glob are required", "Укажите имя и маску"))
            } else if !fields[2].is_empty() && fields[2].parse::<u64>().is_err() {
                Some(l.tr("Invalid size", "Неверный размер"))
            } else {
                None
            };
            if let Some(reason) = reason {
                m.blocks.push(ModalBlock::Warning(reason));
            } else {
                hints.insert(0, (K::Enter, "Enter", l.tr("Save", "Сохранить")));
            }
            hints.push((K::Tab, "Tab", l.tr("Field", "Поле")));
        } else {
            let presets = match l {
                UiLang::En => PRESETS,
                UiLang::Ru => [
                    "Изменённые в Git",
                    "Неотслеживаемые в Git",
                    "Большие файлы (>1 МиБ)",
                    "Исходники Rust (*.rs)",
                ],
            };
            labels = presets
                .into_iter()
                .map(String::from)
                .chain(self.saved.iter().map(|f| render::safe(&f.name)))
                .collect::<Vec<_>>();
            m.blocks.push(ModalBlock::ListRows(
                labels
                    .iter()
                    .enumerate()
                    .map(|(i, label)| ListRow {
                        label,
                        active: i == self.cursor,
                    })
                    .collect(),
            ));
            hints.extend([
                (K::Enter, "Enter", l.tr("Apply", "Применить")),
                (K::Char('s'), "s", l.tr("Save", "Сохранить")),
            ]);
            if self.cursor >= 4 {
                hints.push((K::Delete, "Del", l.tr("Delete", "Удалить")));
            }
        }
        if !self.error.is_empty() {
            m.blocks.push(ModalBlock::Warning(&self.error));
        }
        dialog::paint(area, buf, theme, h, m, &[], &hints);
    }
}
impl FileManagerWidget {
    pub(super) fn open_panelize(&mut self) {
        self.modal = Modal::Panelize(PanelizeModal::new(
            self.active_root().into(),
            TuiStoreLayout::discover(),
        ));
    }
    pub(super) fn panelize_key(&mut self, k: KeyEvent) {
        let Modal::Panelize(modal) = &mut self.modal else {
            return;
        };
        if k.code == K::Esc && modal.fields.is_none() {
            self.modal = Modal::None;
            return;
        }
        match modal.key(k) {
            Ok(Some((name, paths))) => {
                self.status = format!("Panelized {} file(s): {name}", paths.len());
                self.panes[self.focus].set_panelized(paths);
                self.modal = Modal::None;
            }
            Err(e) => modal.error = e.to_string(),
            _ => {}
        }
    }
}
