#![deny(unsafe_code)]
use super::*;
use std::cell::RefCell;
use vibe_wt::{WtEnv, WtResult, git_client as git};

pub(crate) struct LoadedDiff {
    pub key: Option<DiffKey>,
    pub partial: BTreeSet<usize>,
    pub rel_path: String,
    pub is_secret_masked: bool,
    pub view: RefCell<dv::DiffViewState>,
    pub whitespace: dv::WhitespaceMode,
    pub show: bool,
    pub wrap: bool,
    pub bytes: Arc<(Vec<u8>, Vec<u8>)>,
}

pub(super) fn load(
    root: &Path,
    key: Option<DiffKey>,
    rel_path: String,
    old: Option<String>,
    reveal: bool,
    prefs: dv::DiffPrefs,
    show: bool,
    preview: bool,
) -> WtResult<Reply> {
    vibe_wt::git::audit::without_preview_writes(|| {
        let protected =
            |p: &str| vibe_wt::ops_trash::is_protected_secret_or_config_path(Path::new(p));
        let masked = !reveal && (protected(&rel_path) || old.as_deref().is_some_and(protected));
        let pair = key.as_ref().map_or(DiffPair::HeadDisk, |k| k.pair);
        let mut partial = BTreeSet::new();
        let mut bytes = Default::default();
        let mut raw_hunks = vec![];
        let mut summary = None;
        let source = if masked {
            dv::DiffLimitState::Empty(String::new())
        } else {
            let repo = vibe_wt::RepoContext::discover(root)?;
            let snapshot = git::inspect_repo_snapshot(root)?;
            let head = snapshot.head_oid.as_deref();
            let entry = snapshot
                .changes
                .entries
                .iter()
                .find(|e| e.rel_path == rel_path);
            let limit = if show {
                dv::HARD_DIFF_MAX_BYTES
            } else {
                git::RAW_HUNK_SOFT_BYTES
            };
            if entry.is_some_and(|e| e.is_submodule) {
                dv::DiffLimitState::Binary
            } else {
                match pairs::read(pair, &repo, root, head, old.as_deref(), &rel_path, limit) {
                    Err(e) if e.to_string().contains("raw diff exceeds") => {
                        dv::DiffLimitState::TooLarge {
                            bytes: limit + 1,
                            lines: 0,
                            hard_capped: show,
                        }
                    }
                    Err(e) => return Err(e),
                    Ok((a, b, h)) => {
                        let link = entry.is_some_and(|e| e.is_symlink)
                            || root.join(&rel_path).is_symlink();
                        if !link && let Some(k) = &key {
                            anchors::verify_diff(&rel_path, &k.edits, &b, &h)?;
                        }
                        if !link
                            && pair != DiffPair::HeadDisk
                            && entry.is_some_and(|e| e.staged && e.unstaged)
                        {
                            partial = pairs::overlaps(
                                pair,
                                &repo,
                                root,
                                head,
                                old.as_deref(),
                                &rel_path,
                                limit,
                                &h,
                            )?;
                        }
                        summary = dv::ComparisonSummary::pointers(&a, &b);
                        let source = dv::compare_blobs(&a, &b, prefs.whitespace, show);
                        if !link && matches!(source, dv::DiffLimitState::Ready(_)) {
                            bytes = (a, b);
                            if pair != DiffPair::HeadDisk
                                || head.is_some()
                                    && entry.is_some_and(|e| e.kind != ChangeKind::Untracked)
                            {
                                raw_hunks = h;
                            }
                        }
                        source
                    }
                }
            }
        };
        let view = RefCell::new(dv::DiffViewState::new(
            source,
            prefs,
            Some(Path::new(&rel_path)),
        ));
        view.borrow_mut().summary = summary;
        let diff = LoadedDiff {
            wrap: layered_wrap(Some(root), vibe_core::settings::settings_dir().as_deref()),
            key,
            partial,
            rel_path: rel_path.clone(),
            is_secret_masked: masked,
            view,
            whitespace: prefs.whitespace,
            show,
            bytes: Arc::new(bytes),
        };
        Ok(if preview {
            Reply::Diff(rel_path, reveal, diff)
        } else {
            Reply::DiffAndHunks {
                rel_path,
                reveal_secrets: reveal,
                diff,
                raw_hunks,
            }
        })
    })
}

