//! Recovery refs: write canonical names, retain ambiguous legacy evidence.
#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use super::*;
use std::sync::atomic::{AtomicU64, Ordering};
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
/// ```
/// use vibe_wt::ops_journal::backup_refs::BackupRefLayout;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub enum BackupRefLayout {
    Unified,
    LegacyFlat,
    LegacyPromote,
    LegacyPlural,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
/// ```
/// use vibe_wt::ops_journal::backup_refs::BackupRefRecord;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct BackupRefRecord {
    pub refname: String,
    pub oid: String,
    pub layout: BackupRefLayout,
    pub branch_hint: Option<String>,
    pub created_at_epoch_secs: Option<u64>,
    #[serde(default)]
    pub is_symbolic: bool,
}
/// ```
/// use vibe_wt::ops_journal::backup_refs::encode_branch_component;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn encode_branch_component(branch: &str) -> String {
    if branch == "promote" {
        return "%70romote".into();
    }
    branch
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-') {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}
/// ```
/// use vibe_wt::ops_journal::backup_refs::decode_canonical_branch_component;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn decode_canonical_branch_component(encoded: &str) -> Option<String> {
    if encoded.is_empty() {
        return None;
    }
    let mut bytes = encoded.bytes();
    let mut decoded = Vec::new();
    while let Some(b) = bytes.next() {
        decoded.push(if b == b'%' {
            let pair = [bytes.next()?, bytes.next()?];
            u8::from_str_radix(std::str::from_utf8(&pair).ok()?, 16).ok()?
        } else {
            b
        });
    }
    let branch = String::from_utf8(decoded).ok()?;
    (encode_branch_component(&branch) == encoded).then_some(branch)
}
pub(super) fn unique_leaf() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    format!(
        "{}-{}-{}",
        chrono::Utc::now().format("%Y%m%dT%H%M%S%.9fZ"),
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    )
}
/// ```
/// use vibe_wt::ops_journal::backup_refs::format_unified_backup_ref_name;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn format_unified_backup_ref_name(branch: &str) -> String {
    format!(
        "refs/vwt/backup/{}/{}",
        encode_branch_component(branch),
        unique_leaf()
    )
}
pub(crate) fn exchange_names(branch: &str, id: &str, side: &str) -> [String; 2] {
    [
        format!(
            "refs/vwt/backup/{}/{id}-{side}",
            encode_branch_component(branch)
        ),
        format!("refs/vwt/backup/promote/{id}/{side}"),
    ]
}
pub(super) fn valid_oid(oid: &str) -> bool {
    matches!(oid.len(), 40 | 64) && oid.bytes().all(|b| b.is_ascii_hexdigit())
}
pub(super) fn git(p: &Path, args: &[&str]) -> WtResult<crate::GitCommandOutput> {
    crate::run_git(
        p,
        args,
        &[("GIT_OPTIONAL_LOCKS", std::ffi::OsStr::new("0"))],
        None,
    )
}
/// ```
/// use vibe_wt::ops_journal::backup_refs::create_unified_backup_ref_at_common;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn create_unified_backup_ref_at_common(
    common_dir: &Path,
    branch: &str,
    oid: &str,
) -> WtResult<String> {
    create_unified_backup_ref_in_checkout(common_dir, branch, oid)
}
/// ```
/// use vibe_wt::ops_journal::backup_refs::create_unified_backup_ref_in_checkout;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn create_unified_backup_ref_in_checkout(
    cwd: &Path,
    branch: &str,
    oid: &str,
) -> WtResult<String> {
    if !valid_oid(oid) {
        return Err(invalid("invalid backup OID"));
    }
    let name = format_unified_backup_ref_name(branch);
    let out = git(cwd, &["update-ref", "--no-deref", &name, oid, ""])?;
    if !out.success {
        return Err(invalid(String::from_utf8_lossy(&out.stderr)));
    }
    Ok(name)
}
fn linked(path: &Path) -> WtError {
    WtError::SafetyGate {
        gate: "backup-ref-symlink".into(),
        path: path.into(),
        reason: "refusing linked backup ref or reflog directory".into(),
    }
}
fn verify_backup_ref_trees_no_symlinks(common: &Path) -> WtResult<()> {
    let mut stack = Vec::new();
    for prefix in [
        "refs",
        "logs",
        "logs/refs",
        "refs/vwt",
        "refs/vwt-backup",
        "logs/refs/vwt",
        "logs/refs/vwt-backup",
    ] {
        let p = common.join(prefix);
        if let Some(m) = metadata(&p)? {
            if !m.is_dir() || vibe_reflink::is_symlink_or_junction(&m) {
                return Err(linked(&p));
            }
            if prefix.contains("vwt") {
                stack.push(p)
            }
        }
    }
    while let Some(p) = stack.pop() {
        for item in fs::read_dir(&p).map_err(|e| WtError::io(&p, e))? {
            let child = item.map_err(|e| WtError::io(&p, e))?.path();
            if let Some(m) = metadata(&child)? {
                if vibe_reflink::is_symlink_or_junction(&m) || (!m.is_file() && !m.is_dir()) {
                    return Err(linked(&child));
                }
                if m.is_dir() {
                    stack.push(child)
                }
            }
        }
    }
    Ok(())
}
fn walk_regular_file_nofollow(
    common: &Path,
    rel: &Path,
) -> WtResult<Option<(PathBuf, fs::Metadata)>> {
    let mut p = common.to_owned();
    let mut parts = rel.components().peekable();
    while let Some(c) = parts.next() {
        if !matches!(c, std::path::Component::Normal(_)) {
            return Err(linked(&p));
        }
        p.push(c);
        let Some(m) = metadata(&p)? else {
            return Ok(None);
        };
        if vibe_reflink::is_symlink_or_junction(&m) {
            return Err(linked(&p));
        }
        if parts.peek().is_none() && m.is_file() {
            return Ok(Some((p, m)));
        }
        if !m.is_dir() || parts.peek().is_none() {
            return Err(linked(&p));
        }
    }
    Ok(None)
}
fn legacy_ref_creation_epoch_secs(
    common: &Path,
    rel: &str,
    expected: &str,
) -> WtResult<Option<u64>> {
    let mut bytes = Vec::new();
    if let Some((p, m)) = walk_regular_file_nofollow(common, Path::new(rel))? {
        open(&p, false)?
            .take(4096)
            .read_to_end(&mut bytes)
            .map_err(|e| WtError::io(&p, e))?;
        if bytes.trim_ascii().starts_with(b"ref:") {
            return Ok(None);
        }
        return Ok(m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .filter(|&s| s > 0));
    }
    let Some((p, m)) = walk_regular_file_nofollow(common, &Path::new("logs").join(rel))? else {
        return Ok(None);
    };
    const MAX: u64 = 4 * 1024 * 1024;
    if m.len() > MAX {
        return Ok(None);
    }
    open(&p, false)?
        .take(MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| WtError::io(&p, e))?;
    if bytes.len() as u64 > MAX {
        return Ok(None);
    }
    let Ok(raw) = std::str::from_utf8(&bytes) else {
        return Ok(None);
    };
    let Some(line) = raw.split('\n').rfind(|l| !l.is_empty()) else {
        return Ok(None);
    };
    let (hdr, _) = line.split_once('\t').unwrap_or((line, ""));
    if hdr.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Ok(None);
    }
    Ok(header_age(hdr, expected))
}
fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}
fn header_age(hdr: &str, expected: &str) -> Option<u64> {
    let (old, tail) = hdr.trim_matches(' ').split_once(' ')?;
    let (new, tail) = tail.trim_start_matches(' ').split_once(' ')?;
    let (head, tz) = tail.rsplit_once(' ')?;
    let (ident, ts) = head.trim_end_matches(' ').rsplit_once(' ')?;
    if !valid_oid(expected) || old.len() != expected.len() || !valid_oid(old) || new != expected {
        return None;
    }
    let (name, rest) = ident.trim_matches(' ').split_once('<')?;
    let email = rest.strip_suffix('>')?;
    if name.trim_matches(' ').is_empty()
        || name.contains('>')
        || email.trim_matches(' ').is_empty()
        || email.contains(['<', '>'])
    {
        return None;
    }
    if tz.len() != 5
        || !matches!(tz.as_bytes()[0], b'+' | b'-')
        || !digits(&tz[1..])
        || tz[1..3].parse::<u32>().ok()? >= 24
        || tz[3..].parse::<u32>().ok()? >= 60
        || !digits(ts)
    {
        return None;
    }
    ts.parse().ok().filter(|&n| n > 0)
}
fn timestamp(s: &str, fmt: &str) -> Option<u64> {
    let t = chrono::NaiveDateTime::parse_from_str(s, fmt).ok()?;
    if t.format(fmt).to_string() != s {
        return None;
    }
    u64::try_from(t.and_utc().timestamp())
        .ok()
        .filter(|&n| n > 0)
}
/// ```
/// use vibe_wt::ops_journal::backup_refs::parse_writer_nano_utc_token;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn parse_writer_nano_utc_token(s: &str) -> Option<u64> {
    if s.len() != 26 {
        return None;
    }
    timestamp(s, "%Y%m%dT%H%M%S%.9fZ")
}
pub(super) fn parse_promote_exchange_id(id: &str) -> Option<u64> {
    let (ts, pid) = id.split_once('-')?;
    digits(pid).then_some(())?;
    parse_writer_nano_utc_token(ts)
}
fn parse_unified_numeric_leaf(leaf: &str) -> Option<u64> {
    let (id, seq) = leaf.rsplit_once('-')?;
    digits(seq).then_some(())?;
    parse_promote_exchange_id(id)
}
fn parse_unified_leaf_or_swap(leaf: &str) -> Option<u64> {
    match leaf.rsplit_once('-') {
        Some((id, "a" | "b")) => parse_promote_exchange_id(id),
        _ => parse_unified_numeric_leaf(leaf),
    }
}
fn parse_legacy_plural_final_leaf(leaf: &str) -> Option<u64> {
    let ts = if let Some((ts, tag)) = leaf.split_once('-') {
        if tag.is_empty() || !tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return None;
        }
        ts
    } else {
        leaf
    };
    match ts.len() {
        15 => timestamp(ts, "%Y%m%dT%H%M%S"),
        16 => timestamp(ts, "%Y%m%dT%H%M%SZ"),
        _ => parse_writer_nano_utc_token(ts),
    }
}
/// ```
/// use vibe_wt::ops_journal::backup_refs::list_all_backup_refs;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn list_all_backup_refs(repo: &RepoContext) -> WtResult<Vec<BackupRefRecord>> {
    without_preview_writes(|| {
        use BackupRefLayout::*;
        let common = &repo.git_common_dir;
        verify_backup_ref_trees_no_symlinks(common)?;
        let out = git(
            common,
            &[
                "--no-optional-locks",
                "for-each-ref",
                "--format=%(refname)%09%(objectname)%09%(symref)",
                "refs/vwt/backup",
                "refs/vwt-backup",
                "refs/vwt/backups",
            ],
        )?;
        if !out.success {
            return Err(invalid(String::from_utf8_lossy(&out.stderr)));
        }
        let mut records = Vec::new();
        for line in std::str::from_utf8(&out.stdout).map_err(invalid)?.lines() {
            let mut cols = line.splitn(3, '\t');
            let (Some(name), Some(oid), Some(sym)) = (cols.next(), cols.next(), cols.next()) else {
                return Err(invalid("unexpected Git ref output"));
            };
            let is_symbolic = !sym.is_empty();
            let legacy = || {
                if is_symbolic {
                    Ok(None)
                } else {
                    legacy_ref_creation_epoch_secs(common, name, oid)
                }
            };
            let (layout, branch_hint, age) = if let Some(rest) =
                name.strip_prefix("refs/vwt/backup/")
            {
                match rest.split('/').collect::<Vec<_>>().as_slice() {
                    ["promote", leaf] => (
                        Unified,
                        Some("promote".into()),
                        parse_unified_numeric_leaf(leaf),
                    ),
                    ["promote", id, side @ ("a" | "b")] => (
                        LegacyPromote,
                        Some(format!("promote/{side}")),
                        parse_promote_exchange_id(id),
                    ),
                    [enc, leaf] if let Some(b) = decode_canonical_branch_component(enc) => {
                        (Unified, Some(b), parse_unified_leaf_or_swap(leaf))
                    }
                    _ => (Unified, None, None),
                }
            } else if let Some(rest) = name.strip_prefix("refs/vwt-backup/") {
                (LegacyFlat, Some(rest.into()), legacy()?)
            } else if let Some(rest) = name.strip_prefix("refs/vwt/backups/") {
                let age =
                    match parse_legacy_plural_final_leaf(rest.rsplit('/').next().unwrap_or(rest)) {
                        Some(ts) => Some(ts),
                        None => legacy()?,
                    };
                (
                    LegacyPlural,
                    rest.rsplit_once('/').map(|(b, _)| b.into()),
                    age,
                )
            } else {
                continue;
            };
            records.push(BackupRefRecord {
                refname: name.into(),
                oid: oid.into(),
                layout,
                branch_hint,
                created_at_epoch_secs: age.filter(|_| !is_symbolic),
                is_symbolic,
            });
        }
        Ok(records)
    })
}
