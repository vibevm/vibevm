#![deny(unsafe_code)]
use super::{Error, Tab, Tabs, gate, normalize};
use std::path::Path;

#[derive(Default, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoadState {
    #[default]
    Idle,
    Loading,
    Reloading,
    Stopped,
}

/// Only absolute local file URLs with an explicit worktree are eligible.
/// Reject ambiguous separators and dot traversal before filesystem resolution.
fn target(input: &str, tree: Option<&Path>) -> Result<String, Error> {
    let Some(raw) = input.strip_prefix("file://") else {
        return normalize(input, false);
    };
    let root = tree
        .ok_or(Error::InvalidAddress)?
        .canonicalize()
        .map_err(|_| Error::InvalidAddress)?;
    if !raw.starts_with('/')
        || raw.starts_with("//")
        || raw.contains(['?', '#', '\\'])
        || raw.chars().any(char::is_control)
    {
        return Err(Error::InvalidAddress);
    }
    let mut bytes = raw.bytes();
    let mut decoded = Vec::new();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let mut hex = || {
                bytes
                    .next()
                    .and_then(|c| (c as char).to_digit(16))
                    .ok_or(Error::InvalidAddress)
            };
            let b = (hex()? * 16 + hex()?) as u8;
            if b.is_ascii_control() || matches!(b, b'/' | b'\\' | b'%') {
                return Err(Error::InvalidAddress);
            }
            decoded.push(b);
        } else {
            decoded.push(b);
        }
    }
    let path = std::str::from_utf8(&decoded).map_err(|_| Error::InvalidAddress)?;
    if path.split('/').any(|p| p == "..") {
        return Err(Error::InvalidAddress);
    }
    #[cfg(windows)]
    let path = &path[1..];
    let path = Path::new(path);
    if !path.is_absolute() {
        return Err(Error::InvalidAddress);
    }
    let resolved =
        gate::confined(&root, path, gate::Access::Read, &[]).map_err(|_| Error::InvalidAddress)?;
    if resolved == root {
        return Err(Error::InvalidAddress);
    }
    Ok(input.to_owned())
}

impl Tabs {
    pub fn open_in(&mut self, tree: &Path, input: &str) -> Result<u64, Error> {
        self.insert(
            target(input, Some(tree))?,
            None,
            0,
            &super::preferences_for(tree),
        )?
        .ok_or(Error::Denied)
    }
}
impl Tab {
    pub fn navigate_in(&mut self, tree: &Path, input: &str) -> Result<(), Error> {
        self.push_url(target(input, Some(tree))?);
        Ok(())
    }
    pub(super) fn begin_load(&mut self) {
        self.find = None;
        self.address = None;
        self.load = LoadState::Loading;
    }
    pub(super) fn traverse(&mut self, tree: Option<&Path>, forward: bool) -> Result<(), Error> {
        let next = self
            .cursor
            .checked_add_signed(if forward { 1 } else { -1 })
            .ok_or(Error::HistoryBoundary)?;
        let url = self.entries.get(next).ok_or(Error::HistoryBoundary)?;
        target(url, tree)?;
        self.cursor = next;
        self.begin_load();
        Ok(())
    }
    pub fn back(&mut self, tree: &Path) -> Result<(), Error> {
        self.traverse(Some(tree), false)
    }
    pub fn forward(&mut self, tree: &Path) -> Result<(), Error> {
        self.traverse(Some(tree), true)
    }
    pub fn reload(&mut self, tree: &Path) -> Result<(), Error> {
        target(self.url(), Some(tree))?;
        self.begin_load();
        self.load = LoadState::Reloading;
        Ok(())
    }
    pub fn stop(&mut self) {
        self.load = LoadState::Stopped;
    }
}
