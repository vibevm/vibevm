//! Bounded allowlisted cache; captions and repository configuration never enter it.
use std::path::Path;

use super::super::super::tui_store::TuiStoreLayout;

use serde::{Deserialize, Serialize};

use super::{PublishDefaults, resolve};

const MAX_ENTRIES: usize = 64;
const MAX_BYTES: u64 = 512 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Cache {
    schema: u32,
    entries: Vec<Entry>,
}
#[derive(Serialize, Deserialize)]
pub(super) struct Entry {
    repo: String,
    group: String,
    name: String,
    pub preferences: Preferences,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Preferences {
    pub package_dir: String,
    pub message_source: String,
    pub message_file: String,
    pub image: String,
    pub filename: String,
    pub zip: bool,
    pub replace: bool,
    pub delete_old: bool,
    pub new_meta: bool,
}

impl Default for Cache {
    fn default() -> Self {
        Self {
            schema: 1,
            entries: Vec::new(),
        }
    }
}

impl Cache {
    pub(super) fn find(&self, repo: &str, group: &str, name: &str) -> Option<&Entry> {
        self.entries
            .iter()
            .rev()
            .find(|e| e.repo == repo && e.group == group && e.name == name)
    }
    pub(super) fn last(&self, repo: &str) -> Option<&Entry> {
        self.entries.iter().rev().find(|e| e.repo == repo)
    }
    pub(super) fn remember(&mut self, repo: &str, group: &str, name: &str, p: &PublishDefaults) {
        if ![repo, group, name].iter().all(|s| safe_key(s)) {
            return;
        }
        let local = |s: &str| {
            if s.is_empty() || !safe_value(s) {
                return String::new();
            }
            let path = resolve(&p.root, s).to_string_lossy().into_owned();
            if safe_value(&path) {
                path
            } else {
                String::new()
            }
        };
        let package_dir = local(&p.package_dir);
        if package_dir.is_empty() {
            return;
        }
        let entry = Entry {
            repo: repo.into(),
            group: group.into(),
            name: name.into(),
            preferences: Preferences {
                package_dir,
                message_source: if p.message_source == "file" {
                    "file"
                } else {
                    "text"
                }
                .into(),
                message_file: local(&p.message_file),
                image: local(&p.image),
                filename: if safe_value(&p.filename) {
                    p.filename.clone()
                } else {
                    String::new()
                },
                zip: p.zip,
                replace: p.replace,
                delete_old: p.delete_old && p.replace,
                new_meta: p.new_meta,
            },
        };
        self.entries
            .retain(|e| !(e.repo == repo && e.group == group && e.name == name));
        self.entries.push(entry);
        if self.entries.len() > MAX_ENTRIES {
            self.entries.drain(..self.entries.len() - MAX_ENTRIES);
        }
    }
}

fn safe_key(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 256
        && safe_value(s)
        && s.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn safe_value(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    s.len() <= 2048
        && !s.chars().any(char::is_control)
        && ![
            "://",
            "t.me",
            "telegram.me",
            "joinchat",
            "token",
            "password",
            "secret",
            "invite",
            "api_key",
            "apikey",
            "bearer",
            "key=",
            "?",
            "#",
            "@",
        ]
        .iter()
        .any(|needle| lower.contains(needle))
        && !s
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|part| part.len() > 80)
}

fn layout_for(path: &Path) -> Option<TuiStoreLayout> {
    let settings = path.parent()?.parent()?.parent()?;
    let layout = TuiStoreLayout::from_settings_dir(settings);
    (layout.publish_defaults_file() == path).then_some(layout)
}

pub(super) fn load_migrating(path: Option<&Path>, legacy: Option<&Path>) -> Cache {
    let Some(path) = path else {
        return Cache::default();
    };
    let Some(layout) = layout_for(path) else {
        return Cache::default();
    };
    let bytes = match layout.read_bytes(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            let Some(bytes) = legacy.and_then(|p| layout.read_bytes(p).ok()) else {
                return Cache::default();
            };
            bytes
        }
        Err(_) => return Cache::default(),
    };
    if bytes.len() as u64 > MAX_BYTES {
        return Cache::default();
    }
    let Ok(mut cache) = serde_json::from_slice::<Cache>(&bytes) else {
        return Cache::default();
    };
    if cache.schema != 1 {
        return Cache::default();
    }
    cache.entries.retain(|e| {
        let p = &e.preferences;
        [&e.repo, &e.group, &e.name].iter().all(|s| safe_key(s))
            && [&p.package_dir, &p.message_file, &p.image, &p.filename]
                .iter()
                .all(|s| safe_value(s))
            && matches!(p.message_source.as_str(), "text" | "file")
            && !p.package_dir.is_empty()
    });
    if cache.entries.len() > MAX_ENTRIES {
        cache.entries.drain(..cache.entries.len() - MAX_ENTRIES);
    }
    cache
}

pub(super) fn save(path: &Path, cache: &Cache) {
    let _ = save_inner(path, cache);
}
fn save_inner(path: &Path, cache: &Cache) -> std::io::Result<()> {
    let Some(layout) = layout_for(path) else {
        return Err(std::io::Error::other("non-canonical publish defaults path"));
    };
    let bytes = serde_json::to_vec(cache)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Ok(());
    }
    layout.write_bytes(path, &bytes)
}
