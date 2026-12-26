#![deny(unsafe_code)]
//! One instance per layer. Call poll on focus and on the host's periodic tick.
mod nested;
use crate::loader::Layer;
use crate::persist::patch::{self, Revision};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io, path::PathBuf};
use toml::{Table, Value};

pub fn defaults() -> Table {
    let mut defaults: Table = toml::from_str(
        r#"
shell="default"
scrollback=10000
scrollSpeed=1
cursorStyle="block"
cursorBlink=true
bell=false
wrap=true
inactiveDim=20
boldBright=true
copyOnSelect=false
trimGutter=true
focusFollowsMouse=false
wordSeparators=" ,:;()[]{}"
linkOpenMode="ask"
closeGuard=true
keep_awake="off"
keep_display_on=false
hibernation="off"
terminalLimit=256
terminalFontSize=14
theme="system"
paneTheme="system"
newMenuOrder=[]
newMenuHidden=[]
quickCommands=[]
"#,
    )
    .expect("static defaults");
    defaults.insert("rightClickPaste".into(), Value::Boolean(cfg!(windows)));
    defaults.insert(
        "middleClickPaste".into(),
        Value::Boolean(cfg!(target_os = "linux")),
    );
    defaults
}
/// Quick commands reference built-in actions, never shell text.
pub(crate) fn awake(v: &Value) -> Value {
    match (v.as_str(), v.as_bool()) {
        (Some("while-working"), _) | (_, Some(true)) => "auto".into(),
        (Some("always"), _) => "on".into(),
        (_, Some(false)) => "off".into(),
        _ => v.clone(),
    }
}
pub fn valid(key: &str, v: &Value) -> bool {
    let range = |a, b| v.as_integer().is_some_and(|n| (a..=b).contains(&n));
    let one = |list: &[&str]| v.as_str().is_some_and(|s| list.contains(&s));
    match key {
        "osc52_allow_providers" => v.as_array().is_some_and(|a| {
            a.iter().all(|v| {
                v.as_str()
                    .is_some_and(|s| !s.trim().is_empty() && s.trim() == s)
            })
        }),
        "osc52_policy" | "delivery" | "links" | "karman" => {
            if let Some(t) = v.as_table() {
                let allowed: &[&str] = match key {
                    "links" => &["click_mode", "load_preview", "load_link_preview"],
                    "delivery" => &["large_text_threshold_bytes", "settle_ms"],
                    "karman" => &["ring_capacity"],
                    _ => &[],
                };
                if t.keys().any(|k| !allowed.contains(&k.as_str())) {
                    return false;
                }
            }
            let mut raw = crate::loader::LayeredRaw::new();
            raw.l1.insert(
                "agents".into(),
                Value::Table(Table::from_iter([(key.into(), v.clone())])),
            );
            crate::agents::AgentSettings::resolve(&raw).is_ok()
        }
        "shell" => one(&[
            "default",
            "bash",
            "zsh",
            "fish",
            "sh",
            "pwsh",
            "cmd",
            "powershell",
        ]),
        "scrollback" => range(0, 1_000_000),
        "scrollSpeed" => range(1, 100),
        "terminalLimit" => range(1, 4096),
        "terminalFontSize" => range(6, 96),
        "inactiveDim" => range(0, 100),
        "cursorStyle" => one(&["block", "bar", "underline"]),
        "theme" | "paneTheme" => one(&["light", "dark", "system"]),
        "hibernation" => one(&["off"]) || range(1, 1440),
        "linkOpenMode" => one(&["ask", "external", "internal", "off"]),
        "wordSeparators" => v.as_str().is_some_and(|s| {
            s.len() <= 64
                && s.chars().all(|c| {
                    c == ' ' || c.is_ascii_punctuation() && !matches!(c, '/' | '\\' | '$' | '`')
                })
        }),
        "newMenuOrder" | "newMenuHidden" => v.as_array().is_some_and(|a| {
            a.len() <= 128
                && a.iter().all(|x| {
                    x.as_str().is_some_and(|id| {
                        !id.is_empty() && id.len() <= 80 && !id.chars().any(char::is_control)
                    })
                })
        }),
        "quickCommands" => v.as_array().is_some_and(|a| {
            a.len() <= 32
                && a.iter().all(|x| {
                    matches!(
                        x.as_str(),
                        Some(
                            "terminal"
                                | "agent"
                                | "editor"
                                | "browser"
                                | "split"
                                | "copy"
                                | "paste"
                                | "clear"
                                | "search"
                        )
                    )
                })
        }),
        "bell" | "wrap" | "boldBright" | "copyOnSelect" | "trimGutter" | "rightClickPaste"
        | "middleClickPaste" | "focusFollowsMouse" | "closeGuard" | "keep_display_on"
        | "cursorBlink" => v.is_bool(),
        "keep_awake" => one(&["off", "auto", "on"]),
        _ => false,
    }
}
#[derive(Default, Debug, Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub path: PathBuf,
    pub state: String,
    pub present: bool,
    pub writable: bool,
    pub unsafe_path: bool,
    pub last_good_revision: u64,
    pub pending_count: usize,
    pub pending_keys: Vec<String>,
    pub ignored_keys: Vec<String>,
    pub invalid_keys: Vec<String>,
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub read_error: Option<String>,
    pub write_error: Option<String>,
}
impl Status {
    pub fn messages(&self) -> Vec<String> {
        let mut out = vec![];
        if self.read_error.is_some() {
            out.push(match self.line {
                Some(n) => format!("настройки не прочитаны: ошибка в строке {n}"),
                None => "настройки не прочитаны".into(),
            });
        }
        if self.pending_count > 0 && self.write_error.is_some() {
            out.push("настройки не записаны: файл только для чтения".into())
        }
        out
    }
}
#[derive(Clone, Serialize, Deserialize)]
struct Pending {
    value: Value,
    base: Option<Value>,
    unknown_base: bool,
}
pub struct LayerFile {
    layer: Layer,
    status: Status,
    queue: PathBuf,
    revision: Option<Revision>,
    pending: BTreeMap<String, Pending>,
    values: Table,
    observed: Table,
    dir_stamp: Option<std::time::SystemTime>,
}
fn merge(t: &mut Table, key: &str, v: &Value) {
    if let (Some(Value::Table(prev)), Value::Table(next)) = (t.get_mut(key), v) {
        for (k, item) in next {
            merge(prev, k, item)
        }
    } else {
        t.insert(key.to_owned(), v.clone());
    }
}
fn permitted(layer: Layer, key: &str, v: &Value) -> bool {
    valid(key, v)
        && match key {
            "osc52_allow_providers" => layer == Layer::L3,
            "osc52_policy" if layer == Layer::L2 => v.as_str() == Some("deny"),
            _ => true,
        }
}
impl LayerFile {
    /// Queue must be a distinct private path in the state directory for each layer.
    pub fn open(path: PathBuf, queue: PathBuf) -> io::Result<Self> {
        let layer = crate::loader::classify(&path);
        Self::open_at(path, queue, layer)
    }
    pub fn open_at(path: PathBuf, queue: PathBuf, layer: Layer) -> io::Result<Self> {
        if path == queue {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let pending: BTreeMap<String, Pending> =
            toml::from_str(patch::read(&queue)?.0.as_deref().unwrap_or_default())
                .map_err(io::Error::other)?;
        if pending.iter().any(|(k, p)| {
            !permitted(layer, k, &p.value) || p.base.as_ref().is_some_and(|v| !valid(k, v))
        }) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut this = Self {
            layer,
            status: Status {
                path,
                ..Status::default()
            },
            queue,
            pending,
            revision: None,
            values: Table::new(),
            observed: Table::new(),
            dir_stamp: None,
        };
        this.poll()?;
        Ok(this)
    }
    pub fn status(&self) -> &Status {
        &self.status
    }
    pub fn resolve(layers: &[&Self]) -> Table {
        let mut result = defaults();
        for l in layers {
            for (key, value) in &l.values {
                merge(&mut result, key, value);
            }
        }
        result
    }
    fn save_queue(&mut self) -> io::Result<()> {
        self.status.pending_count = self.pending.len();
        self.status.pending_keys = self.pending.keys().cloned().collect();
        let rev = patch::read(&self.queue)?;
        if self.pending.is_empty() && rev.0.is_none() {
            return Ok(());
        }
        let text = toml::to_string(&self.pending).map_err(io::Error::other)?;
        if rev.0.as_ref() != Some(&text) {
            patch::install(&self.queue, &rev, text)?;
        }
        Ok(())
    }
    pub fn set(&mut self, key: &str, value: Value) -> io::Result<()> {
        if !permitted(self.layer, key, &value) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let base = self.observed.get(key).filter(|v| valid(key, v)).cloned();
        self.pending.insert(
            key.into(),
            Pending {
                value,
                base,
                unknown_base: self.status.read_error.is_some()
                    || self.status.invalid_keys.iter().any(|k| k == key),
            },
        );
        self.save_queue()?;
        self.refresh(true)?;
        Ok(())
    }
    pub fn poll(&mut self) -> io::Result<bool> {
        self.refresh(false)
    }
    fn refresh(&mut self, explicit: bool) -> io::Result<bool> {
        let last = self.status.clone();
        let path = &last.path;
        self.dir_stamp = path
            .parent()
            .and_then(|d| d.metadata().ok()?.modified().ok());
        let mut s = Status {
            path: path.clone(),
            present: path.symlink_metadata().is_ok(),
            unsafe_path: patch::check(path).is_err(),
            last_good_revision: last.last_good_revision,
            ..Status::default()
        };
        let input = patch::read(path).and_then(|rev| {
            let text = rev.0.as_deref().unwrap_or_default();
            let parsed = toml::from_str::<Table>(text).map_err(|e| {
                (s.line, s.column) = crate::error::location(text, &e);
                io::Error::new(io::ErrorKind::InvalidData, "invalid TOML")
            })?;
            Ok((rev, parsed))
        });
        match input {
            Err(e) => {
                s.state = "unreadable".into();
                s.read_error = Some(e.to_string());
                if !self.pending.is_empty() {
                    s.write_error = s.read_error.clone();
                }
            }
            Ok((rev, parsed)) => {
                let missing = rev.0.as_deref().is_none_or(|t| t.trim().is_empty());
                s.state = if missing { "missing" } else { "ok" }.into();
                s.writable = path.metadata().map_or_else(
                    |_| {
                        path.parent().is_some_and(|d| {
                            d.metadata().is_ok_and(|m| !m.permissions().readonly())
                        })
                    },
                    |m| !m.permissions().readonly(),
                );
                if self.revision.as_ref() != Some(&rev) {
                    s.last_good_revision += 1;
                }
                self.observed = parsed
                    .get("agents")
                    .and_then(Value::as_table)
                    .cloned()
                    .unwrap_or_default();
                for (old, new) in [
                    ("keepAwake", "keep_awake"),
                    ("keepDisplayOn", "keep_display_on"),
                ] {
                    if let Some(v) = self.observed.remove(old) {
                        self.observed.entry(new).or_insert(v);
                    }
                }
                if let Some(v) = self.observed.get_mut("keep_awake") {
                    *v = awake(v);
                }
                if !missing {
                    self.values.retain(|k, _| self.observed.contains_key(k));
                    let keys = defaults();
                    for key in ["links", "delivery", "karman"] {
                        if let Some(Value::Table(t)) = self.observed.get_mut(key) {
                            t.retain(|name, _| {
                                let allowed = match key {
                                    "links" => matches!(
                                        name,
                                        "click_mode" | "load_preview" | "load_link_preview"
                                    ),
                                    "delivery" => {
                                        matches!(name, "settle_ms" | "large_text_threshold_bytes")
                                    }
                                    _ => name == "ring_capacity",
                                };
                                if !allowed {
                                    s.ignored_keys.push(format!("{key}.{name}"));
                                }
                                allowed
                            })
                        }
                    }
                    for (k, v) in &self.observed {
                        if !(k == "osc52_allow_providers" && self.layer == Layer::L3)
                            && !keys.contains_key(k)
                            && !matches!(
                                k.as_str(),
                                "osc52_policy" | "delivery" | "links" | "karman"
                            )
                        {
                            s.ignored_keys.push(k.clone())
                        } else if !permitted(self.layer, k, v) {
                            s.invalid_keys.push(k.clone())
                        } else {
                            self.values.insert(k.clone(), v.clone());
                        }
                    }
                }
                self.pending.retain(|k, p| {
                    (!missing || explicit)
                        && (p.unknown_base || self.observed.get(k) == p.base.as_ref())
                        && self.observed.get(k) != Some(&p.value)
                });
                self.revision = Some(rev);
                if !self.pending.is_empty() {
                    let changes = self
                        .pending
                        .iter()
                        .map(|(k, p)| (k.clone(), p.value.clone()))
                        .collect::<Table>();
                    match nested::write(path, self.revision.as_ref().unwrap(), &changes) {
                        Ok(next) => {
                            self.revision = Some(next);
                            s.last_good_revision += 1;
                            s.present = true;
                            s.writable = true;
                            s.state = "ok".into();
                            for (k, v) in changes {
                                merge(&mut self.values, &k, &v);
                                merge(&mut self.observed, &k, &v);
                            }
                            self.pending.clear();
                        }
                        Err(e) => s.write_error = Some(e.to_string()),
                    }
                }
            }
        }
        for (k, p) in &self.pending {
            merge(&mut self.values, k, &p.value);
        }
        self.status = s;
        self.save_queue()?;
        Ok(self.status != last)
    }
}
/// Register the portable namespace in the ordinary three-layer resolver.
pub fn register(schema: &mut crate::schema::Schema) -> Result<(), crate::schema::SchemaError> {
    use crate::schema::{KeyMeta, KeyType, Scope};
    for (key, value) in defaults() {
        let kind = match value {
            Value::Boolean(_) => KeyType::Bool,
            Value::Integer(_) => KeyType::Int,
            Value::Array(_) => KeyType::Array,
            _ => KeyType::String,
        };
        schema.register(
            KeyMeta::new(
                format!("agents.{key}"),
                kind,
                Scope::User,
                format!("Portable terminal preference: {key}"),
            )?
            .with_default(value),
        )?;
    }
    Ok(())
}
/// Poll the parent as well as the leaf, so atomic replacement and deletion are visible.
/// Dropping the stop sender terminates the watcher. No process-global paths are read.
pub fn watch(
    mut layer: LayerFile,
    mut changed: impl FnMut(&LayerFile) + Send + 'static,
) -> (
    std::sync::mpsc::Sender<()>,
    std::thread::JoinHandle<io::Result<()>>,
) {
    use std::sync::mpsc;
    let (stop, rx) = mpsc::channel();
    let join = std::thread::spawn(move || {
        changed(&layer);
        while matches!(
            rx.recv_timeout(std::time::Duration::from_millis(250)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ) {
            let stamp = layer
                .status
                .path
                .parent()
                .and_then(|p| p.metadata().ok()?.modified().ok());
            let parent_changed = stamp != layer.dir_stamp;
            if layer.poll()? || parent_changed {
                changed(&layer)
            }
        }
        Ok(())
    });
    (stop, join)
}
#[cfg(test)]
mod tests;

#[test]
fn platform_paste_and_explicit_preferences() -> io::Result<()> {
    let d = defaults();
    assert_eq!(d["rightClickPaste"].as_bool(), Some(cfg!(windows)));
    assert_eq!(
        d["middleClickPaste"].as_bool(),
        Some(cfg!(target_os = "linux"))
    );
    assert_eq!(d["keep_display_on"].as_bool(), Some(false));
    let root = tempfile::tempdir()?;
    let path = root.path().join("settings.toml");
    std::fs::write(
        &path,
        format!(
            "[agents]\nrightClickPaste={}\nmiddleClickPaste={}\nkeepAwake=\"always\"\nkeepDisplayOn=true\n",
            !cfg!(windows),
            cfg!(windows)
        ),
    )?;
    let layer = LayerFile::open(path, root.path().join("queue"))?;
    let result = LayerFile::resolve(&[&layer]);
    assert_eq!(result["rightClickPaste"].as_bool(), Some(!cfg!(windows)));
    assert_eq!(result["middleClickPaste"].as_bool(), Some(cfg!(windows)));
    assert_eq!(result["keep_awake"].as_str(), Some("on"));
    assert_eq!(result["keep_display_on"].as_bool(), Some(true));
    Ok(())
}
#[test]
fn awake_modes_and_legacy_booleans() {
    for flag in [true, false] {
        assert!(valid("keep_awake", &awake(&Value::Boolean(flag))));
        assert!(valid("keep_display_on", &Value::Boolean(flag)));
    }
    for mode in ["off", "while-working", "always"] {
        assert!(valid("keep_awake", &awake(&Value::String(mode.into()))));
    }
    assert!(!valid("keep_awake", &Value::String("sometimes".into())));
    assert!(!valid("keep_display_on", &Value::String("true".into())));
}
