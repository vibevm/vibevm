#![deny(unsafe_code)]
use super::*;

#[derive(Default)]
pub(crate) struct Controls {
    pub values: std::collections::BTreeMap<&'static str, String>,
    pub editing: Option<String>,
    pub script: Option<String>,
    pub config: String,
    pub grids: Vec<String>,
}

impl Setting {
    pub(crate) fn control_default(self) -> &'static str {
        match self {
            DefaultGrid => "tiled",
            DesktopMode => "tiling",
            ConfirmClose => "off",
            SelectionModifier => "Shift",
            HandOver | ResizeHud => "on",
            _ => vibe_mux::model::options::catalog()
                .find(|(k, _)| *k == self.descriptor().key)
                .map_or("", |(_, v)| v),
        }
    }
    pub(crate) fn control(self) -> bool {
        matches!(
            self,
            Clipboard
                | BaseIndex
                | Border
                | Passthrough
                | History
                | WindowSize
                | ConfigFile
                | DefaultGrid
                | DesktopMode
                | ConfirmClose
                | SelectionModifier
                | FollowMouse
                | HandOver
                | ResizeHud
        )
    }
}

impl Controls {
    pub fn value(&self, setting: Setting) -> &str {
        self.values
            .get(setting.descriptor().key)
            .map_or_else(|| setting.control_default(), String::as_str)
    }
    pub fn reset(&mut self, setting: Setting) {
        let item = setting.descriptor();
        if item.scope == "client" {
            self.values.remove(item.key);
            return;
        }
        let key = item.tmux_option.unwrap_or(item.key);
        self.script = Some(if item.scope == "-s" {
            format!("set-option -su {key}")
        } else if item.scope == "-w" {
            format!("set-option -wu {key}; set-option -gwu {key}")
        } else if item.scope == "-p" {
            format!("set-option -pu {key}; set-option -gpu {key}")
        } else {
            format!("set-option -gu {key}")
        });
    }
    fn set(&mut self, setting: Setting, value: &str) {
        let item = setting.descriptor();
        if item.scope == "client" {
            self.values.insert(item.key, value.into());
            return;
        }
        let flag = match item.scope {
            "-s" => "-s",
            "-w" => "-gw",
            "-p" => "-gp",
            _ => "-g",
        };
        self.script = Some(format!("set-option {flag} {} {value}", item.key));
    }
    pub fn activate(&mut self, setting: Setting) {
        let modes: &[&str] = match setting {
            HandOver => {
                self.set(
                    WindowSize,
                    if self.value(HandOver) == "on" {
                        "manual"
                    } else {
                        "latest"
                    },
                );
                return;
            }
            DefaultGrid => {
                let current = self.grids.iter().position(|v| v == self.value(setting));
                if !self.grids.is_empty() {
                    let next = current.map_or(0, |i| (i + 1) % self.grids.len());
                    self.values
                        .insert(setting.descriptor().key, self.grids[next].clone());
                }
                return;
            }
            FollowMouse | ConfirmClose | ResizeHud => &["off", "on"],
            DesktopMode => &["tiling", "grid"],
            SelectionModifier => &["Shift", "Alt", "Ctrl"],
            WindowSize => &["latest", "manual", "largest", "smallest"],
            Clipboard => &["on", "external", "off"],
            Border => &["off", "top", "bottom"],
            Passthrough => &["off", "on", "all"],
            BaseIndex | History => {
                self.editing = Some(self.value(setting).into());
                return;
            }
            _ => return,
        };
        let current = modes
            .iter()
            .position(|v| *v == self.value(setting))
            .unwrap_or_default();
        self.set(setting, modes[(current + 1) % modes.len()]);
    }
    pub fn input(&mut self, key: K, setting: Setting) {
        let Some(text) = &mut self.editing else {
            return;
        };
        match key {
            K::Esc => self.editing = None,
            K::Char(c) if c.is_ascii_digit() && text.len() < 10 => text.push(c),
            K::Backspace => {
                text.pop();
            }
            K::Enter => {
                if let Ok(n) = text.parse::<u32>() {
                    self.editing = None;
                    self.set(setting, &n.to_string());
                }
            }
            _ => (),
        }
    }
}
