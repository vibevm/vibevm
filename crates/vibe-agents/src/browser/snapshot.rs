#![deny(unsafe_code)]
use super::Error;
use serde_json::Value;
use std::{collections::HashSet, sync::Mutex};
pub const TIMEOUT_MS: u64 = 90_000;
static PROBES: Mutex<()> = Mutex::new(());
/// Serial probing also bounds concurrency across replacement clients. The transport
/// must return Retry on a detached node or deadline, not synthesize attributes.
pub fn mask(
    mut tree: Value,
    session: &str,
    mut live: impl FnMut() -> Result<(), Error>,
    mut describe: impl FnMut(&str, u64) -> Result<Vec<String>, Error>,
) -> Result<Value, Error> {
    live()?;
    let nodes = tree["nodes"].as_array_mut().ok_or(Error::InvalidCommand)?;
    let mut hidden = HashSet::new();
    for n in nodes.iter() {
        let value = n["value"]["value"].as_str().unwrap_or_default();
        let protected =
            n["protected"] == true || n["type"] == "password" || n["inputType"] == "password";
        if !protected && value.is_empty() {
            continue;
        }
        let private = protected
            || if value.contains('•') {
                let _guard = PROBES.lock().map_err(|_| Error::Retry)?;
                live()?;
                match n["backendDOMNodeId"]
                    .as_u64()
                    .ok_or(Error::Retry)
                    .and_then(|id| describe(session, id))
                {
                    Ok(attrs) => {
                        attrs.len() % 2 != 0
                            || attrs.chunks_exact(2).any(|p| {
                                p[0].eq_ignore_ascii_case("type")
                                    && p[1].eq_ignore_ascii_case("password")
                            })
                    }
                    Err(Error::Retry) => true,
                    Err(e) => return Err(e),
                }
            } else {
                false
            };
        if private {
            hidden.insert(
                n["nodeId"]
                    .as_str()
                    .ok_or(Error::InvalidCommand)?
                    .to_owned(),
            );
        }
    }
    loop {
        let before = hidden.len();
        for n in nodes.iter() {
            if n["parentId"].as_str().is_some_and(|id| hidden.contains(id)) {
                hidden.insert(
                    n["nodeId"]
                        .as_str()
                        .ok_or(Error::InvalidCommand)?
                        .to_owned(),
                );
            }
            if n["nodeId"].as_str().is_some_and(|id| hidden.contains(id))
                && let Some(children) = n["childIds"].as_array()
            {
                hidden.extend(children.iter().filter_map(Value::as_str).map(str::to_owned))
            }
        }
        if before == hidden.len() {
            break;
        }
    }
    for n in nodes {
        if n["nodeId"].as_str().is_some_and(|id| hidden.contains(id)) {
            for field in ["value", "name", "description", "properties", "sources"] {
                if let Some(v) = n.get_mut(field) {
                    scrub(v)
                }
            }
        }
    }
    live()?;
    Ok(tree)
}
fn scrub(value: &mut Value) {
    match value {
        Value::String(s) if !s.is_empty() => *s = "••••••••".into(),
        Value::Array(a) => a.iter_mut().for_each(scrub),
        Value::Object(o) => {
            for (k, v) in o {
                if k != "type" {
                    scrub(v)
                }
            }
        }
        _ => {}
    }
}
#[derive(Default)]
pub struct Baseline {
    revision: u64,
    previous: Vec<Value>,
}
impl Baseline {
    pub fn capture(&mut self, nodes: Vec<Value>, delta: bool) -> (u64, Vec<Value>) {
        self.revision += 1;
        let out = nodes
            .iter()
            .filter(|n| !delta || !self.previous.contains(n))
            .cloned()
            .collect();
        self.previous = nodes;
        (self.revision, out)
    }
    pub fn resolve(&self, revision: u64, index: usize) -> Result<&Value, Error> {
        if revision != self.revision {
            return Err(Error::StaleRef);
        }
        self.previous.get(index).ok_or(Error::StaleRef)
    }
}

/// Export an already masked PNG to a fresh private directory. The caller owns
/// the returned lifetime and may drop it early on cancellation or revocation.
pub struct Capture {
    _dir: tempfile::TempDir,
    pub path: std::path::PathBuf,
    pub expires_ms: u64,
}
impl Capture {
    pub fn browser(
        prefs: &Value,
        state: &std::path::Path,
        png: &[u8],
        now_ms: u64,
    ) -> std::io::Result<Self> {
        Self::write(
            prefs["browser"]["screenshot_dir"].as_str(),
            state,
            png,
            now_ms,
        )
    }
    pub(crate) fn write(
        root: Option<&str>,
        state: &std::path::Path,
        png: &[u8],
        now_ms: u64,
    ) -> std::io::Result<Self> {
        use std::{
            fs,
            io::{Error, ErrorKind, Write},
            path::Path,
        };
        let root = root
            .filter(|v| !v.is_empty())
            .map(Path::new)
            .unwrap_or(state);
        if !root.is_absolute() || !root.symlink_metadata()?.is_dir() {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "invalid capture directory",
            ));
        }
        let mut builder = tempfile::Builder::new();
        builder.prefix("vibe-capture-");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(fs::Permissions::from_mode(0o700));
        }
        let dir = builder.tempdir_in(root)?;
        let path = dir.path().join("view-screenshot.png");
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(&path)?.write_all(png)?;
        Ok(Self {
            _dir: dir,
            path,
            expires_ms: now_ms.saturating_add(86_400_000),
        })
    }
}
