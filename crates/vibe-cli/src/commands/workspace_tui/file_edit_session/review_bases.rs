#![deny(unsafe_code)]
use super::{UiLang, encoding, regular, reload};
use crate::commands::tree::tui::ui::editor::{CompareBase, OpenClass};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Arc,
};
use vibe_wt::{WtEnv, local_history::HistoryReader};

const LIMIT: u64 = 100 * 1024 * 1024;
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ReviewBaseKind {
    Head,
    Index,
    Branch(String),
    Revision(String),
    LocalHistory(i64),
    Disk,
    BeforeExternal,
}
#[derive(Clone, Debug)]
pub(crate) struct LoadedBase {
    pub base: CompareBase,
    pub text: Arc<str>,
    pub label: String,
    pub indexable: bool,
}
#[derive(Clone, Debug)]
pub(crate) struct HistoryBaseEntry {
    pub id: i64,
    pub timestamp: u64,
    pub label: String,
    pub sha256: String,
}

// RepoContext discovery normally records an audit log. Comparisons must not
// create even that log, index locks or lazily fetched Git objects.
fn git(dir: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let mut command = Command::new("git");
    for var in vibe_wt::git::INHERITED_GIT_PATH_VARS {
        command.env_remove(var);
    }
    let mut child = command
        .current_dir(dir)
        .env("GIT_NO_LAZY_FETCH", "1")
        .args(["--no-optional-locks", "--no-pager"])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut raw = Vec::new();
    let read = child
        .stdout
        .take()
        .unwrap()
        .take(LIMIT + 1)
        .read_to_end(&mut raw);
    let status = child.wait()?;
    read?;
    ensure!(
        raw.len() as u64 <= LIMIT,
        "Comparison exceeds editor size limit"
    );
    ensure!(status.success(), "Git comparison unavailable: {}", args[0]);
    Ok(raw)
}
fn parse(dir: &Path, args: &[&str]) -> Result<String> {
    let mut cmd = vec!["rev-parse"];
    cmd.extend_from_slice(args);
    let mut bytes = git(dir, &cmd)?;
    if bytes.last() == Some(&b'\n') {
        bytes.pop();
    }
    Ok(String::from_utf8(bytes)?)
}
pub(super) fn location(path: &Path) -> Result<(PathBuf, PathBuf, Option<PathBuf>)> {
    let abs = std::path::absolute(path)?;
    let dir = abs.parent().context("missing parent")?.canonicalize()?;
    let file = dir.join(abs.file_name().context("missing name")?);
    let (root, common) = match parse(&dir, &["--show-toplevel"]) {
        Ok(root) => (
            PathBuf::from(root).canonicalize()?,
            Some(
                dir.join(parse(&dir, &["--git-common-dir"])?)
                    .canonicalize()?,
            ),
        ),
        Err(e) if dir.ancestors().any(|d| d.join(".git").exists()) => return Err(e),
        Err(_) => (dir, None),
    };
    let rel = file.strip_prefix(&root)?.to_owned();
    Ok((root, rel, common))
}
// Revalidate the snapshot on every switch, including changes made outside
// the editor. Resolve relative to the file, avoiding worktree discovery.
pub(super) fn git_snapshot(
    path: &Path,
    kind: &ReviewBaseKind,
    lang: UiLang,
    cached: &mut Option<(String, LoadedBase)>,
) -> Result<LoadedBase> {
    let dir = path.parent().context("missing parent")?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .context("invalid path")?;
    let head = matches!(kind, ReviewBaseKind::Head);
    let spec = if head {
        "HEAD^{commit}".into()
    } else {
        format!(":./{name}")
    };
    let id = parse(dir, &["--verify", "--end-of-options", &spec])?;
    let label = if head {
        "HEAD"
    } else {
        lang.tr("Index", "Индекс")
    };
    if let Some((key, b)) = cached
        && key == &id
        && b.label == label
    {
        return Ok(b.clone());
    }
    let object = if head {
        format!("{id}:./{name}")
    } else {
        id.clone()
    };
    let raw = git(dir, &["cat-file", "blob", &object])?;
    let base = if head {
        CompareBase::Head {
            oid: Some(id.clone()),
        }
    } else {
        CompareBase::Index {
            digest: Some(reload::sha(&raw)),
        }
    };
    let b = loaded(base, &raw, label.into())?;
    if raw.len() <= 4 * 1024 * 1024 {
        *cached = Some((id, b.clone()));
    }
    Ok(b)
}
fn history(path: &Path, env: &WtEnv) -> Result<(HistoryReader, String, PathBuf)> {
    ensure!(
        vibe_wt::config::load_user_prefs(env)?.history.enabled,
        "History disabled"
    );
    let (root, rel, common) = location(path)?;
    let store = match common {
        Some(dir) => dir.join("vwt/history"),
        None => env
            .history_nogit_dir()
            .context("missing history directory")?,
    };
    Ok((
        HistoryReader::open(&store)?,
        root.to_str().context("invalid worktree path")?.to_owned(),
        rel,
    ))
}
pub(crate) fn list_history_bases(path: &Path, env: &WtEnv) -> Vec<HistoryBaseEntry> {
    let Ok((reader, key, rel)) = history(path, env) else {
        return vec![];
    };
    let Ok(view) = reader.list_file(&key, &rel) else {
        return vec![];
    };
    view.entries
        .into_iter()
        .filter(|e| !e.is_binary && !e.is_marker_only && e.byte_len <= LIMIT)
        .filter_map(|e| {
            Some(HistoryBaseEntry {
                id: e.id,
                timestamp: e.updated_at_ms,
                label: e.label.unwrap_or_else(|| format!("#{}", e.id)),
                sha256: e.sha256?,
            })
        })
        .collect()
}
fn loaded(base: CompareBase, raw: &[u8], label: String) -> Result<LoadedBase> {
    ensure!(
        matches!(
            encoding::classify_open(raw.len(), raw),
            OpenClass::Full | OpenClass::PlainOnly
        ),
        "Not a text comparison"
    );
    let (text, info, _) = encoding::decode_bytes(raw);
    ensure!(!info.roundtrip_lossy, "Lossy comparison");
    let indexable = matches!(base, CompareBase::Head { .. } | CompareBase::Index { .. });
    Ok(LoadedBase {
        base,
        text: text.into(),
        label,
        indexable,
    })
}
pub(crate) fn load_base(
    path: &Path,
    kind: &ReviewBaseKind,
    saved_raw: Option<&[u8]>,
    before_external_raw: Option<&[u8]>,
    env: &WtEnv,
    lang: UiLang,
) -> Result<LoadedBase> {
    use ReviewBaseKind::*;
    match kind {
        Disk => {
            let disk;
            let raw = if let Some(raw) = saved_raw {
                raw
            } else {
                disk = reload::read_disk(path, regular(&fs::symlink_metadata(path)?)?, false)?;
                &disk
            };
            loaded(
                CompareBase::Disk {
                    sha256: reload::sha(raw),
                },
                raw,
                lang.tr("Saved", "Сохранённое").into(),
            )
        }
        BeforeExternal => {
            let raw = before_external_raw.context("Missing previous snapshot")?;
            loaded(
                CompareBase::BeforeExternal {
                    id: None,
                    sha256: reload::sha(raw),
                },
                raw,
                lang.tr("Before external edit", "До внешней правки").into(),
            )
        }
        LocalHistory(id) => {
            let (reader, key, rel) = history(path, env)?;
            let (entry, raw) = reader.show_revision(&key, &rel, *id, LIMIT)?;
            let label = entry.label.unwrap_or_else(|| format!("#{}", id));
            loaded(
                CompareBase::LocalHistory {
                    id: *id,
                    sha256: reload::sha(&raw),
                    label: label.clone(),
                },
                &raw,
                label,
            )
        }
        _ => {
            let (root, rel, common) = location(path)?;
            ensure!(common.is_some(), "Not a Git worktree");
            let rel = rel
                .iter()
                .map(|p| p.to_str().context("invalid path"))
                .collect::<Result<Vec<_>>>()?
                .join("/");
            let show = |oid: &str| {
                git(
                    &root,
                    &[
                        "show",
                        "--no-textconv",
                        "--no-ext-diff",
                        &format!("{oid}:{rel}"),
                    ],
                )
            };
            if matches!(kind, Index) {
                let raw = show("")?;
                return loaded(
                    CompareBase::Index {
                        digest: Some(reload::sha(&raw)),
                    },
                    &raw,
                    lang.tr("Index", "Индекс").into(),
                );
            }
            let name = match kind {
                Head => "HEAD",
                Branch(n) | Revision(n) => n,
                _ => unreachable!(),
            };
            let oid = parse(
                &root,
                &[
                    "--verify",
                    "--end-of-options",
                    &format!("{name}^{{commit}}"),
                ],
            )?;
            let raw = show(&oid)?;
            let base = match kind {
                Head => CompareBase::Head { oid: Some(oid) },
                Branch(n) => CompareBase::Branch {
                    name: n.clone(),
                    oid,
                },
                Revision(n) => CompareBase::Revision {
                    spec: n.clone(),
                    oid,
                },
                _ => unreachable!(),
            };
            loaded(base, &raw, name.into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ReviewBaseKind::*, *};
    use vibe_wt::local_history::{HistoryPrefs, HistoryReason, LocalHistoryStore, RecordRequest};
    fn snapshot(dir: &Path) -> Result<Vec<(PathBuf, std::time::SystemTime, Vec<u8>)>> {
        let mut items = vec![];
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            let meta = fs::metadata(&path)?;
            if meta.is_dir() {
                items.extend(snapshot(&path)?);
            }
            items.push((
                path.clone(),
                meta.modified()?,
                if meta.is_file() {
                    fs::read(path)?
                } else {
                    vec![]
                },
            ));
        }
        items.sort();
        Ok(items)
    }
    #[test]
    fn six_bases_leave_files_index_and_history_untouched() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        let path = root.join("test file.txt");
        let rel = Path::new("test file.txt");
        let mut env = WtEnv::default();
        env.home = Some(root.clone());
        env.vibe_settings = Some(root.join("settings"));
        let load = |kind| load_base(&path, &kind, None, Some(b"before"), &env, UiLang::En);
        fs::write(&path, b"\xff\xfeA\0")?;
        let initial = snapshot(&root)?;
        assert_eq!(&*load(Disk)?.text, "A");
        assert!(list_history_bases(&path, &env).is_empty());
        assert_eq!(initial, snapshot(&root)?);
        let run = |args: &[&str]| -> Result<()> {
            ensure!(
                Command::new("git")
                    .current_dir(&root)
                    .args(args)
                    .status()?
                    .success(),
                "fixture failed"
            );
            Ok(())
        };
        run(&["init", "-q"])?;
        fs::write(&path, "head")?;
        run(&["add", "."])?;
        run(&[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.org",
            "commit",
            "-qm",
            "initial",
        ])?;
        run(&["branch", "topic"])?;
        fs::write(&path, "index")?;
        run(&["add", "."])?;
        fs::write(&path, "disk")?;
        let store = LocalHistoryStore::open_git(&root.join(".git"), HistoryPrefs::default())?;
        store.record_bytes(RecordRequest {
            worktree_key: root.to_str().unwrap(),
            rel_path: rel,
            bytes: b"historic",
            reason: HistoryReason::Save,
            label: Some("saved"),
            op_id: None,
            is_delete: false,
        })?;
        let before = snapshot(&root)?;
        let entries = list_history_bases(&path, &env);
        assert_eq!(entries.len(), 1);
        let entry = &entries[0];
        assert_eq!(entry.label, "saved");
        assert!(entry.timestamp > 0);
        assert_eq!(entry.sha256.len(), 64);
        for (kind, text, indexable) in [
            (Head, "head", true),
            (Index, "index", true),
            (Revision("HEAD".into()), "head", false),
            (Branch("topic".into()), "head", false),
            (Disk, "disk", false),
            (BeforeExternal, "before", false),
            (LocalHistory(entry.id), "historic", false),
        ] {
            let b = load(kind)?;
            assert_eq!(&*b.text, text);
            assert_eq!(b.indexable, indexable);
        }
        assert!(load(Revision("--help".into())).is_err());
        assert!(load(LocalHistory(999)).is_err());
        assert_eq!(before, snapshot(&root)?);
        Ok(())
    }
}
