#![deny(unsafe_code)]
use super::*;

#[derive(Default)]
pub(crate) struct Controls {
    pub values: std::collections::BTreeMap<&'static str, String>,
    pub editing: Option<String>,
    pub script: Option<String>,
    pub config: String,
}

impl Setting {
    pub(crate) fn control(self) -> bool {
        matches!(
            self,
            BaseIndex | Border | Passthrough | History | WindowSize | ConfigFile
        )
    }
}

impl Controls {
    pub fn value(&self, setting: Setting) -> &str {
        self.values
            .get(setting.descriptor().key)
            .map_or("", String::as_str)
    }
    pub fn reset(&mut self, setting: Setting) {
        let item = setting.descriptor();
        let key = item.key;
        self.script = Some(if item.scope == "-w" {
            format!("set-option -wu {key}; set-option -gwu {key}")
        } else {
            format!("set-option -gu {key}")
        });
    }
    fn set(&mut self, setting: Setting, value: &str) {
        let item = setting.descriptor();
        let flag = if item.scope == "-w" { "-gw" } else { "-g" };
        self.script = Some(format!("set-option {flag} {} {value}", item.key));
    }
    pub fn activate(&mut self, setting: Setting) {
        let modes: &[&str] = match setting {
            WindowSize => &["latest", "manual", "largest", "smallest"],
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
