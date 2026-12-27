#![deny(unsafe_code)]
use super::*;
use crate::{
    input::LeaderKey,
    services::settings::{DockVisibility as Dock, Leader, RibbonMode as Mode},
    shell::desktop::dock::DockVisibility,
};
use settings::{DockMode, Setting::*, SettingsIntent};
use std::{env, fs, path::PathBuf};
use vibe_tui_kit::widgets::RibbonTarget;

fn detect_konsole() -> bool {
    is_konsole(
        env::var_os("KONSOLE_VERSION").is_some(),
        env::var("TERM_PROGRAM").ok().as_deref(),
    )
}
fn is_konsole(version: bool, program: Option<&str>) -> bool {
    version || program.is_some_and(|v| v.eq_ignore_ascii_case("konsole"))
}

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
    pub(super) conf: Option<PathBuf>,
    pub(super) path: Option<PathBuf>,
    pub(super) source: String,
    pub(super) requested_origins: bool,
    pub extra: super::options::Extra,
    pub options: super::options::Editor,
    pub error: bool,
    pub(super) close_request: Option<String>,
    pub(super) process: String,
    pub(super) confirmed: bool,
    pub(super) mouse_error: bool,
    pub last_mouse: Option<bool>,
    pub pending_mouse: Option<&'static str>,
    pub hits: Vec<(RibbonTarget, Rect)>,
}
impl Config {
    pub(super) fn queue_mouse(&mut self, value: Option<bool>) {
        self.pending_mouse = Some(match value {
            Some(true) => "set-option -g mouse on",
            Some(false) => "set-option -g mouse off",
            None => "set-option -gu mouse",
        });
    }

