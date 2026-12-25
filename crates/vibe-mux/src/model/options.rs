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
            user: BTreeMap::new(),
        }
    }
}
impl OptionStore {
    pub(crate) fn update(&mut self, key: &str, value: Option<&str>, ui: bool) {
        match key {
            "base-index" => {
                self.base_index_explicit = value.is_some();
                self.base_index = value.and_then(|s| s.parse().ok()).unwrap_or(0)
            }
            "pane-border-status" => {
                self.pane_border_status_explicit = value.is_some();
                self.pane_border_status = match value {
                    Some("top") => PaneBorderStatus::Top,
                    Some("bottom") => PaneBorderStatus::Bottom,
                    None if ui => PaneBorderStatus::Top,
                    _ => PaneBorderStatus::Off,
                }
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
        if !self.pane_border_status_explicit {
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
