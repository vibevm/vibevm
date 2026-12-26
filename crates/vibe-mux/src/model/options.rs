#![deny(unsafe_code)]
use super::config;
pub use super::config::{catalog, config_path, list_all, scope};
use crate::wm::Size;
use std::{collections::BTreeMap, time::Duration};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaneBorderStatus {
    Off,
    Top,
    Bottom,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AllowPassthrough {
    Off,
    On,
    All,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowSize {
    Latest,
    Largest,
    Smallest,
    Manual,
}

#[derive(Clone, Debug)]
pub struct OptionStore {
    base_index: u32,
    base_index_explicit: bool,
    pane_border_status: PaneBorderStatus,
    pane_border_status_explicit: bool,
    pub window_size: WindowSize,
    pub allow_passthrough: AllowPassthrough,
    pub aggressive_resize: bool,
    pub default_size: Size,
    pub repeat_time: Duration,
    values: BTreeMap<String, String>,
    user: BTreeMap<String, String>,
}
impl Default for OptionStore {
    fn default() -> Self {
        Self {
            base_index: 0,
            base_index_explicit: false,
            pane_border_status: PaneBorderStatus::Off,
            pane_border_status_explicit: false,
            window_size: WindowSize::Latest,
            allow_passthrough: AllowPassthrough::Off,
            aggressive_resize: false,
            default_size: Size { cols: 80, rows: 24 },
            repeat_time: Duration::from_millis(500),
            values: BTreeMap::new(),
            user: BTreeMap::new(),
        }
    }
}
impl OptionStore {
    pub(crate) fn update(&mut self, key: &str, value: Option<&str>, ui: bool) {
        if config::default_value(key).is_some() {
            if let Some(v) = value {
                self.values.insert(key.into(), v.into());
            } else {
                self.values.remove(key);
            }
        }
        match key {
            "repeat-time" => self.repeat_time = Duration::from_millis(self.number(key)),
            "aggressive-resize" => self.aggressive_resize = value == Some("on"),
            "default-size" => {
                let (x, y) = self.value(key).split_once('x').unwrap();
                self.default_size = Size {
                    cols: x.parse().unwrap(),
                    rows: y.parse().unwrap(),
                };
            }
            "base-index" => {
                if let Some(i) = value.and_then(|v| v.parse().ok()) {
                    self.set_base_index(i)
                } else {
                    self.base_index_explicit = false;
                    self.base_index = 0;
                }
            }
            "pane-border-status" => {
                self.set_pane_border_status(match value {
                    Some("top") => PaneBorderStatus::Top,
                    Some("bottom") => PaneBorderStatus::Bottom,
                    None if ui => PaneBorderStatus::Top,
                    _ => PaneBorderStatus::Off,
                });
                self.pane_border_status_explicit = value.is_some();
            }
            "allow-passthrough" => {
                self.allow_passthrough = match value {
                    Some("on") => AllowPassthrough::On,
                    Some("all") => AllowPassthrough::All,
                    _ => AllowPassthrough::Off,
                }
            }
            "window-size" => {
                self.window_size = match value {
                    Some("largest") => WindowSize::Largest,
                    Some("smallest") => WindowSize::Smallest,
                    Some("manual") => WindowSize::Manual,
                    _ => WindowSize::Latest,
                }
            }
            k if k.starts_with('@') => {
                if let Some(v) = value {
                    self.set_user(k.into(), v.into());
                } else {
                    self.user.remove(k);
                }
            }
            _ => (),
        }
    }
    pub fn value(&self, key: &str) -> &str {
        let key = config::canonical(key);
        if key.starts_with('@') {
            return self.user(key).unwrap_or_default();
        }
        if key == "pane-border-status" {
            return match self.pane_border_status {
                PaneBorderStatus::Top => "top",
                PaneBorderStatus::Bottom => "bottom",
                PaneBorderStatus::Off => "off",
            };
        }
        self.values
            .get(key)
            .map(String::as_str)
            .or_else(|| config::default_value(key))
            .unwrap_or("")
    }
    pub fn number(&self, key: &str) -> u64 {
        self.value(key).parse().unwrap_or_default()
    }
    /// Produce the visible rows in terminal coordinates; an empty first row leaves
    /// space for the native widgets. Preserve style/range directives for the renderer.
    pub fn status_rows(
        &self,
        height: u16,
        ctx: &crate::bus::formats::FormatContext,
    ) -> Vec<(u16, String)> {
        let count = match self.value("status") {
            "off" => 0,
            "on" => 1,
            n => n.parse().unwrap_or(1),
        }
        .min(height);
        let first = if self.value("status-position") == "top" {
            0
        } else {
            height - count
        };
        (0..count)
            .map(|i| {
                let row = self.value(&format!("status-format[{i}]"));
                let text = if i == 0 && row.is_empty() {
                    [self.value("status-left"), self.value("status-right")]
                        .into_iter()
                        .filter(|v| !v.is_empty())
                        .map(|v| ctx.expand(v))
                        .collect::<Vec<_>>()
                        .join(" ")
                } else {
                    ctx.expand(row)
                };
                (first + i, text)
            })
            .collect()
    }
    pub fn copy_motion(&self, key: &str) -> Option<(i16, i16)> {
        match (self.value("mode-keys"), key) {
            ("vi", "h") | ("emacs", "C-b") => Some((-1, 0)),
            ("vi", "l") | ("emacs", "C-f") => Some((1, 0)),
            ("vi", "j") | ("emacs", "C-n") => Some((0, 1)),
            ("vi", "k") | ("emacs", "C-p") => Some((0, -1)),
            _ => None,
        }
    }
    pub fn switch_match(
        &self,
        label: &str,
        needle: &str,
    ) -> Option<(std::ops::Range<usize>, &str)> {
        if needle.is_empty() {
            return None;
        }
        let start = label.find(needle)?;
        Some((
            start..start + needle.len(),
            self.value("switch-mode-match-style"),
        ))
    }
    pub fn session(&self, ui: bool) -> Self {
        let mut options = self.clone();
        if ui && !options.base_index_explicit {
            options.base_index = 1;
        }
        options
    }
    pub fn base_index(&self) -> u32 {
        self.base_index
    }
    pub fn set_base_index(&mut self, index: u32) {
        self.base_index = index;
        self.base_index_explicit = true;
    }
    pub fn pane_border_status(&self) -> PaneBorderStatus {
        self.pane_border_status
    }
    pub fn pane_border_status_explicit(&self) -> bool {
        self.pane_border_status_explicit
    }
    pub fn set_pane_border_status(&mut self, status: PaneBorderStatus) {
        self.pane_border_status = status;
        self.pane_border_status_explicit = true;
    }
    pub(super) fn attach_ui(&mut self) {
        if !self.pane_border_status_explicit() {
            self.pane_border_status = PaneBorderStatus::Top;
        }
    }
    pub fn set_user(&mut self, key: String, value: String) -> bool {
        if !key.starts_with('@') || key.len() == 1 {
            return false;
        }
        self.user.insert(key, value);
        true
    }
    pub fn user(&self, key: &str) -> Option<&str> {
        self.user.get(key).map(String::as_str)
    }
}