    pub(super) fn refresh_mouse_source(
        &mut self,
        prefs: &mut Option<VibemuxSettings>,
        mouse: bool,
    ) {
        // L3 may change even if the user file is absent or byte-identical.
        if let Some(p) = prefs {
            self.mouse_error = p.refresh_repository().is_err();
        }
        let Some(path) = &self.path else { return };
        let Ok(current) = fs::read_to_string(path) else {
            return;
        };
        if current == self.source {
            return;
        }
        let (Ok(mut old), Ok(mut new)) = (
            vibe_settings::vibemux::parse(&self.source),
            vibe_settings::vibemux::parse(&current),
        ) else {
            return;
        };
        if new
            .get("vibemux")
            .and_then(|v| v.get("mouse"))
            .and_then(|v| v.as_bool())
            != Some(mouse)
        {
            return;
        }
        for layer in [&mut old, &mut new] {
            if let Some(t) = layer.get_mut("vibemux").and_then(|v| v.as_table_mut()) {
                t.remove("mouse");
                if t.is_empty() {
                    layer.remove("vibemux");
                }
            }
        }
        if old == new
            && let Some(p) = prefs
            && p.set_local(&["mouse"], serde_json::json!(mouse)).is_ok()
        {
            self.source = current;
        }
    }
}
impl Views {
    pub(super) fn command_prompt(
        &mut self,
        d: Display,
        code: Option<K>,
        b: &mut Buffer,
        out: &mut Pending,
    ) {
        match code {
            Some(K::Char(c)) if !c.is_control() => self.query.push(c),
            Some(K::Backspace) => {
                self.query.pop();
            }
            Some(K::Enter) if matches!(self.query.trim(), "settings" | ":settings") => {
                self.close();
                self.open(Some("settings"));
                return;
            }
            Some(K::Enter) => {
                let command = self.query.trim();
                if !command.is_empty() {
                    out.script = Some(command.to_owned());
                    out.prompt = true;
                    out.refresh = true;
                }
                self.close();
                return;
            }
            _ => (),
        }
        if !b.area.is_empty() {
            b.set_stringn(
                0,
                d.height - 1,
                format!(":{}▏", self.query),
                d.width as usize,
                vibe_tui_kit::UiTokens::for_tier(d.tier).ribbon,
            );
        }
    }
    pub fn open(&mut self, opening: Option<&str>) {
        if let Some(mode) = opening {
            self.page = match mode {
                "settings" => {
                    if let Some(page) = &mut self.settings {
                        page.open_appearance();
                    }
                    "settings"
                }
                "sessions" => "sessions",
                "welcome" => "welcome",
                _ => "",
            }
        }
    }
    pub fn load_config(&mut self, d: Display) {
        if self.settings.is_some() {
            return;
        }
        let path = env::var_os("VIBEMUX_SETTINGS")
            .map(PathBuf::from)
            .or_else(|| root().map(|p| p.join("settings.toml")));
        self.load_path(d, path);
    }
    pub(super) fn load_path(&mut self, d: Display, path: Option<PathBuf>) {
        self.config.conf = vibe_mux::model::options::config_path();
        self.config.path = path.filter(|p| p.is_absolute());
        if let Some(p) = &self.config.path {
            match fs::read_to_string(p) {
                Ok(s) => self.config.source = s,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                Err(_) => self.config.error = true,
            }
        }
        let mut prefs = env::current_dir()
            .map_err(|e| e.to_string())
            .and_then(|dir| VibemuxSettings::load_for_dir(&self.config.source, &dir))
            .unwrap_or_else(|_| {
                self.config.error = true;
                VibemuxSettings::load_user(&self.config.source)
                    .unwrap_or_else(|_| VibemuxSettings::load_user("").unwrap())
            });
        if let Some(path) = &self.config.path {
            match prefs.migrate(path) {
                Ok(true)
                    if fs::read_to_string(path).ok().as_ref() == Some(&self.config.source)
                        && prefs.save(path).is_ok() =>
                {
                    match fs::read_to_string(path) {
                        Ok(text) => self.config.source = text,
                        Err(_) => self.config.error = true,
                    }
                }
                Ok(false) => (),
                _ => self.config.error = true,
            }
        }
        let p = prefs.effective();
        let values = serde_json::to_value(p).unwrap_or_default();
        self.config.extra = serde_json::from_value(values.clone()).unwrap_or_default();
        self.config.extra.launch_filter = prefs.launch_filter().into();
        if let Some(root) = self.config.path.as_deref().and_then(|p| p.parent())
            && let Ok(layer) = vibe_app::UserLaunchers::load(&vibe_app::SettingsRoot::new(root))
        {
            self.config.extra.kinds = layer
                .launchers
                .into_iter()
                .filter_map(|row| Some((row.key, row.kind?)))
                .collect();
        }
        self.settings = Some(settings::Settings::new(
            preview(p, d.tier),
            vibe_tui_kit::collision::Terminal {
                macos: cfg!(target_os = "macos"),
                konsole: detect_konsole(),
            },
        ));
        self.preferences = Some(prefs);
    }
    pub(super) fn sync_preview(&mut self, key: &str) {
        let page = self.settings.as_mut().unwrap();
        let next = preview(
            self.preferences.as_ref().unwrap().effective(),
            page.draft.tier,
        );
        let d = &mut page.draft;
        match key {
            "leader" => d.leader = next.leader,
            "ribbon_mode" => d.ribbon = next.ribbon,
            "dock_visibility" => d.dock = next.dock,
            "reduced_motion" => d.reduce_motion = next.reduce_motion,
            "theme" => d.theme = next.theme,
            "slim" => d.slim = next.slim,
            "broadcast" => d.broadcast = next.broadcast,
            "mouse" => {
                d.mouse = next.mouse;
            }
            "grids" | "trusted_repos" => self.gallery = None,
            _ => (),
        }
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
    fn clear_mouse(&mut self) -> Result<(), String> {
        // The holding layer can change without changing the displayed value.
        if let Some(mouse) = self.config.last_mouse {
            self.config
                .refresh_mouse_source(&mut self.preferences, mouse);
        }
        let mut prefs = self.preferences.clone().ok_or("missing settings")?;
        prefs.refresh_repository()?;
        if prefs.save_repository_mouse(None)? {
            self.preferences = Some(prefs);
            // Reload without unsetting the newly exposed layer.
            self.config.pending_mouse = Some("show-options -H");
        } else {
            prefs.set_local(&["mouse"], serde_json::Value::Null)?;
            let old = self.preferences.replace(prefs);
            if let Err(e) = self.persist_preferences() {
                self.preferences = old;
                return Err(e);
            }
            self.config.queue_mouse(None);
        }
        Ok(())
    }
    fn save(&mut self, field: settings::Setting) -> Result<(), String> {
        if field == DirectKeys {
            return self.save_extra(
                "direct_keys",
                if self.settings.as_ref().is_some_and(|s| s.direct) {
                    "true"
                } else {
                    "false"
                },
            );
        }
        let draft = self.draft();
        let key = field
            .descriptor()
            .key
            .strip_prefix("vibemux.")
            .unwrap_or_default();
        let prefs = self.preferences.as_mut().unwrap();
        use serde_json::json;
        // A disk edit need not cause a server option change (or a new frame).
        if field == Mouse {
            prefs.refresh_repository()?;
        }
        match field {
            Mouse if prefs.save_repository_mouse(Some(draft.mouse))? => {
                self.config.queue_mouse(Some(draft.mouse));
                return Ok(());
            }
            Mouse => prefs.set_local(&[key], json!(draft.mouse))?,
            Slim => prefs.set_local(&[key], json!(draft.slim))?,
            Broadcast => prefs.set_local(&[key], json!(draft.broadcast))?,
            Motion => prefs.set_local(&[key], json!(draft.reduce_motion))?,
            Leader | Ribbon | Dock | Theme => {
                prefs.set_local(&[key], json!(draft.choice(field)))?
            }
            _ => return Ok(()),
        }
        self.persist_preferences()?;
        if field == Theme {
            self.config.extra.theme = draft.choice(Theme).into();
        }
        if field == Mouse {
            self.config.queue_mouse(Some(draft.mouse));
        }
        Ok(())
    }
    pub(super) fn grid_trust(&mut self, d: Display, b: &mut Buffer, key: Option<KeyEvent>) {
        let Some(prefs) = self.preferences.as_ref() else {
            return;
        };
        let Some((repo, trusted)) = prefs.repository_trust() else {
            return;
        };
        if d.height == 0 {
            return;
        }
        let action = if trusted {
            d.lang.tr("Revoke trust", "Отозвать доверие")
        } else {
            d.lang.tr("Trust grid commands", "Доверять командам сеток")
        };
        b.set_stringn(
            0,
            d.height - 1,
            format!("T — {action}: {repo}"),
            d.width as usize,
            vibe_tui_kit::UiTokens::for_tier(d.tier).ribbon,
        );
        if key
            .is_some_and(|k| k.kind == crate::input::KeyEventKind::Press && k.code == K::Char('T'))
            && self.config.path.is_some()
        {
            let mut next = prefs.clone();
            if next.set_repository_trust(!trusted).is_err() {
                self.config.error = true;
                return;
            }
            let prev = self.preferences.replace(next);
            if self.persist_preferences().is_err() {
                self.preferences = prev;
                self.config.error = true;
            } else {
                self.gallery = None;
            }
        }
    }
    pub(super) fn persist_preferences(&mut self) -> Result<(), String> {
        let prefs = self.preferences.as_ref().ok_or("missing preferences")?;
        if let Some(path) = &self.config.path {
            let current = match fs::read_to_string(path) {
                Ok(text) => text,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
                Err(e) => return Err(e.to_string()),
            };
            if self.config.error || current != self.config.source {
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
        if self
            .settings
            .as_ref()
            .is_some_and(|s| s.confirm_reset.is_some())
        {
            return;
        }
        let intent = self.settings.as_mut().unwrap().command(target);
        if let Some(intent) = intent {
            self.apply_setting(intent);
        }
    }
    pub(super) fn apply_setting(&mut self, intent: SettingsIntent) {
        match intent {
            SettingsIntent::OpenPage => {
                self.page = if self.page == "settings" {
                    "options"
                } else {
                    "settings"
                }
            }
            SettingsIntent::OpenGridEditor => self.page = "grids",
            SettingsIntent::Preview(field, _) => {
                let previous = self.preferences.clone();
                if self.save(field).is_err() {
                    self.preferences = previous;
                    if field == Mouse {
                        self.settings.as_mut().unwrap().draft.mouse =
                            self.config.last_mouse.unwrap_or_else(|| {
                                self.preferences
                                    .as_ref()
                                    .and_then(|p| serde_json::to_value(p.effective()).ok())
                                    .and_then(|v| v["mouse"].as_bool())
                                    .unwrap_or(true)
                            });
                        self.config.mouse_error = true;
                    } else {
                        self.config.error = true;
                    }
                } else {
                    self.config.mouse_error = false;
                }
            }
        }
    }
    pub(super) fn settings_page(&mut self, d: Display, key: Option<KeyEvent>, b: &mut Buffer) {
        let quick = self.page == "quick";
        let page = self.settings.as_mut().unwrap();
        page.direct = self.config.extra.direct_keys;
        self.config.populate(page);
        if let Some(prefs) = self.preferences.as_ref()
            && (page.selected == DefaultGrid || page.selected == Grids)
        {
            page.controls.grids = grids::Gallery::load_in(prefs, d.lang)
                .grids
                .into_iter()
                .map(|g| g.spec.id)
                .collect();
        }
        // Preserve the original cross-category shortcuts until sidebar navigation.
        let options = settings::SETTINGS;
        let i = options.iter().position(|v| v.id == page.selected).unwrap();
        if let Some(k) = key {
            if quick {
                page.leave_sidebar();
            }
            if !quick
                && page.confirm_reset.is_none()
                && k.kind == crate::input::KeyEventKind::Press
                && page.navigate(k.code)
            {
                // Navigation never activates the newly focused control.
            } else if page.confirm_reset.is_some() || k.code == K::Delete {
                if let Some(intent) = page.reset_key(k) {
                    if matches!(intent, SettingsIntent::Preview(Mouse, _)) {
                        self.config.mouse_error = self.clear_mouse().is_err();
                        self.sync_preview("mouse");
                    } else {
                        self.apply_setting(intent);
                    }
                }
            } else if k.kind == crate::input::KeyEventKind::Press && !page.receipt(k) {
                match k.code {
                    K::Down => page.selected = options[(i + 1) % options.len()].id,
                    K::Up => page.selected = options[(i + options.len() - 1) % options.len()].id,
                    K::Char('a') if quick => self.page = "settings",
                    K::Char('h') if quick => self.page = "search",
                    K::Enter | K::Right | K::Char(' ') if page.selected.inspector_link() => {
                        self.config.options.inspect(page.selected.descriptor().key);
                        self.page = "options";
                    }
                    K::Enter | K::Char(' ') | K::Right => {
                        let intent = page.activate(page.selected);
                        self.apply_setting(intent);
                    }
                    _ => (),
                }
            }
        }
        let page = self.settings.as_mut().unwrap();
        page.direct = self.config.extra.direct_keys;
        page.program = self
            .config
            .extra
            .restore
            .program
            .clone()
            .unwrap_or_default();
        self.pointer.hide_hud = page.controls.value(ResizeHud) == "off";
        if self.page == "quick" {
            self.config.hits = page.ribbon(d.lang, b.area, b);
        } else if self.page == "settings" {
            let item = page.selected.descriptor();
            let saved = if item.scope == "client" {
                (page.controls.value(item.id) != item.id.control_default())
                    .then(|| "runtime".into())
            } else if item.id == ConfigFile {
                self.config.prefix(page)
            } else {
                self.preferences.as_ref().and_then(|prefs| {
                    prefs.setting_origin(item.key, &self.config.source, self.config.path.as_deref())
                })
            };
            let origin = saved
                .as_deref()
                .or_else(|| {
                    let key = item.tmux_option?;
                    self.config
                        .options
                        .origin(key, categories::default_value(key))
                })
                .unwrap_or("default");
            page.page(d.lang, origin, &[], b.area, b);
        }
        if (self.config.error || self.config.mouse_error) && !b.area.is_empty() {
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

#[cfg(test)]
mod tests;

fn preview(
    p: &vibe_settings::vibemux::Preferences,
    tier: vibe_tui_kit::UiTier,
) -> settings::Preview {
    let values = serde_json::to_value(p).unwrap_or_default();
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
        tier,
        mouse: values["mouse"].as_bool().unwrap_or(true),
        slim: values["slim"].as_bool().unwrap_or(true),
        broadcast: values["broadcast"].as_bool().unwrap_or(false),
        theme: match values["theme"].as_str() {
            Some("dark") => settings::Appearance::Dark,
            Some("light") => settings::Appearance::Light,
            _ => settings::Appearance::System,
        },
    }
}

#[cfg(test)]
mod filter_tests;

mod categories;
