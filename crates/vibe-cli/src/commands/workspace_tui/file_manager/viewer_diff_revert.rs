#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::ui::system::modal::{Modal, ModalButton, ModalSpec};

pub(super) struct Prompt {
    pub(super) kind: ModalKind,
    text: String,
    after: Option<Vec<u8>>,
    unbacked: bool,
    confirm: bool,
}
impl Prompt {
    pub(super) fn draw(&self, a: Rect, t: &Theme, b: &mut Buffer, l: UiLang) {
        let danger = self.kind == ModalKind::Danger;
        let mut buttons = vec![ModalButton {
            label: if danger {
                l.tr("Cancel", "Отмена")
            } else {
                l.tr("Close", "Закрыть")
            },
            destructive: false,
            enabled: true,
        }];
        if danger {
            buttons.push(ModalButton {
                label: l.tr("Revert", "Откатить"),
                destructive: true,
                enabled: true,
            });
        }
        let spec = ModalSpec {
            kind: self.kind,
            title: l.tr("Revert changes", "Откат изменений"),
            blocks: vec![ModalBlock::Paragraph(&self.text)],
            buttons,
            focused_button: self.confirm as usize,
            max_width: 80,
            max_height: u16::MAX,
            hint_entries: vec![HintEntry {
                key: if danger { "Tab" } else { "Enter, Esc" },
                label: if danger {
                    l.tr(
                        "select · Enter: confirm · Esc: cancel",
                        "выбор · Enter: подтвердить · Esc: отмена",
                    )
                } else {
                    l.tr("close", "закрыть")
                },
                priority: 0,
                is_help: false,
            }],
        };
        Modal::paint(a, &spec, t, b);
    }
}
// A file pair has no Git base. Project exactly the displayed block onto the
// original byte slices, preserving CRLF and missing final newlines.
fn target(view: &DiffViewState, bytes: &Bytes, line: bool) -> Result<Vec<u8>> {
    let doc = view.document().ok_or_else(|| anyhow::anyhow!("No diff"))?;
    ensure!(
        doc.whitespace == WhitespaceMode::None,
        "Restore exact whitespace comparison first"
    );
    let row = view.projection.rows.get(view.cursor);
    let (block, selected) = match row {
        Some(DiffRow::HunkHeader(i)) if !line => (&doc.changes[*i], None),
        Some(DiffRow::CodePair { row_id, .. }) => (
            doc.changes
                .iter()
                .find(|c| c.pairs.contains(row_id))
                .ok_or_else(|| anyhow::anyhow!("Select a changed line"))?,
            line.then_some(*row_id),
        ),
        _ => anyhow::bail!("Select a changed line"),
    };
    let old = bytes.0.split_inclusive(|c| *c == b'\n').collect::<Vec<_>>();
    let new = bytes.1.split_inclusive(|c| *c == b'\n').collect::<Vec<_>>();
    let mut lines = Vec::new();
    let mut ranges = Vec::new();
    for id in block.pairs.clone() {
        let p = doc.pairs[id];
        let start = lines.len();
        if let Some(i) = p.old_idx {
            lines.push(git::RawDiffLine {
                kind: git::RawLineKind::Removed,
                old_line: Some(i + 1),
                new_line: None,
                raw_bytes: old[i].to_vec(),
            });
        }
        if let Some(i) = p.new_idx {
            lines.push(git::RawDiffLine {
                kind: git::RawLineKind::Added,
                old_line: None,
                new_line: Some(i + 1),
                raw_bytes: new[i].to_vec(),
            });
        }
        if selected == Some(id) {
            ranges.push(git::LineRange {
                start,
                end: lines.len() - 1,
            });
        }
    }
    let h = git::RawHunk {
        hunk_index: 0,
        old_start: block.start_old,
        old_count: block.old_count,
        new_start: block.start_new,
        new_count: block.new_count,
        lines,
    };
    Ok(git::synthesize_partial_revert_bytes(
        &bytes.0,
        &bytes.1,
        &[h],
        &git::HunkSelection {
            hunk_index: 0,
            lines: selected.map(|_| ranges),
        },
    )?)
}
impl PairViewer {
    pub(super) fn revert(&mut self, code: K) {
        let v = self.view.get_mut();
        let l = self.lang.get();
        if matches!(v.source(), DiffLimitState::TooLarge { .. }) {
            self.notice = Some(
                l.tr(
                    "Load the full comparison first",
                    "Сначала загрузите сравнение полностью",
                )
                .into(),
            );
            return;
        }
        if code == K::F(8) {
            self.prompt = Some(Prompt {
                kind: ModalKind::Danger,
                text: format!(
                    "{} {}?",
                    l.tr(
                        "Replace the entire right file with the left file:",
                        "Заменить правый файл целиком содержимым левого:"
                    ),
                    self.pair[1].label()
                ),
                after: Some(self.bytes.0.clone()),
                unbacked: false,
                confirm: false,
            });
            return;
        }
        match target(v, &self.bytes, code == K::Char('U')) {
            Ok(after) => self.apply(after, false),
            Err(e) => self.notice = Some(e.to_string()),
        }
    }
    pub(super) fn prompt_key(&mut self, k: KeyEvent) {
        let mut p = self.prompt.take().unwrap();
        match k.code {
            K::Esc => return,
            K::Enter => {
                if p.confirm
                    && let Some(after) = p.after
                {
                    self.apply(after, p.unbacked);
                }
                return;
            }
            K::Tab | K::Left | K::Right if p.after.is_some() => p.confirm = !p.confirm,
            _ => {}
        }
        self.prompt = Some(p);
    }
    fn apply(&mut self, after: Vec<u8>, unbacked: bool) {
        let l = self.lang.get();
        let env = &self.env;
        let write = || -> Result<bool> {
            let path = self.pair[1].path();
            let (parent, file) = parts(path)?;
            let repo = vibe_wt::RepoContext::discover(parent).ok();
            let root = repo
                .as_ref()
                .and_then(|r| r.worktree_root.as_deref())
                .filter(|p| path.starts_with(p))
                .unwrap_or(parent);
            let name = if root == parent {
                file.to_owned()
            } else {
                path.strip_prefix(root)?
                    .to_str()
                    .ok_or_else(|| anyhow::anyhow!("Invalid path"))?
                    .replace(std::path::MAIN_SEPARATOR, "/")
            };
            if unbacked {
                vibe_wt::local_history::hooks::revert_hunk_or_lines_unbacked_confirmed(
                    root,
                    env,
                    &name,
                    &self.bytes.1,
                    &after,
                )?;
            } else {
                if !vibe_wt::config::load_user_prefs(env)?.history.enabled {
                    return Ok(false);
                }
                git::revert_hunk_or_lines_reversible(
                    root,
                    env,
                    &name,
                    &self.bytes.1,
                    &after,
                    "Revert comparison",
                )?;
            }
            Ok(true)
        };
        match write() {
            Ok(true)=>self.reload(),
            Ok(false)=>self.prompt=Some(Prompt {
                kind:ModalKind::Danger,
                text:l.tr(
                    "Local History is disabled. Revert without undo? Enable: Settings → Local History",
                    "Локальная история выключена. Откатить без возможности отмены? Включить: Настройки → Локальная история",
                ).into(),
                after:Some(after),unbacked:true,confirm:false,
            }),
            Err(e)=>self.prompt=Some(Prompt {
                kind:ModalKind::Message,
                text:format!("{} {}. {}",l.tr("Revert cancelled:","Откат отменён:"),sanitize(&e.to_string()),l.tr("Check Local History permissions and refresh the comparison.","Проверьте права локальной истории и обновите сравнение.")),
                after:None,unbacked:false,confirm:false,
            }),
        }
    }
}
