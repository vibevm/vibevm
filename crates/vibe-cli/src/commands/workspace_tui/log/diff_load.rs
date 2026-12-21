#![deny(unsafe_code)]
use super::*;
use git::CommitFileChange;
use std::process::{Command, Stdio};

pub(super) struct Manifest {
    pub root: PathBuf,
    pub before: Option<String>,
    pub after: Option<String>,
    pub files: Vec<CommitFileChange>,
}

impl Manifest {
    pub fn read(root: PathBuf, kind: ComparisonKind) -> Result<Self> {
        use ComparisonKind::*;
        let (before, after) = match kind {
            LoadCommitDiff(id) => {
                let details = git::load_commit_details(&root, &id)?;
                let parent = details.parents.first().cloned();
                // diff-tree without -m omits merges. Compare those to their first parent.
                if details.parents.len() < 2 {
                    return Ok(Self {
                        root,
                        before: parent,
                        after: Some(id),
                        files: details.files,
                    });
                }
                (parent.unwrap(), Some(id))
            }
            DiffTwoCommits(a, b) => (a, Some(b)),
            DiffCommitVsWt(a) => (a, None),
        };
        let output = Command::new("git")
            .current_dir(&root)
            .args([
                "--no-optional-locks",
                "diff",
                "--name-status",
                "-z",
                "-M",
                "--no-ext-diff",
                "--no-textconv",
                &before,
            ])
            .args(&after)
            .arg("--")
            .stdin(Stdio::null())
            .output()?;
        ensure!(output.status.success(), "Cannot list changed files");
        let mut fields = std::str::from_utf8(&output.stdout)?.split_terminator('\0');
        let mut files = Vec::new();
        while let Some(code) = fields.next() {
            let status = code.get(..1).context("Missing status")?;
            let mut path = || fields.next().map(str::to_owned).context("Missing path");
            files.push(CommitFileChange {
                status: status.into(),
                old_path: matches!(status, "R" | "C").then(&mut path).transpose()?,
                path: path()?,
            });
        }
        Ok(Self {
            root,
            before: Some(before),
            after,
            files,
        })
    }
    pub fn pair(&self, index: usize) -> Option<[DiffSideSpec; 2]> {
        let f = self.files.get(index)?;
        let revision = |rev: &str, path: &str| DiffSideSpec::Revision {
            worktree_root: self.root.clone(),
            rev: rev.into(),
            rel_path: path.into(),
            label: format!("{}:{path}", short(rev)),
        };
        let empty = || DiffSideSpec::Empty {
            label: f.path.clone(),
        };
        let left = match &self.before {
            Some(id) if f.status != "A" => revision(id, f.old_path.as_ref().unwrap_or(&f.path)),
            _ => empty(),
        };
        let right = match &self.after {
            _ if f.status == "D" => empty(),
            Some(id) => revision(id, &f.path),
            None => DiffSideSpec::File(self.root.join(&f.path)),
        };
        Some([left, right])
    }
    pub fn load(&self, index: usize, prefs: DiffPrefs, show: bool) -> Result<Loaded> {
        let file = self.files.get(index).context("No changed files")?;
        let limit = if show {
            HARD_DIFF_MAX_BYTES
        } else {
            DEFAULT_DIFF_MAX_BYTES
        };
        let read = |side| -> Result<git::RevisionBlob> {
            match side {
                s @ DiffSideSpec::Snapshot { .. } => s.read(limit),
                DiffSideSpec::Empty { .. } => Ok(git::RevisionBlob {
                    bytes: vec![],
                    truncated: false,
                    total_bytes: 0,
                    is_binary: false,
                    is_protected_secret: false,
                }),
                DiffSideSpec::Revision { rev, rel_path, .. } => {
                    git::read_revision_blob_bounded(&self.root, &rev, &rel_path, limit)?
                        .context("Missing revision file")
                }
                DiffSideSpec::File(_) => {
                    git::read_worktree_file_bounded(&self.root, &file.path, limit)?
                        .context("Missing working file")
                }
            }
        };
        let [left, right] = self.pair(index).unwrap();
        let writable = matches!(&right,DiffSideSpec::File(p) if std::fs::symlink_metadata(p).is_ok_and(|m|m.is_file()&&!m.permissions().readonly()));
        let (a, b) = (read(left)?, read(right)?);
        let bytes = a.total_bytes.max(b.total_bytes) as usize;
        let source = if a.truncated || b.truncated {
            DiffLimitState::TooLarge {
                bytes,
                lines: 0,
                hard_capped: bytes > HARD_DIFF_MAX_BYTES,
            }
        } else if a.is_binary || b.is_binary {
            DiffLimitState::Binary
        } else if let (Ok(l), Ok(r)) =
            (std::str::from_utf8(&a.bytes), std::str::from_utf8(&b.bytes))
        {
            DiffDocument::compare(l, r, prefs.whitespace, show)
        } else {
            DiffLimitState::Binary
        };
        let view = DiffViewState::new(source, prefs, Some(Path::new(&file.path)));
        Ok(Loaded {
            view,
            bytes: (a.bytes, b.bytes),
            writable,
        })
    }
}

pub(super) struct Loaded {
    pub view: DiffViewState,
    pub bytes: Bytes,
    pub writable: bool,
}
