//! Decode Git's byte-delimited inventory before any family state is changed.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::invalid;
use crate::{WtError, WtResult, canonicalize_with_parents, run_git};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

pub(super) struct Checkout {
    pub path: String,
    pub branch: Option<String>,
    pub oid: Option<String>,
    pub unborn: bool,
    pub prunable: bool,
    pub locked: bool,
}
pub(super) const READONLY_NO_NET_GIT_PREFIX: &[&str] = &[
    "--no-lazy-fetch",
    "-c",
    "protocol.allow=never",
    "-c",
    "core.fsmonitor=false",
    "--no-optional-locks",
];
pub(super) fn read_readonly(common: &Path) -> WtResult<Inventory> {
    let common = fs::canonicalize(common).map_err(|e| WtError::io(common, e))?;
    let mut args = READONLY_NO_NET_GIT_PREFIX.to_vec();
    args.extend(["--git-dir=.", "worktree", "list", "--porcelain", "-z"]);
    let output = run_git(
        &common,
        &args,
        &[("GIT_OPTIONAL_LOCKS", std::ffi::OsStr::new("0"))],
        None,
    )?;
    if !output.success {
        return Err(invalid("git worktree list failed"));
    }
    parse(&common, &output.stdout)
}
pub(super) fn observed(w: &Checkout) -> (super::PlaceAttachment, Option<super::HeadCursor>) {
    use super::{HeadCursor, PlaceAttachment as A};
    let a = if w.prunable || (!w.locked && !Path::new(&w.path).exists()) {
        A::Missing
    } else if w.unborn {
        A::Unborn {
            branch: w.branch.clone().unwrap_or_default(),
        }
    } else if let Some(branch) = &w.branch {
        A::Attached {
            branch: branch.clone(),
        }
    } else {
        A::Detached { oid: w.oid.clone() }
    };
    (
        a,
        Some(HeadCursor {
            head_oid: w.oid.clone(),
            attached_branch: w.branch.clone(),
            reflog_tip_entry: None,
        }),
    )
}
pub(super) type Inventory = BTreeMap<String, Checkout>;
pub(super) fn path_text(path: &Path) -> WtResult<String> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| invalid("non-UTF-8 worktree path unsupported in family schema v1"))
}
fn utf8(data: &[u8]) -> WtResult<&str> {
    std::str::from_utf8(data)
        .map_err(|_| invalid("non-UTF-8 worktree path or ref unsupported in family schema v1"))
}
fn line(data: &[u8]) -> WtResult<&str> {
    let text = utf8(data)?;
    Ok(text
        .strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))
        .unwrap_or(text))
}
fn admin_id(common: &Path, admin: &Path) -> WtResult<String> {
    let parent = common.join("worktrees");
    if admin.parent() != Some(&parent) {
        return Err(invalid("gitdir outside repository worktrees"));
    }
    let name = admin
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| invalid("invalid UTF-8 admin name"))?;
    Ok(format!("worktrees/{name}"))
}
fn identity(
    common: &Path,
    wt: &Path,
    offline: &mut Option<BTreeMap<PathBuf, Vec<PathBuf>>>,
) -> WtResult<String> {
    let marker = wt.join(".git");
    match fs::read(&marker) {
        Ok(data) => {
            let value = line(&data)?
                .strip_prefix("gitdir: ")
                .ok_or_else(|| invalid("invalid linked .git marker"))?;
            let admin = fs::canonicalize(wt.join(value)).map_err(|e| WtError::io(&marker, e))?;
            admin_id(common, &admin)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            // Offline checkouts still have an admin backlink, even after a lock and unplug.
            let index = match offline {
                Some(map) => map,
                None => {
                    let admins = common.join("worktrees");
                    let mut map: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
                    for entry in fs::read_dir(&admins).map_err(|e| WtError::io(&admins, e))? {
                        let admin = entry.map_err(|e| WtError::io(&admins, e))?.path();
                        let back = admin.join("gitdir");
                        let bytes = fs::read(&back).map_err(|e| WtError::io(&back, e))?;
                        map.entry(canonicalize_with_parents(&admin.join(line(&bytes)?)))
                            .or_default()
                            .push(admin);
                    }
                    offline.insert(map)
                }
            };
            let mut found = None;
            if let Some(admins) = index.get(&marker) {
                for admin in admins {
                    if found.replace(admin_id(common, admin)?).is_some() {
                        return Err(invalid("ambiguous offline worktree identity"));
                    }
                }
            }
            found.ok_or_else(|| invalid("cannot confirm offline worktree identity"))
        }
        Err(e) => Err(WtError::io(&marker, e)),
    }
}