pub(crate) enum Partial {
    Revert {
        path: String,
        bytes: Arc<(Vec<u8>, Vec<u8>)>,
        hunks: Vec<RawHunk>,
        selection: HunkSelection,
    },
    Undo(git::RevertReceipt),
    Confirmed(Unbacked),
}
pub(crate) struct Unbacked {
    pub path: String,
    bytes: Arc<(Vec<u8>, Vec<u8>)>,
    after: Vec<u8>,
    pub lines: bool,
}
pub(crate) enum PartialOutcome {
    Saved(git::RevertReceipt),
    Restored,
    Reverted,
    Disabled(Unbacked),
}
impl Partial {
    pub fn run(self, root: &Path, env: &WtEnv) -> Result<PartialOutcome, String> {
        self.apply(root, env).map_err(|e| e.to_string())
    }
    fn apply(self, root: &Path, env: &WtEnv) -> WtResult<PartialOutcome> {
        match self {
            Self::Undo(receipt) => {
                git::undo_reversible_revert(root, env, &receipt).map(|_| PartialOutcome::Restored)
            }
            Self::Confirmed(change) => {
                vibe_wt::local_history::hooks::revert_hunk_or_lines_unbacked_confirmed(
                    root,
                    env,
                    &change.path,
                    &change.bytes.1,
                    &change.after,
                )?;
                Ok(PartialOutcome::Reverted)
            }
            Self::Revert {
                path,
                bytes,
                hunks,
                selection,
            } => {
                let after =
                    git::synthesize_partial_revert_bytes(&bytes.0, &bytes.1, &hunks, &selection)?;
                if !vibe_wt::config::load_user_prefs(env)?.history.enabled {
                    return Ok(PartialOutcome::Disabled(Unbacked {
                        path,
                        bytes,
                        after,
                        lines: selection.lines.is_some(),
                    }));
                }
                git::revert_hunk_or_lines_reversible(
                    root,
                    env,
                    &path,
                    &bytes.1,
                    &after,
                    "Revert selection",
                )
                .map(PartialOutcome::Saved)
            }
        }
    }
}
impl CommitScreenState {
    pub(super) fn partial(&mut self, action: Partial, lang: UiLang) {
        let env = WtEnv::from_process();
        #[cfg(test)]
        let env = self.history_env.clone().unwrap_or(env);
        self.notice = None;
        self.busy = true;
        self.enqueue(Command::Partial(action, env, lang));
    }
    pub(super) fn accept_partial(&mut self, result: Result<PartialOutcome, String>, lang: UiLang) {
        match result {
            Err(e) => self.overlay = Some(Overlay::RevertError(e)),
            Ok(PartialOutcome::Disabled(change)) => {
                self.danger(DangerAction::Unbacked(change), false, lang)
            }
            Ok(outcome) => {
                let (notice, receipt) = match outcome {
                    PartialOutcome::Saved(receipt) => (
                        lang.tr(
                            "Reverted · Ctrl+Z: undo",
                            "Откат выполнен · Ctrl+Z: отменить",
                        ),
                        Some(receipt),
                    ),
                    PartialOutcome::Restored => (
                        lang.tr(
                            "Restored from Local History",
                            "Восстановлено из локальной истории",
                        ),
                        None,
                    ),
                    PartialOutcome::Reverted => (
                        lang.tr(
                            "Reverted without backup",
                            "Откат выполнен без резервной копии",
                        ),
                        None,
                    ),
                    PartialOutcome::Disabled(_) => unreachable!(),
                };
                self.notice = Some(notice.into());
                self.last_revert_receipt = receipt;
                if let Some(path) = &self.diff_path {
                    self.selection.clear_hunks(path);
                }
                if let Some(root) = self.root.clone() {
                    self.activate(root);
                }
            }
        }
    }
    // Join by source coordinates, not by hunk ordinal: Git and Myers can split differently.
    pub(super) fn refresh_overlay(&self) {
        let Some((path, hunks)) = self.selectable_hunks() else {
            return;
        };
        let mut view = self.diff.as_ref().unwrap().view.borrow_mut();
        let Some(doc) = view.document() else { return };
        let mut overlay = dv::SelectionOverlay::default();
        let staged = self
            .diff_key
            .as_ref()
            .is_some_and(|k| k.pair == DiffPair::HeadIndex);
        let mut coords = BTreeMap::new();
        for h in hunks {
            if !self.owned(path, h.hunk_index) {
                continue;
            }
            for (i, line) in h.lines.iter().enumerate() {
                let key = (line.old_line, line.new_line);
                coords.insert(key, h.hunk_index);
                overlay.lines.insert(
                    key,
                    dv::LineCheckbox(if self.staging() {
                        staged
                    } else {
                        self.line_selected(path, h.hunk_index, i)
                    }),
                );
            }
        }
        for (i, block) in doc.changes.iter().enumerate() {
            let mut ids = BTreeSet::new();
            for p in &doc.pairs[block.pairs.clone()] {
                let (a, b) = doc.coordinates(*p);
                for k in [(a, None), (None, b)] {
                    if let Some(id) = coords.get(&k) {
                        ids.insert(*id);
                    }
                }
            }
            if ids.is_empty() {
                continue;
            }
            let expanded = ids
                .iter()
                .any(|id| self.expanded_hunks.contains(&(path.into(), *id)));
            let mut all = true;
            let mut any = false;
            for id in &ids {
                for l in &hunks[*id].lines {
                    let on = overlay.lines[&(l.old_line, l.new_line)].0;
                    all &= on;
                    any |= on;
                }
            }
            let state = if all {
                dv::CheckState::All
            } else if any {
                dv::CheckState::Partial
            } else {
                dv::CheckState::None
            };
            if self.staging() {
                let partial = &self.diff.as_ref().unwrap().partial;
                overlay.stage.insert(
                    i,
                    if ids.iter().any(|idx| partial.contains(idx)) {
                        dv::CheckState::Partial
                    } else {
                        state
                    },
                );
            }
            overlay.hunks.insert(
                i,
                dv::HunkCheckbox {
                    state,
                    expanded,
                    hunk_indices: ids.into_iter().collect(),
                },
            );
        }
        view.attach_selection_overlay(overlay);
    }
}

