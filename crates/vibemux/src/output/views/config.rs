use super::*;
use crate::{
    input::LeaderKey,
    services::settings::{DockVisibility as Dock, Leader, RibbonMode as Mode},
    shell::desktop::dock::DockVisibility,
};
use settings::{DockMode, Setting::*, SettingsIntent};
use std::{env, fs, path::PathBuf};
use vibe_tui_kit::widgets::RibbonTarget;

pub(super) fn root() -> Option<PathBuf> {
    env::var_os("VIBE_SETTINGS")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("HOME")
                .or_else(|| env::var_os("USERPROFILE"))
                .map(|p| PathBuf::from(p).join(".vibe"))
        })
        .filter(|p| p.is_absolute())
}
#[derive(Default)]
pub(crate) struct Config {
    path: Option<PathBuf>,
    source: String,
    pub error: bool,
    pub hits: Vec<(RibbonTarget, Rect)>,
}
impl Views {
    pub fn load_config(&mut self, d: Display) {
        if self.settings.is_some() {
            return;
        }
        let path = env::var_os("VIBEMUX_SETTINGS")
            .map(PathBuf::from)
            .or_else(|| root().map(|p| p.join("settings.toml")));
        self.config.path = path.filter(|p| p.is_absolute());
        if let Some(p) = &self.config.path {
            match fs::read_to_string(p) {
                Ok(s) => self.config.source = s,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                Err(_) => self.config.error = true,
            }
        }
        let prefs = VibemuxSettings::load(&self.config.source, "", "", "").unwrap_or_else(|_| {
            self.config.error = true;
            VibemuxSettings::load("", "", "", "").unwrap()
        });
        let p = prefs.effective();
        self.settings = Some(settings::Settings::new(
            settings::Preview {
                ribbon: match p.ribbon_mode {
                    Mode::AutoHide => RibbonMode::AutoHide,
                    Mode::TabsOnly => RibbonMode::TabsOnly,
                    Mode::Expanded => RibbonMode::Expanded,
                },
                dock: match p.dock_visibility {
                    Dock::Always => DockMode::Always,
                    Dock::AutoHide => DockMode::Hide,
                    Dock::Off => DockMode::Off,
                },
                leader: match p.leader {
                    Leader::CtrlB => LeaderKey::CtrlB,
                    Leader::F12 => LeaderKey::F12,
                },
                reduce_motion: p.reduced_motion,
                tier: d.tier,
                mouse: true,
                slim: true,
                broadcast: false,
                theme: settings::Appearance::System,
            },
            vibe_tui_kit::collision::Terminal {
                macos: cfg!(target_os = "macos"),
                konsole: false,
            },
        ));
        self.preferences = Some(prefs);
    }
    pub fn draft(&self) -> settings::Preview {
        self.settings.as_ref().unwrap().draft
    }
    pub fn dock_mode(&self) -> DockVisibility {
        match self.draft().dock {
            DockMode::Always => DockVisibility::Always,
            DockMode::Hide => DockVisibility::AutoHide,
            DockMode::Off => DockVisibility::Off,
        }
    }
    fn save(&mut self) -> Result<(), String> {
        let draft = self.draft();
        let prefs = self.preferences.as_mut().unwrap();
        prefs.edit(|p| {
            p.reduced_motion = draft.reduce_motion;
            p.leader = if draft.leader == LeaderKey::F12 {
                Leader::F12
            } else {
                Leader::CtrlB
            };
            p.ribbon_mode = match draft.ribbon {
                RibbonMode::Expanded => Mode::Expanded,
                RibbonMode::TabsOnly => Mode::TabsOnly,
                _ => Mode::AutoHide,
            };
            p.dock_visibility = match draft.dock {
                DockMode::Always => Dock::Always,
                DockMode::Hide => Dock::AutoHide,
                DockMode::Off => Dock::Off,
            };
        })?;
        if let Some(path) = &self.config.path {
            if self.config.error
                || fs::read_to_string(path).unwrap_or_default() != self.config.source
            {
                return Err("settings changed".into());
            }
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            prefs.save(path)?;
            self.config.source = fs::read_to_string(path).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    pub fn setting_click(&mut self, target: RibbonTarget) {
        let intent = self.settings.as_mut().unwrap().command(target);
        if let Some(intent) = intent {
            self.apply_setting(intent);
        }
    }
    fn apply_setting(&mut self, intent: SettingsIntent) {
        match intent {
            SettingsIntent::OpenPage => self.page = "settings",
            SettingsIntent::OpenGridEditor => self.page = "grids",
            SettingsIntent::Preview(Ribbon | Dock | Motion | Leader, _) => {
                if self.save().is_err() {
                    self.config.error = true;
                }
            }
            _ => (),
        }
    }
    pub(super) fn settings_page(&mut self, d: Display, key: Option<KeyEvent>, b: &mut Buffer) {
        let quick = self.page == "quick";
        let page = self.settings.as_mut().unwrap();
        let options = [
            Leader, Ribbon, Dock, Motion, Theme, Mouse, Slim, Broadcast, Grids, All,
        ];
        let i = options.iter().position(|v| *v == page.selected).unwrap();
        if let Some(k) = key
            && !page.receipt(k)
        {
            match k.code {
                K::Down => page.selected = options[(i + 1) % options.len()],
                K::Up => page.selected = options[(i + options.len() - 1) % options.len()],
                K::Char('a') if quick => self.page = "settings",
                K::Char('h') if quick => self.page = "search",
                K::Enter | K::Char(' ') | K::Right => {
                    let intent = page.activate(page.selected);
                    self.apply_setting(intent);
                }
                _ => (),
            }
        }
        let page = self.settings.as_ref().unwrap();
        if self.page == "quick" {
            self.config.hits = page.ribbon(d.lang, b.area, b);
        } else if self.page == "settings" {
            page.page(d.lang, "", &[], b.area, b);
        }
        if self.config.error && !b.area.is_empty() {
            b.set_stringn(
                0,
                d.height - 1,
                d.lang.tr("Settings not saved", "Настройки не сохранены"),
                d.width as usize,
                vibe_tui_kit::UiTokens::for_tier(d.tier).ribbon,
            );
        }
    }
}