pub(super) fn read(common: &Path) -> WtResult<Inventory> {
    let common = fs::canonicalize(common).map_err(|e| WtError::io(common, e))?;
    let output = run_git(
        &common,
        &["--git-dir=.", "worktree", "list", "--porcelain", "-z"],
        &[],
        None,
    )?;
    if !output.success {
        return Err(invalid(format!(
            "git worktree list failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    parse(&common, &output.stdout)
}
pub(super) fn parse(common: &Path, bytes: &[u8]) -> WtResult<Inventory> {
    if !bytes.ends_with(b"\0\0") {
        return Err(invalid("incomplete NUL worktree inventory"));
    }
    let mut fields = bytes[..bytes.len() - 1].split(|b| *b == 0).peekable();
    let mut result = BTreeMap::new();
    let mut offline = None;
    let mut first = true;
    while let Some(header) = fields.next() {
        if header.is_empty() && fields.peek().is_none() {
            break;
        }
        let raw = utf8(
            header
                .strip_prefix(b"worktree ")
                .ok_or_else(|| invalid("missing worktree record header"))?,
        )?;
        let p = PathBuf::from(raw);
        if !p.is_absolute() {
            return Err(invalid("non-absolute worktree path"));
        }
        let path = canonicalize_with_parents(&p);
        let mut bare = false;
        let mut oid = None;
        let mut branch = None;
        let mut detached = false;
        let mut prunable = false;
        let mut locked = false;
        let mut unborn = false;
        for field in fields.by_ref() {
            if field.is_empty() {
                break;
            }
            match field {
                b"bare" if !bare => bare = true,
                b"detached" if !detached => detached = true,
                _ if field.starts_with(b"HEAD ") && oid.is_none() => {
                    oid = Some(utf8(&field[5..])?.to_owned())
                }
                _ if field.starts_with(b"branch refs/heads/") && branch.is_none() => {
                    branch = Some(utf8(&field[18..])?.to_owned())
                }
                b"prunable" => prunable = true,
                _ if field.starts_with(b"prunable ") => prunable = true,
                b"locked" => locked = true,
                _ if field.starts_with(b"locked ") => locked = true,
                _ => return Err(invalid("unknown or duplicate worktree record field")),
            }
        }
        if bare {
            if !first || oid.is_some() || branch.is_some() || detached {
                return Err(invalid("invalid bare worktree record"));
            }
        } else {
            if branch.is_some()
                && !detached
                && oid
                    .as_deref()
                    .is_none_or(|h| matches!(h.len(), 40 | 64) && h.bytes().all(|b| b == b'0'))
            {
                oid = None;
                unborn = true;
            } else if !oid.as_deref().is_some_and(super::is_valid_hex_oid)
                || branch.is_some() == detached
            {
                return Err(invalid("incomplete worktree record"));
            }
            let id = if first {
                "primary".to_owned()
            } else {
                identity(common, &path, &mut offline)?
            };
            if result
                .insert(
                    id,
                    Checkout {
                        path: path_text(&path)?,
                        branch,
                        oid,
                        unborn,
                        prunable,
                        locked,
                    },
                )
                .is_some()
            {
                return Err(invalid("duplicate Git worktree admin identity"));
            }
        }
        first = false;
    }
    Ok(result)
}
