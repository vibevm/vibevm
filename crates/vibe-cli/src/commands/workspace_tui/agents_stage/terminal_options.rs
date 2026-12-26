#![deny(unsafe_code)]
use super::{Id, Stage, pane::Display, settings::Settings};
use serde::Deserialize;
use vibe_agents::term::{Color as Ink, theme::Theme};
use vibe_settings::{agents::AgentSettings, loader::LayeredRaw};

#[derive(Clone, Deserialize, Default)]
#[serde(default)]
pub struct Options {
    pub scroll_on_user_input: bool,
    pub scroll_speed_fast: usize,
    pub scroll_speed_tui: usize,
    background_scrollback_limit: usize,
    background_idle_suspend: String,
    inline_images: bool,
    claude_code_theme_sync: bool,
    color_contrast: u8,
    theme_dark: String,
    theme_light: String,
    distinct_light_theme: bool,
    custom_themes: Vec<toml::Table>,
    color_overrides: toml::Table,
    #[serde(skip)]
    arguments: Option<Vec<String>>,
}
impl Options {
    fn slot(&self, light: bool) -> &str {
        if light && self.distinct_light_theme {
            &self.theme_light
        } else {
            &self.theme_dark
        }
    }
    pub fn initial() -> Self {
        Self {
            scroll_on_user_input: true,
            scroll_speed_fast: 5,
            scroll_speed_tui: 1,
            background_scrollback_limit: 10000,
            ..Default::default()
        }
    }
}
impl Settings {
    pub fn load_terminal(
        &mut self,
        raw: &LayeredRaw,
        settings: &AgentSettings,
    ) -> anyhow::Result<()> {
        let explicit = |path: &str| {
            [&raw.l1, &raw.l2, &raw.l3].into_iter().any(|layer| {
                path.split('.')
                    .fold(layer.get("agents"), |v, k| v?.get(k))
                    .is_some()
            })
        };
        let p = &settings.preferences;
        let mut terminal = settings.values["terminal"].clone();
        for key in ["scroll_speed_fast", "color_contrast"] {
            if let Some(n) = terminal.get(key).and_then(toml::Value::as_float) {
                terminal[key] = toml::Value::Integer(n.round() as i64);
            }
        }
        self.terminal = terminal.try_into()?;
        self.history = settings.values["terminal"]["per_workspace_history"]
            .as_bool()
            .unwrap_or(true);
        self.args = Settings::default().args;
        if explicit("shell_args") {
            self.args = p.shell_args.join("\n");
            self.terminal.arguments = Some(p.shell_args.clone());
        }
        self.separators = p.word_separators.clone();
        self.windows = p.terminal.windows_shell.clone();
        self.powershell = p.terminal.windows_powershell_version.clone();
        Ok(())
    }
    pub fn shell_arguments(&self) -> Vec<&str> {
        if let Some(args) = &self.terminal.arguments
            && args.join("\n") == self.args
        {
            return args.iter().map(String::as_str).collect();
        }
        self.args.lines().collect()
    }
    pub fn clipboard_payload<'a>(&self, reply: &'a serde_json::Value) -> Option<&'a str> {
        reply["text"]
            .as_str()
            .filter(|_| self.policy != 2 && reply["blocked"] != true && reply["denied"] != true)
    }
    pub fn query_light(&self, provider: Option<vibe_agents::Tier1Agent>, light: bool) -> bool {
        if matches!(provider, Some(vibe_agents::Tier1Agent::Claude))
            && self.terminal.claude_code_theme_sync
        {
            return light;
        }
        match self.terminal.slot(light) {
            "light" => true,
            "dark" => false,
            _ => light,
        }
    }
}
impl Stage {
    // Only release cached local replicas. Rebinding reconstructs them from the daemon.
    pub fn trim_background(&mut self, visible: &[Id]) {
        let options = &self.settings.terminal;
        for (id, s) in &mut self.sessions {
            if !s.hosted || s.ended || visible.contains(id) {
                continue;
            }
            if options.background_idle_suspend == "0"
                && s.running.is_none()
                && !s.delivery_pending
                && s.queue.is_empty()
            {
                s.terminal = None;
                continue;
            }
            let limit = options.background_scrollback_limit;
            if let Some(t) = &s.terminal
                && let Ok(mut t) = t.try_lock()
                && t.grid().history.len() > limit
            {
                let rows = t.recent_history(256 * 1024);
                t.restore_history(rows, limit);
                s.display.scroll = s.display.scroll.min(t.grid().history.len());
            }
        }
    }
}
use crate::commands::tree::tui::{
    snapshot::terminal_ink,
    theme::{Rgb, Role, Tier, project_color},
};
use ratatui_core::style::Color;
#[derive(Default)]
pub struct Palette {
    foreground: Option<Color>,
    background: Option<Color>,
}
fn rgb(v: &toml::Value) -> Option<[u8; 3]> {
    let hex = v.as_str()?.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(hex, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}
impl Display {
    pub fn configure_terminal(
        &mut self,
        s: &Settings,
        light: bool,
        tier: Tier,
        image: Option<(u16, i32, u32, u32)>,
    ) {
        let o = &s.terminal;
        self.images = image.filter(|_| o.inline_images).into_iter().collect();
        let name = o.slot(light);
        let builtin = match name {
            "light" => Some(Theme::terminal_colors(true)),
            "dark" => Some(Theme::terminal_colors(false)),
            _ => None,
        };
        let custom = o
            .custom_themes
            .iter()
            .find(|t| t.get("name").and_then(toml::Value::as_str) == Some(name))
            .filter(|_| !matches!(name, "" | "terminal-default" | "light" | "dark"));
        let component = |key: &str, i: usize| {
            o.color_overrides
                .get(key)
                .and_then(rgb)
                .or_else(|| rgb(custom?.get(key)?))
                .or_else(|| builtin.map(|colors| colors[i]))
        };
        let mut fg = component("foreground", 0);
        let bg = component("background", 1);
        if o.color_contrast != 0 {
            let [default_fg, default_bg] = Theme::terminal_colors(light);
            let [r, g, b] = bg.unwrap_or(default_bg);
            let target = if 299 * r as u32 + 587 * g as u32 + 114 * b as u32 > 127500 {
                0
            } else {
                255
            };
            let n = u16::from(o.color_contrast);
            fg = Some(
                fg.unwrap_or(default_fg)
                    .map(|c| ((u16::from(c) * (100 - n) + target * n) / 100) as u8),
            );
        }
        let project = |[r, g, b]: [u8; 3], role| project_color(Rgb(r, g, b), role, tier, light);
        self.palette = Palette {
            foreground: fg.map(|v| project(v, Role::Text)),
            background: bg.map(|v| project(v, Role::Base)),
        };
    }
}
impl Palette {
    pub fn colors(&self, fg: Ink, bg: Ink, bright: bool) -> (Color, Color) {
        let map = |ink, bright, override_color: Option<Color>| {
            override_color
                .filter(|_| ink == Ink::Default)
                .unwrap_or_else(|| terminal_ink(ink, bright))
        };
        (
            map(fg, bright, self.foreground),
            map(bg, false, self.background),
        )
    }
}
