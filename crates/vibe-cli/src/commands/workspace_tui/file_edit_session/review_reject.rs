#![deny(unsafe_code)]
use super::{
    review_ops::ReviewHunk,
    review_popup::{Intent, Popup},
    *,
};
use crate::commands::tree::tui::ui::editor::LineMapKey;
use vibe_wt::{
    RepoContext, WtEnv,
    local_history::{self as history, RevertHistoryPreflight as Policy},
};

pub(super) struct Rollback {
    key: LineMapKey,
    base: Arc<str>,
    bytes: Arc<[u8]>,
    hunk: Option<ReviewHunk>,
    policy: Policy,
}
impl FileEditSession {
    pub(crate) fn reject(&mut self, h: &ReviewHunk, l: UiLang) -> Result<()> {
        self.validate_review(h)?;
        self.prepare_reject(Some(h.clone()), l)
    }
    pub(crate) fn reject_all(&mut self, l: UiLang) -> Result<()> {
        self.prepare_reject(None, l)
    }
    fn rollback_route(&self, bytes: &[u8]) -> Result<(PathBuf, String, WtEnv, Policy)> {
        let path = self.path.canonicalize()?;
        let env = WtEnv::from_process();
        let git_root = RepoContext::discover(parent(&path)?)
            .ok()
            .and_then(|r| r.worktree_root);
        let root = git_root.clone().unwrap_or(parent(&path)?.to_path_buf());
        let rel = path
            .strip_prefix(root.canonicalize()?)?
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("Invalid path"))?
            .replace(std::path::MAIN_SEPARATOR, "/");
        let ignored = if git_root.is_none()
            || vibe_wt::config::load_user_prefs(&env)?
                .history
                .include_gitignored
        {
            false
        } else {
            let result = std::process::Command::new("git")
                .current_dir(&root)
                .args(["check-ignore", "-q", "--", &rel])
                .output()?;
            ensure!(
                matches!(result.status.code(), Some(0 | 1)),
                "Cannot determine history policy"
            );
            result.status.success()
        };
        let policy = history::preflight_reversible_revert(&root, &env, &rel, bytes, ignored)?;
        Ok((root, rel, env, policy))
    }
    fn prepare_reject(&mut self, hunk: Option<ReviewHunk>, l: UiLang) -> Result<()> {
        let map = self.map_ready()?;
        ensure!(!map.hunks.is_empty(), "No changes");
        let bytes = self.buffer_bytes(l)?;
        let (_, _, _, policy) = self.rollback_route(&bytes)?;
        let mut rows = vec![
            l.tr(
                "Buffer only. Undo with Ctrl+Z.",
                "Только в буфере. Отмена: Ctrl+Z.",
            )
            .into(),
        ];
        let confirm = hunk.is_none() || matches!(policy, Policy::Excluded(_));
        if let Policy::Excluded(reason) = &policy {
            rows.push(format!(
                "{}: {reason:?}",
                l.tr("No history snapshot", "Без снимка истории")
            ));
        }
        let title = if hunk.is_none() {
            l.tr("Reject all?", "Отклонить всё?")
        } else {
            l.tr("Reject change?", "Отклонить правку?")
        };
        let rollback = Rollback {
            key: map.key.clone(),
            base: self.live.base_text.clone(),
            bytes,
            hunk,
            policy,
        };
        if confirm {
            self.review = Some(Popup::new(title, rows, Intent::Reject(rollback)));
            Ok(())
        } else {
            self.finish_reject(rollback, l)
        }
    }
    pub(super) fn finish_reject(&mut self, r: Rollback, l: UiLang) -> Result<()> {
        ensure!(
            self.map_ready()?.key == r.key
                && self.live.base_text == r.base
                && self.buffer_bytes(l)? == r.bytes,
            "Buffer changed; reselect"
        );
        let (root, rel, env, policy) = self.rollback_route(&r.bytes)?;
        ensure!(policy == r.policy, "History policy changed");
        let doc = self.editor.document().rope();
        let (range, text, at_end) = if let Some(h) = r.hunk {
            self.validate_review(&h)?;
            let new = h.span.new_bytes;
            let old = h.span.old_lines;
            let text = r
                .base
                .split_inclusive('\n')
                .skip(old.start)
                .take(old.len())
                .collect::<String>();
            (
                doc.byte_to_char(new.start)..doc.byte_to_char(new.end),
                text,
                new.end == doc.len_bytes(),
            )
        } else {
            (0..doc.len_chars(), r.base.to_string(), true)
        };
        if matches!(policy, Policy::WillCapture) {
            let id = format!(
                "review-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)?
                    .as_nanos()
            );
            history::capture_before_reversible_revert(
                &root,
                &env,
                &rel,
                &r.bytes,
                "Review rollback",
                &id,
            )?;
        }
        match &mut self.editor {
            Source(e) => e.replace(range, &text),
            Markdown(e) => {
                e.apply_doc_edit(range, &text);
                if at_end {
                    e.trailing = self.live.base_tail;
                }
            }
        }
        self.refresh_line_map_now();
        Ok(())
    }
}
