specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use crate::{
    cache::{self, Snapshot},
    cli::StatuslineFormat,
    display::safe_text,
};
use std::path::{Path, PathBuf};

fn text_file(p: &Path) -> Option<String> {
    String::from_utf8(cache::bounded(p, 4096)?)
        .ok()
        .map(|s| s.trim_end_matches(['\n', '\r']).to_owned())
}
// Limited discovery for a shell prompt. No Git, config, hook index or repo enumeration.
fn location(cwd: &Path) -> Option<(PathBuf, PathBuf)> {
    let cwd = cwd.canonicalize().ok()?;
    for tree in cwd.ancestors().take(64) {
        let marker = tree.join(".git");
        let Ok(m) = std::fs::symlink_metadata(&marker) else {
            continue;
        };
        let admin = if m.is_dir() {
            marker
        } else {
            tree.join(text_file(&marker)?.strip_prefix("gitdir: ")?)
        };
        let common = match std::fs::symlink_metadata(admin.join("commondir")) {
            Ok(_) => admin.join(text_file(&admin.join("commondir"))?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => admin,
            _ => return None,
        };
        return Some((
            crate::git::strip_verbatim_prefix(&common.canonicalize().ok()?),
            crate::git::strip_verbatim_prefix(tree),
        ));
    }
    None
}
/// Render one prompt snapshot, including age. A miss or expired snapshot does not start a refresher.
/// ```
/// use vibe_wt::{list::statusline,cli::StatuslineFormat};
/// let d=tempfile::tempdir()?;
/// assert_eq!(statusline(d.path(),StatuslineFormat::Plain),"unknown");
/// # Ok::<(),std::io::Error>(())
/// ```
pub fn statusline(cwd: &Path, format: StatuslineFormat) -> String {
    let snap = location(cwd).and_then(|(c, t)| Snapshot::load(&c, &t, cache::now()));
    let age = snap.as_ref().map(|(_, a)| *a);
    let data = snap.filter(|(_, a)| *a <= 600).map(|(s, _)| s);
    if format == StatuslineFormat::Json {
        return serde_json::json!({"version":1,"age_seconds":age,"status":data}).to_string();
    }
    let text = match data {
        Some(s) => format!(
            "{} · {} · {}s",
            safe_text(s.branch.as_deref().unwrap_or("unknown")),
            match s.dirty {
                Some(true) => "dirty",
                Some(false) => "clean",
                None => "unknown",
            },
            age.unwrap_or_default()
        ),
        None => age.map_or_else(|| "unknown".into(), |age| format!("unknown · {age}s")),
    };
    match format {
        StatuslineFormat::Tmux => text.replace('#', "##"),
        StatuslineFormat::Ansi => format!("\x1b[2m{text}\x1b[0m"),
        _ => text,
    }
}
