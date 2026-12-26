#![deny(unsafe_code)]
//! Edit only L1. Never serialize the composed view back into a trusted layer.
use std::path::Path;
pub use vibe_settings::vibemux::{DockVisibility, Grid, Leader, Preferences, RibbonMode};
use vibe_settings::{
    loader::LayeredRaw,
    vibemux::{parse, render, resolve},
};

pub struct VibemuxSettings {
    raw: LayeredRaw,
    repo: String,
    user: Preferences,
    effective: Preferences,
}
impl VibemuxSettings {
    /// `repo` is the canonical identity supplied by the host.
    pub fn load(user: &str, shared: &str, local: &str, repo: &str) -> Result<Self, String> {
        let mut raw = LayeredRaw::new();
        raw.l1 = parse(user)?;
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
        for part in std::iter::once(&"vibemux").chain(parents) {
            table = table
                .entry((*part).to_owned())
                .or_insert_with(|| vibe_settings::vibemux::parse("").unwrap().into())
                .as_table_mut()
                .ok_or("invalid settings table")?;
        }
        table.insert(
            (*key).into(),
            serde_json::from_value(value).map_err(|e| e.to_string())?,
        );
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
        vibe_settings::persist::write_layer(path, &self.raw.l1, vibe_settings::loader::Layer::L1)
            .map_err(|e| e.to_string())
    }
}