// The domain error can contain nested diagnostic wrappers and spec references.
// Keep those out of the interactive recovery dialog.
pub(super) struct Recovery {
    pub reason: String,
    pub fix: &'static str,
}
pub(super) fn recovery(error: &str, l: UiLang) -> Recovery {
    let lower = error.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    let (reason, fix) = if has(&["refresh the diff", "file changed", "drift"]) {
        (
            l.tr(
                "The file changed after the diff was loaded.",
                "Файл изменился после загрузки сравнения.",
            ),
            l.tr(
                "Fix: Refresh the diff (Ctrl+R).",
                "Решение: обновите сравнение (Ctrl+R).",
            ),
        )
    } else if has(&["excluded", "too large", "ineligible", "history.max_"]) {
        (
            l.tr(
                "Local History excludes this file.",
                "Файл исключён из локальной истории.",
            ),
            l.tr(
                "Fix: Check Local History exclusions and size limits.",
                "Решение: проверьте исключения и ограничения размера в локальной истории.",
            ),
        )
    } else if has(&["local history disabled"]) {
        (
            l.tr("Local History is disabled.", "Локальная история выключена."),
            l.tr(
                "Fix: Set [history] enabled = true.",
                "Решение: укажите [history] enabled = true.",
            ),
        )
    } else {
        (
            l.tr(
                "Cannot save or verify the Local History revision.",
                "Не удалось сохранить или проверить версию в локальной истории.",
            ),
            l.tr(
                "Fix: Check write permissions and disk space.",
                "Решение: проверьте права на запись и свободное место на диске.",
            ),
        )
    };
    Recovery {
        reason: format!("{}: {reason}", l.tr("Why", "Причина")),
        fix,
    }
}
#[cfg(test)]
pub(super) fn wrap_enabled(user: Option<&Path>) -> bool {
    layered_wrap(None, user)
}
fn layered_wrap(repo: Option<&Path>, user: Option<&Path>) -> bool {
    use vibe_settings::{
        agents::AgentSettings,
        loader::{LayeredRaw, load_layer},
    };
    let project = repo.map(|root| root.join(".vibe"));
    let load = |dir: Option<&Path>, file: &str| {
        dir.and_then(|d| load_layer(&d.join(file)).ok())
            .unwrap_or_default()
    };
    let raw = LayeredRaw {
        l1: load(user, "settings.toml"),
        l2: load(project.as_deref(), "settings.toml"),
        l3: load(project.as_deref(), "settings.local.toml"),
    };
    AgentSettings::resolve(&raw)
        .ok()
        .and_then(|s| s.values.get("editor")?.get("diff_word_wrap")?.as_bool())
        .unwrap_or(false)
}
#[test]
fn project_and_local_diff_wrap_override_user() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let project = root.join(".vibe");
    std::fs::create_dir(&project)?;
    let wrap = || layered_wrap(Some(root), Some(root));
    for (file, value) in [
        (root.join("settings.toml"), true),
        (project.join("settings.toml"), false),
        (project.join("settings.local.toml"), true),
    ] {
        std::fs::write(file, format!("agents.editor.diff_word_wrap = {value}"))?;
        assert_eq!(wrap(), value);
    }
    Ok(())
}

#[cfg(test)]
mod prefs_effects_tests;

#[test]
fn lfs_text_pointer_diff() {
    use crate::commands::tree::tui::theme::{PaletteName, Tier};
    let version = "version https://git-lfs.github.com/spec/v1";
    let data = format!("{version}\noid sha256:{}\nsize 100\n", "a".repeat(64));
    let b = data.as_bytes();
    let source = dv::compare_blobs(b"", b, dv::WhitespaceMode::None, false);
    assert!(matches!(source, dv::DiffLimitState::Ready(_)));
    let mut view = dv::DiffViewState::new(source, Default::default(), None);
    view.summary = dv::ComparisonSummary::pointers(b"", b);
    let mut buf =
        ratatui_core::buffer::Buffer::empty(ratatui_core::layout::Rect::new(0, 0, 110, 15));
    view.draw(
        buf.area,
        true,
        UiLang::En,
        &crate::commands::tree::tui::theme::Theme::new(PaletteName::MisanthropicDark, Tier::T3),
        &mut buf,
    );
    let text = buf.content.iter().map(|c| c.symbol()).collect::<String>();
    assert!(text.contains(version) && text.contains("Git LFS"), "{text}");
}
