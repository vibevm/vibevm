#![deny(unsafe_code)]
//! Review intents are tied to both a map publication and a saved CL identity.
use super::{
    review_popup::{Intent, Popup},
    *,
};
use crate::commands::tree::tui::ui::editor::{
    CompareBase, LineMap, LineMapHunk, LineMapKey, LineMapStatus,
};
use std::ops::Range;
use vibe_wt::{
    RepoContext,
    git_client::{
        self as git,
        file_changes::{ChangeStage, CommitMode},
    },
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReviewHunk {
    pub key: LineMapKey,
    pub span: LineMapHunk,
    pub dirty: bool,
    pub saved: Option<git::HunkChangeStatus>,
}
impl ReviewHunk {
    pub(super) fn line(&self) -> usize {
        self.span
            .new_lines
            .start
            .saturating_sub(usize::from(self.span.new_lines.is_empty()))
    }
    pub(super) fn staged(&self) -> bool {
        self.saved
            .as_ref()
            .is_some_and(|h| h.stage == ChangeStage::Staged)
    }
    pub(super) fn target(&self) -> Result<&git::HunkChangeStatus> {
        self.saved.as_ref().ok_or_else(|| {
            anyhow::anyhow!(
                "No exact HEAD → disk target; reselect / Нет точного соответствия HEAD → диск"
            )
        })
    }
}
fn overlaps(a: &Range<usize>, b: &Range<usize>) -> bool {
    if a.is_empty() || b.is_empty() {
        a.start <= b.end && b.start <= a.end
    } else {
        a.start < b.end && b.start < a.end
    }
}
impl FileEditSession {
    pub(super) fn map_ready(&self) -> Result<&LineMap> {
        let m = self
            .live
            .latest
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Refresh changes / Обновите изменения"))?;
        ensure!(
            m.status == LineMapStatus::Ready
                && !m.has_stale()
                && m.key.doc_version == self.editor.document().version(),
            "Changes stale; refresh / Обновите изменения"
        );
        Ok(m)
    }
    pub(crate) fn review_hunks(&self) -> Result<Vec<ReviewHunk>> {
        let m = self.map_ready()?;
        let fc = self.live.disk.as_ref().and_then(|d| d.file_changes());
        let disk = &self.live.disk_rope;
        let dirty = if &self.live.snapshot == disk {
            None
        } else {
            let base = CompareBase::Disk {
                sha256: self.saved_sha256.unwrap_or_default(),
            };
            let key = LineMapKey::new(m.key.doc_epoch, m.key.doc_version, &base, m.key.cl_revision);
            let map = LineMap::compute(
                base,
                key,
                &disk.to_string(),
                &self.live.snapshot.to_string(),
                false,
            );
            ensure!(
                map.status == LineMapStatus::Ready,
                "Cannot compare disk and buffer"
            );
            Some(map)
        };
        Ok(m.hunks
            .iter()
            .map(|h| {
                let r = &h.new_lines;
                let mut shift = 0isize;
                let mut touched = false;
                if let Some(changes) = &dirty {
                    for d in &changes.hunks {
                        if overlaps(r, &d.new_lines) {
                            touched = true;
                            break;
                        }
                        if d.new_lines.end <= r.start {
                            shift += d.old_lines.len() as isize - d.new_lines.len() as isize;
                        }
                    }
                }
                let at = r.start.saturating_add_signed(shift);
                let range = at..at + r.len();
                let mut exact = fc.into_iter().flat_map(|f| &f.hunks).filter(|s| {
                    !touched
                        && s.disk == range
                        && match m.base {
                            CompareBase::Head { .. } => s.head == h.old_lines,
                            CompareBase::Index { .. } => s.index == h.old_lines,
                            _ => false,
                        }
                });
                let saved = exact.next().filter(|_| exact.next().is_none()).cloned();
                ReviewHunk {
                    key: m.key.clone(),
                    span: h.clone(),
                    dirty: touched,
                    saved,
                }
            })
            .collect())
    }
    pub(super) fn current_review(&self) -> Result<ReviewHunk> {
        let line = self.location().position.line;
        let mut hunks = self
            .review_hunks()?
            .into_iter()
            .filter(|h| h.line() == line || h.span.new_lines.contains(&line));
        let h = hunks
            .next()
            .ok_or_else(|| anyhow::anyhow!("Select a change / Выберите правку"))?;
        ensure!(hunks.next().is_none(), "Ambiguous change");
        Ok(h)
    }
    pub(super) fn checked_file(&self) -> Result<(PathBuf, git::FileChanges)> {
        let m = self.map_ready()?;
        ensure!(
            matches!(m.base, CompareBase::Head { .. } | CompareBase::Index { .. }),
            "Requires HEAD or Index; use Restore / Нужна база HEAD или индекс: Вернуть как было"
        );
        let fc = self
            .live
            .disk
            .as_ref()
            .and_then(|d| d.file_changes())
            .ok_or_else(|| anyhow::anyhow!("Git unavailable"))?;
        let root = RepoContext::discover(parent(&self.path)?)?
            .worktree_root
            .ok_or_else(|| anyhow::anyhow!("No worktree"))?;
        let now = git::file_changes(&root, &fc.place_id, &fc.path)?;
        ensure!(
            now.revision == fc.revision
                && now.mode == fc.mode
                && self.saved_sha256 == Some(reload::sha(&fs::read(&self.path)?)),
            "Git changed; refresh / Обновите изменения Git"
        );
        Ok((root, now))
    }
    pub(super) fn refresh_review(&mut self) {
        self.refresh_git_changes();
        self.refresh_line_map_now();
    }
    pub(super) fn validate_review(&self, h: &ReviewHunk) -> Result<()> {
        ensure!(
            self.review_hunks()?.contains(h),
            "Stale change / Правка устарела"
        );
        Ok(())
    }
    pub(crate) fn accept(&mut self, h: &ReviewHunk, next: bool, l: UiLang) -> Result<()> {
        self.validate_review(h)?;
        let (root, f) = self.checked_file()?;
        ensure!(
            self.editor.selected().is_none(),
            "Clear selected lines first / Снимите выделение строк"
        );
        if h.dirty {
            self.review = Some(Popup::save(l, Intent::Save(h.clone(), next)));
            return Ok(());
        }
        git::accept_hunk(
            &root,
            &f.place_id,
            &f.path,
            &git::HunkTarget::Key(h.target()?.key.clone()),
            &git::AcceptHunkOptions {
                interactive_tty: true,
                user_settings_path: self.review_settings.clone(),
                ..Default::default()
            },
        )?;
        self.refresh_review();
        if next {
            self.review_step(true)?;
        }
        Ok(())
    }
    pub(super) fn saved_accept(
        &mut self,
        h: ReviewHunk,
        next: bool,
        busy: bool,
        sink: &dyn HistorySink,
        l: UiLang,
    ) -> Result<()> {
        self.validate_review(&h)?;
        let (_, old) = self.checked_file()?;
        let before = self.live.base_text.clone();
        let snapshot = self.live.snapshot.clone();
        self.save(busy, sink, l)?;
        self.refresh_line_map_now();
        let (_, new) = self.checked_file()?;
        let matches = self
            .review_hunks()?
            .into_iter()
            .filter(|n| {
                n.span.old_lines == h.span.old_lines && n.span.new_lines == h.span.new_lines
            })
            .collect::<Vec<_>>();
        ensure!(
            old.revision.head_oid == new.revision.head_oid
                && old.revision.index_digest == new.revision.index_digest
                && before == self.live.base_text
                && snapshot == self.live.snapshot
                && matches.len() == 1
                && !matches[0].dirty
                && matches[0].saved.is_some(),
            "Saved; reselect change / Сохранено, выберите правку заново"
        );
        self.accept(&matches[0], next, l)
    }
    pub(crate) fn unstage(&mut self, h: &ReviewHunk) -> Result<()> {
        self.validate_review(h)?;
        let (root, f) = self.checked_file()?;
        let s = h.target()?;
        ensure!(h.staged(), "Select a staged change");
        // Only a unique HEAD → index patch with the same removed and added
        // bytes may be reversed. Line numbers on the two sides can collide.
        let mut selection = git::StageSelection {
            path: f.path,
            hunks: vec![],
            lines: vec![],
        };
        let preview = git::preview_stage_selection(&root, std::slice::from_ref(&selection), true)?;
        let mut matches = preview
            .iter()
            .flat_map(|entry| &entry.hunk_keys)
            .enumerate()
            .filter(|(_, key)| {
                key.old_start0 == s.key.old_start0
                    && key.old_len == s.key.old_len
                    && key.removed == s.key.removed
                    && key.added == s.key.added
            });
        let Some((ordinal, _)) = matches.next() else {
            anyhow::bail!("No exact index hunk")
        };
        ensure!(matches.next().is_none(), "Ambiguous index hunk");
        selection.hunks.push(ordinal + 1);
        self.checked_file()?;
        git::unstage_selection(&root, &[selection])?;
        self.refresh_review();
        Ok(())
    }
    pub(crate) fn move_to_changelist(&mut self, h: &ReviewHunk, list: &str) -> Result<()> {
        self.validate_review(h)?;
        let (root, f) = self.checked_file()?;
        ensure!(f.mode == CommitMode::Changelists, "Not in changelists mode");
        git::move_to_changelist(
            &root,
            &f.place_id,
            list,
            None,
            &[],
            &[h.target()?.key.clone()],
        )?;
        self.refresh_review();
        Ok(())
    }
    pub(crate) fn accept_all(&mut self, l: UiLang) -> Result<()> {
        let (root, f) = self.checked_file()?;
        let plan =
            git::inspect_accept_all(&root, &f.place_id, &f.path, self.review_settings.as_deref())?;
        ensure!(plan.file_revision == f.revision, "Stale plan");
        let hunks = self.review_hunks()?;
        let dirty = hunks.iter().filter(|h| h.dirty).count();
        let split =
            plan.immediate && plan.mode == CommitMode::Changelists && plan.is_split_across_lists;
        let keys = if split {
            &plan.active_list_hunks
        } else {
            &plan.eligible_hunks
        };
        let targets: Vec<_> = keys
            .iter()
            .filter(|k| {
                hunks
                    .iter()
                    .filter(|h| h.saved.as_ref().is_some_and(|s| s.key == **k))
                    .count()
                    == 1
            })
            .cloned()
            .map(git::HunkTarget::Key)
            .collect();
        let n = if plan.immediate {
            targets.len()
        } else {
            f.hunks.len()
        };
        let ru = match (n % 10, n % 100) {
            (_, 11..=14) => "изменений",
            (1, _) => "изменение",
            (2..=4, _) => "изменения",
            _ => "изменений",
        };
        let noun = l.tr(if n == 1 { "change" } else { "changes" }, ru);
        let from_list = |name: &str| match l {
            UiLang::Ru => format!("из списка «{name}»"),
            UiLang::En => format!("from list \"{name}\""),
        };
        let mut rows = vec![];
        if plan.immediate {
            ensure!(
                self.editor.selected().is_none(),
                "Clear selected lines first / Снимите выделение строк"
            );
            let list = if plan.mode == CommitMode::Changelists {
                plan.list_breakdown
                    .iter()
                    .find(|list| list.active || !split)
                    .map(|list| format!(" {}", from_list(&list.list_name)))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            rows.push(format!(
                "{}: {n} {noun}{list}.",
                l.tr("One commit", "Один коммит")
            ));
            if let Some(first) = targets.first() {
                let msg = git::resolve_accept_message(
                    &root,
                    &f.place_id,
                    &f.path,
                    first,
                    self.review_settings.as_deref(),
                )?;
                rows.push(format!("{}: {}", l.tr("Message", "Сообщение"), msg.message));
            }
        } else {
            rows.push(format!("{}: {n} {noun}.", l.tr("Stage", "В индекс")));
        }
        let mut excluded = Vec::new();
        if dirty > 0 {
            let ru = if dirty % 10 == 1 && dirty % 100 != 11 {
                "несохранённое"
            } else {
                "несохранённых"
            };
            excluded.push(match l {
                UiLang::Ru => format!("  {dirty} {ru} — сначала сохраните"),
                UiLang::En => format!("  {dirty} unsaved — save first"),
            });
        }
        if split {
            for list in plan
                .list_breakdown
                .iter()
                .filter(|x| !x.active && !x.hunk_keys.is_empty())
            {
                excluded.push(format!(
                    "  {} {}",
                    list.hunk_keys.len(),
                    from_list(&list.list_name)
                ));
            }
        }
        if plan.immediate {
            let ambiguous = plan.excluded_ambiguous_count
                + hunks
                    .iter()
                    .filter(|h| !h.dirty && h.saved.is_none())
                    .count();
            if ambiguous > 0 {
                excluded.push(format!(
                    "  {ambiguous} {}",
                    l.tr("ambiguous", "неоднозначных")
                ));
            }
        }
        if !excluded.is_empty() {
            rows.push(l.tr("Not included:", "Не войдут:").into());
            rows.extend(excluded);
        }
        self.review = Some(Popup::new(
            l.tr("Accept file changes", "Принять изменения файла"),
            rows,
            Intent::Bulk {
                plan,
                targets,
                dirty,
                key: self.map_ready()?.key.clone(),
            },
        ));
        Ok(())
    }
    pub(super) fn confirm_all(
        &mut self,
        plan: git::BulkAcceptPlan,
        targets: Vec<git::HunkTarget>,
    ) -> Result<()> {
        let (root, f) = self.checked_file()?;
        ensure!(
            git::inspect_accept_all(&root, &f.place_id, &f.path, self.review_settings.as_deref())?
                == plan,
            "Plan changed; reselect"
        );
        if plan.immediate {
            git::accept_hunks_bulk_checked(
                &root,
                &f.place_id,
                &f.path,
                &targets,
                &git::AcceptHunkOptions {
                    interactive_tty: true,
                    user_settings_path: self.review_settings.clone(),
                    immediate_override: Some(true),
                    ..Default::default()
                },
                Some(&plan.file_revision),
            )?;
        } else {
            git::stage_selection(
                &root,
                &[git::StageSelection {
                    path: f.path,
                    hunks: vec![],
                    lines: vec![],
                }],
            )?;
        }
        self.refresh_review();
        Ok(())
    }
}
