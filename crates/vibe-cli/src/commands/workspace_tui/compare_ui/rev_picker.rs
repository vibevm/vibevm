#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::ui::system::modal::ListRow;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevPickerMode {
    Branch,
    Revision,
}
#[derive(Debug, PartialEq, Eq)]
pub enum RevPickerAction {
    Continue,
    Selected { rev: String, label: String },
    Cancelled,
}
struct Choice {
    current: bool,
    label: String,
    target: String,
}
pub struct RevPickerModal {
    root: PathBuf,
    mode: RevPickerMode,
    refs: Vec<Choice>,
    visible: Vec<usize>,
    query: String,
    cursor: usize,
    navigated: bool,
    loading: Job<Vec<Choice>>,
    resolving: Job<(String, String)>,
    pub(super) error: Option<String>,
}
impl RevPickerModal {
    pub fn start(root: PathBuf, mode: RevPickerMode) -> Self {
        let path = root.clone();
        let loading = spawn(move || {
            let refs = load_log_refs(&path).map_err(|e| e.to_string())?;
            let mut choices = Vec::new();
            for r in refs.by_oid.into_values().flatten() {
                if r.kind == LogRefKind::Head
                    || (mode == RevPickerMode::Branch && r.kind == LogRefKind::Tag)
                {
                    continue;
                }
                choices.push(Choice {
                    current: r.kind == LogRefKind::LocalBranch
                        && refs.head_branch.as_ref() == Some(&r.short_name),
                    label: if r.kind == LogRefKind::Tag {
                        format!("tags/{}", r.short_name)
                    } else {
                        r.short_name
                    },
                    target: r.ref_name,
                });
            }
            choices.sort_by(|a, b| a.label.cmp(&b.label));
            if mode == RevPickerMode::Revision {
                for label in ["HEAD~3", "HEAD~2", "HEAD~1", "HEAD"] {
                    choices.insert(
                        0,
                        Choice {
                            current: false,
                            label: label.into(),
                            target: label.into(),
                        },
                    );
                }
            }
            Ok(choices)
        });
        Self {
            root,
            mode,
            loading,
            refs: vec![],
            visible: vec![],
            query: String::new(),
            cursor: 0,
            navigated: false,
            resolving: None,
            error: None,
        }
    }
    fn filter(&mut self) {
        let query = self.query.to_lowercase();
        self.visible = self
            .refs
            .iter()
            .enumerate()
            .filter_map(|(i, r)| r.label.to_lowercase().contains(&query).then_some(i))
            .collect();
        self.cursor = 0;
        self.navigated = false;
    }
    pub fn busy(&self) -> bool {
        self.loading.is_some() || self.resolving.is_some()
    }
    pub fn poll(&mut self) -> RevPickerAction {
        if let Some(result) = ready(&mut self.loading) {
            match result {
                Ok(refs) => {
                    self.refs = refs;
                    self.filter();
                }
                Err(e) => self.error = Some(e),
            }
        }
        if let Some(result) = ready(&mut self.resolving) {
            match result {
                Ok((rev, label)) => return RevPickerAction::Selected { rev, label },
                Err(e) => self.error = Some(e),
            }
        }
        RevPickerAction::Continue
    }
    pub fn handle_mouse(&mut self, m: MouseEvent) {
        let code = match m.kind {
            MouseEventKind::ScrollUp => KeyCode::Up,
            MouseEventKind::ScrollDown => KeyCode::Down,
            _ => return,
        };
        self.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
    }
    pub fn handle_key(&mut self, k: KeyEvent) -> RevPickerAction {
        use RevPickerAction::*;
        if k.kind == KeyEventKind::Release {
            return Continue;
        }
        if k.code == KeyCode::Esc {
            return Cancelled;
        }
        if self.resolving.is_some() {
            return Continue;
        }
        let last = self.visible.len().saturating_sub(1);
        match k.code {
            KeyCode::Enter => {
                let (label, target) = if self.mode == RevPickerMode::Revision
                    && !self.query.is_empty()
                    && !self.navigated
                {
                    (self.query.clone(), self.query.clone())
                } else if let Some(&i) = self.visible.get(self.cursor) {
                    let r = &self.refs[i];
                    (r.label.clone(), r.target.clone())
                } else {
                    return Continue;
                };
                let path = self.root.clone();
                self.error = None;
                self.resolving = spawn(move || {
                    resolve_commit_ref(&path, &target)
                        .map(|rev| (rev, label))
                        .map_err(|e| e.to_string())
                });
                return Continue;
            }
            KeyCode::Up => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Down => self.cursor = (self.cursor + 1).min(last),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = last,
            KeyCode::PageUp => self.cursor = self.cursor.saturating_sub(8),
            KeyCode::PageDown => self.cursor = (self.cursor + 8).min(last),
            _ => {
                if input(k, &mut self.query) {
                    self.error = None;
                    self.filter();
                }
                return Continue;
            }
        }
        self.error = None;
        self.navigated = true;
        Continue
    }
    pub fn draw(&self, area: Rect, t: &Theme, l: UiLang, b: &mut Buffer) {
        let branch = self.mode == RevPickerMode::Branch;
        let title = if branch {
            l.tr("Compare with Branch", "Сравнить с веткой")
        } else {
            l.tr("Compare with Revision", "Сравнить с ревизией")
        };
        let prompt = format!(
            "{}: {}_",
            if branch {
                l.tr("Filter", "Фильтр")
            } else {
                l.tr("Revision", "Ревизия")
            },
            self.query
        );
        let current_label;
        let mut blocks = vec![ModalBlock::Heading(&prompt)];
        let error;
        if let Some(e) = &self.error {
            error = format!(
                "{}: {}",
                l.tr(
                    "Cannot resolve ref. Check the name",
                    "Не удалось найти ссылку. Проверьте имя"
                ),
                truncate_tail(e, 55, t.tier())
            );
            blocks.push(ModalBlock::Warning(&error));
        }
        if self.busy() {
            blocks.push(ModalBlock::Note(l.tr("Loading...", "Загрузка...")));
        } else if self.visible.is_empty() {
            blocks.push(ModalBlock::Note(
                l.tr("No matching refs", "Нет подходящих ссылок"),
            ));
        } else {
            let height = usize::from(area.height.saturating_sub(10).clamp(1, 12));
            let offset = (self.cursor + 1).saturating_sub(height);
            let visible = &self.visible[offset..self.visible.len().min(offset + height)];
            current_label = visible
                .iter()
                .map(|&i| &self.refs[i])
                .find(|r| r.current)
                .map(|r| format!("{} ({})", r.label, l.tr("current", "текущая")));
            blocks.push(ModalBlock::ListRows(
                visible
                    .iter()
                    .enumerate()
                    .map(|(i, &index)| ListRow {
                        label: if self.refs[index].current {
                            current_label.as_deref().unwrap_or(&self.refs[index].label)
                        } else {
                            &self.refs[index].label
                        },
                        active: i + offset == self.cursor
                            && (branch || self.navigated || self.query.is_empty()),
                    })
                    .collect(),
            ));
        }
        Modal::paint(
            area,
            &ModalSpec {
                kind: ModalKind::List,
                title,
                blocks,
                buttons: vec![],
                focused_button: 0,
                max_width: 76,
                max_height: 24,
                hint_entries: vec![
                    hint(
                        if t.tier() == Tier::T0 {
                            "Up/Down"
                        } else {
                            "↑/↓"
                        },
                        l.tr("select", "выбор"),
                        0,
                    ),
                    hint("Enter", l.tr("compare", "сравнить"), 1),
                    hint("Esc", l.tr("cancel", "отмена"), 2),
                ],
            },
            t,
            b,
        );
    }
}
