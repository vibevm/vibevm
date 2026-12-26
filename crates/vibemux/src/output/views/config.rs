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
    pub(super) path: Option<PathBuf>,
    source: String,
    pub extra: super::options::Extra,
    pub options: super::options::Editor,
    pub error: bool,
    pub last_mouse: Option<bool>,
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
        self.load_path(d, path);
    }
    pub(super) fn load_path(&mut self, d: Display, path: Option<PathBuf>) {
        self.config.path = path.filter(|p| p.is_absolute());
        if let Some(p) = &self.config.path {
            match fs::read_to_string(p) {
                Ok(s) => self.config.source = s,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                Err(_) => self.config.error = true,
            }
        }
        let mut prefs =
            VibemuxSettings::load(&self.config.source, "", "", "").unwrap_or_else(|_| {
                self.config.error = true;
                VibemuxSettings::load("", "", "", "").unwrap()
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
                mouse: values["mouse"].as_bool().unwrap_or(true),
                slim: values["slim"].as_bool().unwrap_or(true),
                broadcast: values["broadcast"].as_bool().unwrap_or(false),
                theme: match values["theme"].as_str() {
                    Some("dark") => settings::Appearance::Dark,
                    Some("light") => settings::Appearance::Light,
                    _ => settings::Appearance::System,
                },
            },
            vibe_tui_kit::collision::Terminal {
                macos: cfg!(target_os = "macos"),
                konsole: detect_konsole(),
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
    fn save(&mut self, field: settings::Setting) -> Result<(), String> {
        let draft = self.draft();
        let prefs = self.preferences.as_mut().unwrap();
        use serde_json::json;
        match field {
            Mouse => prefs.set_local(&["mouse"], json!(draft.mouse))?,
            Slim => prefs.set_local(&["slim"], json!(draft.slim))?,
            Broadcast => prefs.set_local(&["broadcast"], json!(draft.broadcast))?,
            Theme => prefs.set_local(
                &["theme"],
                json!(match draft.theme {
                    settings::Appearance::System => "system",
                    settings::Appearance::Dark => "dark",
                    settings::Appearance::Light => "light",
                }),
            )?,
            _ => prefs.edit(|p| {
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
            })?,
        }
        self.persist_preferences()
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
    fn apply_setting(&mut self, intent: SettingsIntent) {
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
                if self.save(field).is_err() {
                    self.config.error = true;
                }
            }
        }
    }
    pub(super) fn settings_page(&mut self, d: Display, key: Option<KeyEvent>, b: &mut Buffer) {
        let quick = self.page == "quick";
        let page = self.settings.as_mut().unwrap();
        let options = [
            Leader, Ribbon, Dock, Motion, Theme, Mouse, Slim, Broadcast, Grids, Restore, All,
        ];
        let i = options.iter().position(|v| *v == page.selected).unwrap();
        if let Some(k) = key {
            if page.confirm_reset.is_some() || k.code == K::Delete {
                if let Some(intent) = page.reset_key(k) {
                    self.apply_setting(intent);
                }
            } else if k.kind == crate::input::KeyEventKind::Press && !page.receipt(k) {
                match k.code {
                    K::Down => page.selected = options[(i + 1) % options.len()],
                    K::Up => page.selected = options[(i + options.len() - 1) % options.len()],
                    K::Char('a') if quick => self.page = "settings",
                    K::Char('h') if quick => self.page = "search",
                    K::Enter | K::Right if page.selected == Restore => {
                        self.config.options.restore();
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

#[test]
fn konsole_indicators_are_independent() {
    assert!(is_konsole(true, None));
    assert!(is_konsole(false, Some("Konsole")));
    assert!(!is_konsole(false, Some("xterm")));
}

#[test]
fn settings_confirmation_routes_escape_and_persists_only_approval() {
    let (model, surfaces) = super::overlays::tests::sample();
    let model = model.snapshot();
    let d = Display {
        width: 120,
        height: 36,
        tier: vibe_tui_kit::UiTier::T3,
        lang: UiLang::En,
    };
    let p = wm::project(
        &model.windows[&WindowId(1)].intention,
        Size {
            cols: 120,
            rows: 36,
        },
        wm::ExclusiveZones::default(),
        1,
        wm::DEFAULT_MIN_TILE,
    );
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("settings.toml");
    let source = "vibemux.leader='f12'";
    fs::write(&path, source).unwrap();
    let mut views = Views::default();
    views.load_config(d);
    views.config.path = Some(path.clone());
    views.config.source = source.into();
    views.config.error = false;
    views.preferences = Some(VibemuxSettings::load(source, "", "", "").unwrap());
    views.settings.as_mut().unwrap().draft.leader = LeaderKey::F12;
    views.page = "settings";
    let mut key = |code| {
        views.paint(
            d,
            &model,
            ClientId(1),
            &surfaces,
            &mut Buffer::empty(Rect::new(0, 0, 120, 36)),
            Some(KeyEvent::from(code)),
            &mut Pending::default(),
            &p,
        );
        (
            views.page,
            views.draft().leader,
            views.settings.as_ref().unwrap().confirm_reset,
        )
    };
    for cancel in [K::Enter, K::Esc] {
        assert_eq!(key(K::Delete).2, Some(Leader));
        assert_eq!(key(cancel), ("settings", LeaderKey::F12, None));
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
    }
    key(K::Delete);
    key(K::Tab);
    assert_eq!(key(K::Enter), ("settings", LeaderKey::CtrlB, None));
    let saved = VibemuxSettings::load(&fs::read_to_string(path).unwrap(), "", "", "").unwrap();
    assert_eq!(
        saved.effective().leader,
        crate::services::settings::Leader::CtrlB
    );
}

#[test]
fn editor_save_delete_and_conflict() {
    use crate::input::KeyModifiers as Mods;
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("nested/settings.toml");
    let mut views = Views::default();
    views.config.path = Some(path.clone());
    views.page = "grids";
    let d = Display {
        width: 120,
        height: 36,
        tier: vibe_tui_kit::UiTier::T3,
        lang: UiLang::En,
    };
    let key = |views: &mut Views, code, mods| {
        views.grids(
            d,
            &mut Buffer::empty(Rect::new(0, 0, 120, 36)),
            Some(KeyEvent::new(code, mods)),
            &mut Pending::default(),
            "test",
        )
    };
    let saved = || {
        VibemuxSettings::load(&fs::read_to_string(&path).unwrap(), "", "", "")
            .unwrap()
            .effective()
            .grids
            .contains_key("new")
    };
    key(&mut views, K::Char('n'), Mods::NONE);
    key(&mut views, K::Char('s'), Mods::CONTROL);
    assert!(saved());
    key(&mut views, K::Delete, Mods::NONE);
    assert!(!saved());
    fs::write(&path, "# concurrent edit").unwrap();
    key(&mut views, K::Char('n'), Mods::NONE);
    key(&mut views, K::Char('s'), Mods::CONTROL);
    assert!(views.config.error);
    assert_eq!(fs::read_to_string(path).unwrap(), "# concurrent edit");
}
