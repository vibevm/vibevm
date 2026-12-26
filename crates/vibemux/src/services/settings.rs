#![deny(unsafe_code)]
//! Edit L1, except for repository mouse overrides which belong in L3. Never serialize the composed view back into a trusted layer.
use std::path::Path;
pub use vibe_settings::vibemux::{DockVisibility, Grid, Leader, Preferences, RibbonMode};
use vibe_settings::{
    loader::LayeredRaw,
    vibemux::{parse, render},
};

// The shared resolver guards L2. Treat checkout-local L3 as equally
// untrusted, retaining the original layers for a later trust change.
fn resolve(mut raw: LayeredRaw, repo: &str) -> Result<Preferences, String> {
    let trusted = !repo.is_empty()
        && raw
            .l1
            .get("vibemux")
            .and_then(|v| v.get("trusted_repos"))
            .and_then(|v| v.as_array())
            .is_some_and(|ids| ids.iter().any(|id| id.as_str() == Some(repo)));
    if !trusted {
        for layer in [&mut raw.l2, &mut raw.l3] {
            if let Some(grids) = layer
                .get_mut("vibemux")
                .and_then(|v| v.get_mut("grids"))
                .and_then(|v| v.as_table_mut())
            {
                for (_, grid) in grids.iter_mut() {
                    if let Some(t) = grid.as_table_mut() {
                        t.remove("start_cmd");
                        if let Some(slots) = t.get_mut("slots").and_then(|v| v.as_array_mut()) {
                            for slot in slots.iter_mut().filter_map(|s| s.as_table_mut()) {
                                slot.remove("start_cmd");
                            }
                        }
                        // The grid editor also stores slots in the encoded layout.
                        if let Some(wire) = t.get("vmx1").and_then(|v| v.as_str())
                            && let Some(mut spec) = vibe_mux::wm::grid::GridSpec::from_vmx1(wire)
                        {
                            for slot in &mut spec.slots {
                                slot.start_cmd = None;
                            }
                            t.insert("vmx1".into(), spec.to_vmx1().ok_or("invalid grid")?.into());
                        }
                    }
                }
            }
        }
    }
    vibe_settings::vibemux::resolve(raw, repo)
}
#[derive(Clone)]
pub struct VibemuxSettings {
    raw: LayeredRaw,
    repo: String,
    user: Preferences,
    effective: Preferences,
}
impl VibemuxSettings {
    pub fn load_for_dir(user: &str, dir: &Path) -> Result<Self, String> {
        let dir = dir.canonicalize().map_err(|e| e.to_string())?;
        let Some(root) = dir.ancestors().find(|r| r.join(".git").exists()) else {
            return Self::load_user(user);
        };
        // Bind trust to this checkout, never to a path supplied by a gitfile.
        let repo = root.to_str().ok_or("non-UTF8 repository path")?;
        let read = |file: &str| match std::fs::read_to_string(root.join(".vibe").join(file)) {
            Ok(text) => Ok(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(e.to_string()),
        };
        Self::load(
            user,
            &read("settings.toml")?,
            &read("settings.local.toml")?,
            repo,
        )
    }
    pub(crate) fn refresh_repository(&mut self) -> Result<(), String> {
        if self.repo.is_empty() {
            return Ok(());
        }
        let dir = Path::new(&self.repo).join(".vibe");
        let read = |file: &str| {
            vibe_settings::loader::load_layer(&dir.join(file)).map_err(|e| e.to_string())
        };
        let raw = LayeredRaw {
            l1: self.raw.l1.clone(),
            l2: read("settings.toml")?,
            l3: read("settings.local.toml")?,
        };
        self.effective = resolve(raw.clone(), &self.repo)?;
        self.raw = raw;
        Ok(())
    }
    /// Keep a repository override local to this checkout. Never write shared L2.
    pub(crate) fn save_repository_mouse(&mut self, value: Option<bool>) -> Result<bool, String> {
        use vibe_settings::{loader::Layer, persist::write_layer};
        let mouse = |layer| {
            self.raw
                .layer(layer)
                .get("vibemux")?
                .get("mouse")?
                .as_bool()
        };
        if self.repo.is_empty() || (mouse(Layer::L2).is_none() && mouse(Layer::L3).is_none()) {
            return Ok(false);
        }
        let path = Path::new(&self.repo).join(".vibe/settings.local.toml");
        if vibe_settings::loader::load_layer(&path).map_err(|e| e.to_string())? != self.raw.l3 {
            return Err("repository settings changed".into());
        }
        if mouse(Layer::L3) == value {
            return Ok(true);
        }
        let mut raw = self.raw.clone();
        let table = raw
            .l3
            .entry("vibemux")
            .or_insert_with(|| parse("").unwrap().into())
            .as_table_mut()
            .ok_or("invalid vibemux table")?;
        if let Some(on) = value {
            table.insert("mouse".into(), on.into());
        } else {
            table.remove("mouse");
        }
        let effective = resolve(raw.clone(), &self.repo)?;
        write_layer(&path, &raw.l3, Layer::L3).map_err(|e| e.to_string())?;
        self.raw = raw;
        self.effective = effective;
        Ok(true)
    }
    pub fn load_user(user: &str) -> Result<Self, String> {
        Self::load(user, "", "", "")
    }
    pub fn repository_trust(&self) -> Option<(&str, bool)> {
        let trusted = self.user.trusted_repos.contains(&self.repo);
        let commands = [&self.raw.l2, &self.raw.l3].iter().any(|layer| {
            layer
                .get("vibemux")
                .and_then(|v| v.get("grids"))
                .and_then(|v| v.as_table())
                .map(|grids| {
                    grids.values().any(|g| {
                        g.get("start_cmd").is_some()
                            || g.get("vmx1").is_some()
                            || g.get("slots")
                                .and_then(|s| s.as_array())
                                .is_some_and(|slots| {
                                    slots.iter().any(|slot| slot.get("start_cmd").is_some())
                                })
                    })
                })
                .unwrap_or(false)
        });
        (!self.repo.is_empty() && (commands || trusted)).then_some((&self.repo, trusted))
    }
    pub fn set_repository_trust(&mut self, trust: bool) -> Result<(), String> {
        let (repo, _) = self.repository_trust().ok_or("no repository commands")?;
        let mut ids = self.user.trusted_repos.clone();
        ids.retain(|id| id != repo);
        if trust {
            ids.push(repo.to_owned());
        }
        self.set_local(&["trusted_repos"], serde_json::json!(ids))
    }
    pub fn launch_filter(&self) -> &str {
        self.raw
            .l1
            .get("agents")
            .and_then(|v| v.get("launch"))
            .and_then(|v| v.get("show"))
            .and_then(|v| v.as_str())
            .unwrap_or("terminal")
    }
    /// `repo` is the canonical identity supplied by the host.
    pub fn load(user: &str, shared: &str, local: &str, repo: &str) -> Result<Self, String> {
        let mut raw = LayeredRaw::new();
        raw.l1 = parse(user)?;
        if let Some(show) = raw
            .l1
            .get("agents")
            .and_then(|v| v.get("launch"))
            .and_then(|v| v.get("show"))
            && !matches!(show.as_str(), Some("terminal" | "all"))
        {
            return Err("expected terminal or all for agents.launch.show".into());
        }
        let user = resolve(raw.clone(), "")?;
        raw.l2 = parse(shared)?;
        raw.l3 = parse(local)?;
        let effective = resolve(raw.clone(), repo)?;
        Ok(Self {
            raw,
            repo: repo.into(),
            user,
            effective,
        })
    }
    pub fn effective(&self) -> &Preferences {
        &self.effective
    }
    pub fn start_cmd(&self, id: &str) -> Option<&str> {
        self.effective.grids.get(id)?.start_cmd.as_deref()
    }
    pub fn edit(&mut self, change: impl FnOnce(&mut Preferences)) -> Result<(), String> {
        let mut user = self.user.clone();
        change(&mut user);
        let mut raw = self.raw.clone();
        raw.l1 = parse(&render(raw.l1, &user)?)?;
        // Older schemas include a synthetic default in flattened preferences.
        if let Some(t) = raw.l1.get_mut("vibemux").and_then(|v| v.as_table_mut()) {
            t.remove("launch_show");
        }
        let effective = resolve(raw.clone(), &self.repo)?;
        self.raw = raw;
        self.user = user;
        self.effective = effective;
        Ok(())
    }
    /// Update one standalone L1 field without copying repository overrides into L1.
    pub(crate) fn set_local(
        &mut self,
        path: &[&str],
        value: serde_json::Value,
    ) -> Result<(), String> {
        let mut raw = self.raw.clone();
        let mut table = &mut raw.l1;
        let (key, parents) = path.split_last().ok_or("empty key")?;
        let prefix = Some(if path == ["launch", "show"] {
            &"agents"
        } else {
            &"vibemux"
        });
        for part in prefix.into_iter().chain(parents) {
            table = table
                .entry((*part).to_owned())
                .or_insert_with(|| vibe_settings::vibemux::parse("").unwrap().into())
                .as_table_mut()
                .ok_or("invalid settings table")?;
        }
        if value.is_null() {
            table.remove(*key);
        } else {
            table.insert(
                (*key).into(),
                serde_json::from_value(value).map_err(|e| e.to_string())?,
            );
        }
        let user = resolve(
            LayeredRaw {
                l1: raw.l1.clone(),
                ..LayeredRaw::new()
            },
            "",
        )?;
        let effective = resolve(raw.clone(), &self.repo)?;
        self.user = user;
        self.effective = effective;
        self.raw = raw;
        Ok(())
    }
    pub fn put_grid(&mut self, id: String, grid: Grid) -> Result<(), String> {
        if id.trim().is_empty() {
            return Err("empty grid id".into());
        }
        self.edit(|p| {
            p.grids.insert(id, grid);
        })
    }
    pub fn remove_grid(&mut self, id: &str) -> Result<(), String> {
        self.edit(|p| {
            p.grids.remove(id);
        })
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        use vibe_settings::{
            agents::{Writer, save_setting},
            loader::Layer,
        };
        let current = match std::fs::read_to_string(path) {
            Ok(text) => parse(&text)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Default::default(),
            Err(e) => return Err(e.to_string()),
        };
        let previous = current
            .get("agents")
            .and_then(|v| v.get("launch"))
            .and_then(|v| v.get("show"))
            .and_then(|v| v.as_str());
        let mut next = self.raw.l1.clone();
        if previous.is_some() && !self.has_local("launch.show") {
            return Writer::InteractiveTui
                .clear(path, Layer::L1, "agents.launch.show")
                .map_err(|e| e.to_string());
        }
        if self.has_local("launch.show") && previous != Some(self.launch_filter()) {
            save_setting(
                path,
                Layer::L1,
                Writer::InteractiveTui,
                "agents.launch.show",
                self.launch_filter().into(),
            )
            .map_err(|e| e.to_string())?;
            let stored = parse(&std::fs::read_to_string(path).map_err(|e| e.to_string())?)?;
            if let Some(agents) = stored.get("agents") {
                next.insert("agents".into(), agents.clone());
            }
            if stored == next {
                return Ok(());
            }
        }
        vibe_settings::persist::write_layer(path, &next, Layer::L1).map_err(|e| e.to_string())
    }
}

impl VibemuxSettings {
    pub(crate) fn setting_origin(
        &self,
        key: &str,
        user: &str,
        path: Option<&Path>,
    ) -> Option<String> {
        let dir = Path::new(&self.repo).join(".vibe");
        for (layer, file) in [
            (&self.raw.l3, Some(dir.join("settings.local.toml"))),
            (&self.raw.l2, Some(dir.join("settings.toml"))),
            (&self.raw.l1, None),
        ] {
            let mut keys = key.split('.');
            let root = layer.get(keys.next()?);
            if keys.fold(root, |v, k| v?.get(k)).is_none() {
                continue;
            }
            if let Some(file) = file {
                let source = std::fs::read_to_string(&file).ok()?;
                return Some(location(&source, key, &file.to_string_lossy()));
            }
            let file = path.and_then(Path::to_str).unwrap_or("settings.toml");
            return Some(location(user, key, file));
        }
        None
    }
    pub(crate) fn has_local(&self, key: &str) -> bool {
        if key == "launch.show" {
            return self
                .raw
                .l1
                .get("agents")
                .and_then(|v| v.get("launch"))
                .and_then(|v| v.get("show"))
                .is_some();
        }
        key.split('.')
            .try_fold(self.raw.l1.get("vibemux"), |v, k| Some(v?.get(k)))
            .flatten()
            .is_some()
    }
    // Save the catalogue first. A retry after an interrupted migration never replaces a newer kind.
    pub(crate) fn migrate(&mut self, path: &Path) -> Result<bool, String> {
        let mut table = self
            .raw
            .l1
            .get_mut("vibemux")
            .and_then(|v| v.as_table_mut());
        let legacy = table.as_mut().and_then(|t| t.remove("launcher"));
        let flat = table.and_then(|t| t.remove("launch_show"));
        let top = self
            .raw
            .l1
            .get_mut("launch")
            .and_then(|v| v.as_table_mut())
            .and_then(|t| t.remove("show"));
        if self
            .raw
            .l1
            .get("launch")
            .and_then(|v| v.as_table())
            .is_some_and(|t| t.is_empty())
        {
            self.raw.l1.remove("launch");
        }
        let show = top
            .or(flat)
            .or_else(|| legacy.as_ref()?.get("show").cloned());
        if legacy.is_none() && show.is_none() {
            return Ok(false);
        }
        let kinds = legacy.as_ref().and_then(|v| v.get("kind_override"));
        if let Some(show) = show {
            let launch = self
                .raw
                .l1
                .entry("agents")
                .or_insert(parse("")?.into())
                .as_table_mut()
                .ok_or("invalid agents table")?
                .entry("launch")
                .or_insert(parse("")?.into())
                .as_table_mut()
                .ok_or("invalid launch table")?;
            let value = launch.entry("show").or_insert(show);
            if !matches!(value.as_str(), Some("terminal" | "all")) {
                return Err("expected terminal or all for agents.launch.show".into());
            }
        }
        if let Some(kinds) = kinds {
            use vibe_app::{EventKind, HomeEvent, SettingsRoot, UserLauncher, UserLaunchers};
            let home = SettingsRoot::new(path.parent().ok_or("missing home")?);
            let _lock = home.lock().map_err(|e| e.to_string())?;
            let mut layer = UserLaunchers::load(&home).map_err(|e| e.to_string())?;
            for (key, value) in kinds.as_table().ok_or("invalid kind overrides")? {
                let kind = value
                    .as_str()
                    .filter(|v| {
                        matches!(v.to_ascii_lowercase().as_str(), "gui" | "tui" | "command")
                    })
                    .ok_or("invalid kind")?;
                if let Some(row) = layer.launchers.iter_mut().find(|r| r.key == *key) {
                    row.kind.get_or_insert_with(|| kind.into());
                } else {
                    layer.launchers.push(UserLauncher {
                        key: key.clone(),
                        kind: Some(kind.into()),
                        ..Default::default()
                    });
                }
            }
            layer
                .save(&home, &HomeEvent::new(EventKind::LaunchersChanged))
                .map_err(|e| e.to_string())?;
        }
        self.user = resolve(
            LayeredRaw {
                l1: self.raw.l1.clone(),
                ..LayeredRaw::new()
            },
            "",
        )?;
        self.effective = resolve(self.raw.clone(), &self.repo)?;
        Ok(true)
    }
}

fn location(source: &str, key: &str, file: &str) -> String {
    let mut section = String::new();
    for (i, line) in source.lines().enumerate() {
        let line = line.trim();
        if line.starts_with('[') {
            if let Some((name, _)) = line[1..].split_once(']') {
                if name.trim() == key || name.trim().starts_with(&format!("{key}.")) {
                    return format!("{file}:{}", i + 1);
                }
                section = format!("{}.", name.trim());
            }
        } else if let Some((field, _)) = line.split_once('=') {
            let full = format!("{section}{}", field.trim()).replace(['"', '\'', ' '], "");
            if full == key {
                return format!("{file}:{}", i + 1);
            }
        }
    }
    file.into()
}
