#![deny(unsafe_code)]
use super::*;
use crate::{WtEnv, git::RepoContext};
use std::{
    collections::VecDeque,
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub depth: usize,
    pub repositories: usize,
    pub timeout_ms: Option<u64>,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            depth: 3,
            repositories: 100,
            timeout_ms: None,
        }
    }
}
#[derive(Debug, Default)]
pub struct Scan {
    pub root: PathBuf,
    pub git: bool,
    pub nested: Vec<PathBuf>,
    pub truncated: bool,
    pub timed_out: bool,
    pub aborted: bool,
}
fn marker(root: &Path) -> bool {
    fs::symlink_metadata(root.join(".git")).is_ok_and(|m| m.is_file() || m.is_dir())
}
const NOISE: &[&str] = &[
    "node_modules",
    ".next",
    "dist",
    "build",
    ".cache",
    "vendor",
    "__pycache__",
    ".turbo",
    ".parcel-cache",
    ".git",
    ".svn",
    ".hg",
    ".jj",
    ".sl",
    ".repo",
    "CVS",
];
// Match directory names as bytes, not Unicode scalar values.
fn wild(pattern: &str) -> Option<regex::bytes::Regex> {
    let p = pattern.trim_end_matches('/');
    let mut out = String::from(if p.contains('/') {
        "(?-u)^"
    } else {
        "(?-u)(^|/)"
    });
    let mut chars = p.trim_start_matches('/').chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '*' => {
                if chars.next_if_eq(&'*').is_some() {
                    if chars.next_if_eq(&'/').is_some() {
                        out.push_str("(?:.*/)?")
                    } else {
                        out.push_str(".*")
                    }
                } else {
                    out.push_str("[^/]*")
                }
            }
            '?' => out.push_str("[^/]"),
            '[' => {
                out.push('[');
                if chars.next_if_eq(&'!').is_some() {
                    out.push('^')
                }
                for c in chars.by_ref() {
                    out.push(c);
                    if c == ']' {
                        break;
                    }
                }
            }
            '\\' => out.push_str(&regex::escape(&chars.next()?.to_string())),
            _ => out.push_str(&regex::escape(&c.to_string())),
        }
    }
    regex::bytes::Regex::new(&(out + "$")).ok()
}
pub fn scan(
    root: &Path,
    limits: Limits,
    mut progress: impl FnMut(&Path) -> bool,
) -> WtResult<Scan> {
    storage::guard(root)?;
    let root = root.canonicalize().map_err(|e| WtError::io(root, e))?;
    let mut result = Scan {
        git: marker(&root),
        root: root.clone(),
        ..Default::default()
    };
    if result.git {
        return Ok(result);
    }
    let start = Instant::now();
    let timeout = limits
        .timeout_ms
        .map(|v| Duration::from_millis(v.clamp(500, 30000)));
    let mut queue = VecDeque::from([(root.clone(), 0, vec![])]);
    let mut visited = 0;
    while let Some((dir, depth, mut rules)) = queue.pop_front() {
        if let Some(s) = storage::read(&dir.join(".gitignore"), LIMIT)? {
            for line in s.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
                let neg = line.starts_with('!');
                if let Some(re) = wild(line.strip_prefix('!').unwrap_or(line)) {
                    rules.push((dir.clone(), neg, re))
                }
            }
        }
        let mut children = vec![];
        for e in fs::read_dir(&dir).map_err(|e| WtError::io(&dir, e))? {
            visited += 1;
            if visited > 50000 {
                result.truncated = true;
                return Ok(result);
            }
            if timeout.is_some_and(|t| start.elapsed() >= t) {
                result.timed_out = true;
                return Ok(result);
            }
            let e = e.map_err(|e| WtError::io(&dir, e))?;
            if !e.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let path = e.path();
            let name = e.file_name();
            let n = name.to_string_lossy();
            if NOISE.contains(&n.as_ref()) || (depth > 0 && n.starts_with('.')) {
                continue;
            }
            storage::guard(&path)?;
            if rules
                .iter()
                .rev()
                .find(|(base, _, re)| {
                    re.is_match(
                        path.strip_prefix(base)
                            .unwrap()
                            .to_string_lossy()
                            .replace(std::path::MAIN_SEPARATOR, "/")
                            .as_bytes(),
                    )
                })
                .is_some_and(|(_, neg, _)| !*neg)
            {
                continue;
            }
            children.push(path)
        }
        children.sort();
        for path in children {
            if marker(&path) {
                if result.nested.len() >= limits.repositories.clamp(1, 500) {
                    result.truncated = true;
                    return Ok(result);
                }
                result.nested.push(path.clone());
                if !progress(&path) {
                    result.aborted = true;
                    return Ok(result);
                }
            } else if depth + 1 < limits.depth.clamp(1, 8) {
                queue.push_back((path, depth + 1, rules.clone()))
            }
        }
    }
    result.git = result.nested.is_empty()
        && RepoContext::discover(&root).is_ok_and(|r| r.worktree_root.is_some());
    Ok(result)
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Kind {
    Git,
    Group,
    Folder,
    Task,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub host: String,
    pub root: PathBuf,
    pub name: String,
    pub kind: Kind,
    pub parent: Option<String>,
    pub remote: Option<String>,
    #[serde(default)]
    pub shortcode: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    pub hidden: bool,
    pub color: String,
}
impl Project {
    pub fn new(root: &Path, kind: Kind, host: &str) -> Self {
        Self {
            id: digest(root.as_os_str().as_encoded_bytes()),
            host: host.into(),
            root: root.into(),
            name: root
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
            kind,
            parent: None,
            remote: None,
            shortcode: None,
            icon: None,
            hidden: false,
            color: "#8b5cf6".into(),
        }
    }
    pub fn monogram(&self) -> String {
        if let Some(icon) = &self.icon {
            return icon.clone();
        }
        let s: String = self
            .name
            .chars()
            .filter(|c| c.is_alphabetic())
            .flat_map(char::to_uppercase)
            .take(2)
            .collect();
        if s.is_empty() { "?".into() } else { s }
    }
    pub fn status(&self, ambiguous: bool) -> PathStatus {
        if ambiguous {
            return PathStatus::AmbiguousConnection;
        }
        if self.host != "local"
            || self
                .root
                .to_string_lossy()
                .replace('\\', "/")
                .to_lowercase()
                .starts_with("//wsl")
        {
            return PathStatus::Unavailable;
        }
        match fs::read_dir(&self.root) {
            Ok(_) => PathStatus::Existing,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) =>
            {
                PathStatus::Missing
            }
            _ => PathStatus::Unavailable,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathStatus {
    Existing,
    Missing,
    Unavailable,
    AmbiguousConnection,
}
pub fn color(s: &str) -> String {
    let hex = s.strip_prefix('#').unwrap_or("");
    if hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        match hex.len() {
            3 => {
                return format!(
                    "#{}",
                    hex.chars()
                        .flat_map(|c| [c, c])
                        .collect::<String>()
                        .to_ascii_lowercase()
                );
            }
            6 => return s.to_ascii_lowercase(),
            _ => (),
        }
    }
    "#737373".into()
}
#[derive(Default, Serialize, Deserialize)]
pub struct Catalog {
    pub rows: Vec<Project>,
}
#[derive(Default)]
pub struct Outcomes {
    pub imported: Vec<PathBuf>,
    pub known: Vec<PathBuf>,
    pub failed: Vec<PathBuf>,
}
impl Catalog {
    fn path(env: &WtEnv) -> WtResult<PathBuf> {
        Ok(env
            .vwt_config_dir()
            .ok_or_else(|| invalid("missing user config"))?
            .join("agents/projects.json"))
    }
    pub fn load(env: &WtEnv) -> WtResult<Self> {
        let mut c: Self = match storage::read(&Self::path(env)?, LIMIT * 16)? {
            Some(s) => serde_json::from_str(&s).map_err(|_| invalid("invalid catalog"))?,
            None => Self::default(),
        };
        c.rows.iter_mut().for_each(Self::refresh);
        if let Some(path) = env.repos_registry_path() {
            for repo in crate::slots::RepoRegistry::load(&path)?.repos {
                let mut p = Project::new(&repo.repo_root, Kind::Git, "local");
                p.name = repo.name;
                p.id = digest(repo.git_common_dir.as_os_str().as_encoded_bytes());
                c.insert(p);
            }
        }
        Ok(c)
    }
    pub fn update(env: &WtEnv, apply: impl FnOnce(&mut Self) -> WtResult<()>) -> WtResult<()> {
        let path = Self::path(env)?;
        let _lock = storage::lock(&path)?;
        let old = storage::read(&path, LIMIT * 16)?;
        let mut c = Self::load(env)?;
        apply(&mut c)?;
        storage::atomic(
            &path,
            &serde_json::to_string(&c).map_err(|_| invalid("invalid catalog"))?,
            true,
            old.as_deref(),
            LIMIT * 16,
        )
    }
    fn refresh(project: &mut Project) {
        if matches!(project.kind, Kind::Git)
            && project.host == "local"
            && let Ok(prefs) = preferences::Preferences::load(&project.root)
        {
            let safe = |s: &&String| !s.trim().is_empty() && !s.chars().any(char::is_control);
            project.shortcode = prefs
                .display_name_and_shortcode
                .get("shortcode")
                .or_else(|| prefs.display_name_and_shortcode.get("short_code"))
                .filter(safe)
                .map(|s| s.trim().to_uppercase());
            project.icon = prefs.icon_and_color.get("icon").filter(safe).cloned();
            if let Some(hidden) = prefs.hide_from_sidebar {
                project.hidden = hidden;
            }
            if let Some(name) = prefs
                .display_name_and_shortcode
                .get("name")
                .or_else(|| prefs.display_name_and_shortcode.get("display_name"))
                .filter(|s| !s.trim().is_empty() && !s.chars().any(char::is_control))
            {
                project.name = name.clone();
            }
            if let Some(hex) = prefs.icon_and_color.get("color") {
                project.color = color(hex);
            }
        }
    }
    pub fn insert(&mut self, mut p: Project) -> bool {
        if self.rows.iter().any(|r| {
            r.host == p.host && (r.id == p.id || (p.kind != Kind::Folder && r.root == p.root))
        }) {
            return false;
        }
        let palette = ["#8b5cf6", "#0891b2", "#ea580c", "#059669"];
        p.color = palette[self.rows.len() % palette.len()].into();
        Self::refresh(&mut p);
        self.rows.push(p);
        true
    }
    pub fn folder(&mut self, path: &Path, host: &str, instance: &str) -> WtResult<String> {
        if instance.trim().is_empty() || host.is_empty() || path.as_os_str().is_empty() {
            return Err(invalid("missing folder identity"));
        }
        let mut p = Project::new(path, Kind::Folder, host);
        p.id.push(':');
        p.id.push_str(instance);
        let id = p.id.clone();
        if !self.insert(p) {
            return Err(invalid("duplicate instance"));
        }
        Ok(id)
    }
    pub fn folders(&self, path: &Path, host: &str) -> WtResult<Vec<&Project>> {
        let rows = self
            .rows
            .iter()
            .filter(|p| p.kind == Kind::Folder && p.root == path)
            .collect::<Vec<_>>();
        if rows.iter().any(|p| p.host != host || host.is_empty()) {
            return Err(invalid("ambiguous folder ownership"));
        }
        Ok(rows)
    }
    pub fn folder_instance(&self, id: &str, host: &str) -> WtResult<&Project> {
        let row = self
            .rows
            .iter()
            .find(|row| row.id == id && row.kind == Kind::Folder && row.host == host)
            .ok_or_else(|| invalid("missing folder instance"))?;
        let rows = self.folders(&row.root, host)?;
        if rows.iter().filter(|r| r.id == id).count() != 1 {
            return Err(invalid("ambiguous instance"));
        }
        Ok(row)
    }
    pub fn rename_folder(&mut self, id: &str, host: &str, name: &str) -> WtResult<()> {
        self.folder_instance(id, host)?;
        if name.trim().is_empty() || name.chars().any(char::is_control) {
            return Err(invalid("invalid folder name"));
        }
        if let Some(row) = self
            .rows
            .iter_mut()
            .find(|r| r.kind == Kind::Folder && r.id == id && r.host == host)
        {
            row.name = name.into()
        }
        Ok(())
    }
    pub fn removal_plan(&self, id: &str, host: &str) -> WtResult<String> {
        let row = self.folder_instance(id, host)?;
        if row
            .parent
            .as_deref()
            .is_some_and(|s| s.starts_with("bot-home:") || s.starts_with("thread-home:"))
        {
            return Err(invalid("protected home workspace"));
        }
        Ok(digest(
            &serde_json::to_vec(&("forget-folder", row))
                .map_err(|_| invalid("invalid folder identity"))?,
        ))
    }
    /// Forget one registration; never remove the user's directory.
    pub fn forget_folder(&mut self, id: &str, host: &str, plan_hash: &str) -> WtResult<()> {
        if self.removal_plan(id, host)? != plan_hash {
            return Err(invalid("folder removal requires current plan hash"));
        }
        self.rows
            .retain(|p| p.kind != Kind::Folder || p.id != id || p.host != host);
        Ok(())
    }
    pub fn import(&mut self, scan: &Scan, selected: &[PathBuf]) -> Outcomes {
        let mut result = Outcomes::default();
        let group = Project::new(&scan.root, Kind::Group, "local");
        let parent = self
            .rows
            .iter()
            .find(|p| p.root == scan.root && p.host == "local")
            .map_or(group.id.clone(), |p| p.id.clone());
        for path in selected {
            if !scan.nested.contains(path) || !marker(path) || storage::guard(path).is_err() {
                result.failed.push(path.clone());
                continue;
            }
            let Ok(repo) = RepoContext::discover(path) else {
                result.failed.push(path.clone());
                continue;
            };
            if repo.worktree_root.as_deref() != Some(path) {
                result.failed.push(path.clone());
                continue;
            }
            self.insert(group.clone());
            let mut p = Project::new(path, Kind::Git, "local");
            p.id = digest(repo.git_common_dir.as_os_str().as_encoded_bytes());
            p.parent = Some(parent.clone());
            p.remote = repo
                .git_checked(path, &["remote", "get-url", "origin"])
                .ok()
                .filter(|s| !s.contains('@') && !s.contains('?'));
            if self.insert(p) {
                result.imported.push(path.clone())
            } else {
                result.known.push(path.clone())
            }
        }
        result
    }
}
