#![deny(unsafe_code)]
use super::{Id, Stage, pane::Display, settings::Settings};
use serde::Deserialize;
use vibe_agents::term::{Color as Ink, theme::Theme};
use vibe_settings::{agents::AgentSettings, loader::LayeredRaw};

#[derive(Clone, Deserialize, Default)]
#[serde(default)]
pub struct Options {
    pub scroll_on_user_input: bool,
    pub scroll_speed_fast: f64,
    pub scroll_speed_tui: usize,
    background_scrollback_limit: usize,
    background_idle_suspend: String,
    inline_images: bool,
    claude_code_theme_sync: bool,
    color_contrast: f64,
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
            scroll_speed_fast: 5.0,
            inline_images: true,
            distinct_light_theme: true,
            theme_dark: "Ghostty Default Style Dark".into(),
            theme_light: "Builtin Tango Light".into(),
            background_idle_suspend: "60000".into(),
            scroll_speed_tui: 1,
            background_scrollback_limit: 10000,
            ..Default::default()
        }
    }
}
impl Settings {
    // The grid derives its character budget from the same row limit on resize and reconfigure.
    pub fn terminal_screen(&self, cols: usize, rows: usize) -> vibe_agents::term::Terminal {
        vibe_agents::term::Terminal::new(cols, rows, self.history_capacity())
    }
    pub fn cycle_speed(&mut self, back: bool) {
        let speeds = [0.5, 1.0, 1.15, 2.0, 3.0];
        self.speed = if back {
            speeds
                .into_iter()
                .rev()
                .find(|v| *v < self.speed)
                .unwrap_or(3.0)
        } else {
            speeds.into_iter().find(|v| *v > self.speed).unwrap_or(0.5)
        };
    }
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
        if let Some(map) = terminal
            .get("custom_themes")
            .and_then(toml::Value::as_table)
        {
            let themes = map
                .iter()
                .filter_map(|(name, v)| {
                    let mut theme = v.as_table()?.clone();
                    theme.insert("name".into(), name.clone().into());
                    Some(toml::Value::Table(theme))
                })
                .collect();
            terminal["custom_themes"] = toml::Value::Array(themes);
        }
        self.terminal = terminal.try_into()?;
        let t = &mut self.terminal;
        if !explicit("terminal.inline_images") {
            t.inline_images = true;
        }
        if !explicit("terminal.distinct_light_theme") {
            t.distinct_light_theme = true;
        }
        if !explicit("terminal.color_contrast") {
            t.color_contrast = 0.0;
        }
        if !explicit("terminal.background_idle_suspend") {
            t.background_idle_suspend = "60000".into();
        }
        if let Some(shell) = settings.values.get("shell").and_then(toml::Value::as_str) {
            self.shell = shell.to_owned();
        }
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
    pub fn query_light(&self, _provider: Option<vibe_agents::Tier1Agent>, light: bool) -> bool {
        let t = &self.terminal;
        builtin(t.slot(light)).unwrap_or_else(|| {
            t.component(light, "background", 1)
                .map_or(light, |bg| luminance(bg) > 0.179)
        })
    }
    // Per-launch only: absence leaves the user configuration untouched.
    pub fn claude_theme_overlay(&self, light: bool) -> Option<serde_json::Value> {
        self.terminal.claude_code_theme_sync.then(
            || serde_json::json!({"theme":if self.query_light(None,light){"light"}else{"dark"}}),
        )
    }
}
use std::time::{Duration, Instant};
fn idle_delay(value: &str) -> Option<Duration> {
    match value {
        "off" | "false" => None,
        "default" => Some(Duration::from_secs(60)),
        _ => value
            .parse::<u32>()
            .ok()
            .filter(|n| (1..=2147483647).contains(n))
            .map(|n| Duration::from_millis(n.into())),
    }
}
impl Stage {
    // Only release cached local replicas. Rebinding reconstructs them from the daemon.
    pub fn trim_background(&mut self, visible: &[Id]) {
        self.trim_at(visible, Instant::now());
    }
    pub(super) fn trim_at(&mut self, visible: &[Id], now: Instant) {
        let options = &self.settings.terminal;
        let delay = idle_delay(&options.background_idle_suspend);
        for (id, s) in &mut self.sessions {
            if !s.hosted || s.ended || visible.contains(id) {
                s.idle_since = None;
                continue;
            }
            if s.running.is_some()
                || s.delivery_pending
                || !s.queue.is_empty()
                || s.terminal.is_none()
                || delay.is_none()
            {
                s.idle_since = None;
            } else if let Some(delay) = delay
                && now.saturating_duration_since(*s.idle_since.get_or_insert(now)) >= delay
            {
                s.terminal = None;
                s.idle_since = None;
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
fn builtin(name: &str) -> Option<bool> {
    match name {
        "light" | "Builtin Tango Light" => Some(true),
        "dark" | "Ghostty Default Style Dark" => Some(false),
        _ => None,
    }
}
impl Options {
    fn component(&self, light: bool, key: &str, i: usize) -> Option<[u8; 3]> {
        let name = self.slot(light);
        let slot = if light && self.distinct_light_theme {
            "light"
        } else {
            "dark"
        };
        self.color_overrides
            .get(slot)
            .and_then(|v| v.get(key))
            .and_then(rgb)
            .or_else(|| self.color_overrides.get(key).and_then(rgb))
            .or_else(|| builtin(name).map(|p| Theme::terminal_colors(p)[i]))
            .or_else(|| {
                self.custom_themes
                    .iter()
                    .find(|t| t.get("name").and_then(toml::Value::as_str) == Some(name))?
                    .get(key)
                    .and_then(rgb)
            })
    }
    fn floor(&self, background: [u8; 3]) -> f64 {
        match self.color_contrast {
            1.0 => 1.0,
            n if (1.1..=21.0).contains(&n) => n,
            _ if prefers_black(background) => 4.5,
            _ => 3.0,
        }
    }
}
fn luminance(rgb: [u8; 3]) -> f64 {
    let [r, g, b] = rgb.map(|c| {
        let v = f64::from(c) / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}
// Compare black and white against the actual background, including overrides.
fn prefers_black(bg: [u8; 3]) -> bool {
    let base = luminance(bg) + 0.05;
    base / 0.05 >= 1.05 / base
}
fn adjust(fg: [u8; 3], bg: [u8; 3], floor: f64) -> [u8; 3] {
    if floor == 1.0 {
        return fg;
    }
    let base = luminance(bg) + 0.05;
    let meets = |color| {
        let v = luminance(color) + 0.05;
        v.max(base) / v.min(base) >= floor
    };
    if meets(fg) {
        return fg;
    }
    let target = if prefers_black(bg) { 0.0 } else { 255.0 };
    if !meets([target as u8; 3]) {
        return [target as u8; 3];
    }
    let mix = |n: f64| fg.map(|v| (f64::from(v) * (1.0 - n) + target * n).round() as u8);
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..12 {
        let mid = (lo + hi) / 2.;
        if meets(mix(mid)) { hi = mid } else { lo = mid }
    }
    mix(hi)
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
        let light_theme = s.query_light(None, light);
        let [default_fg, default_bg] = Theme::terminal_colors(light_theme);
        let bg = o.component(light, "background", 1);
        let fg = Some(adjust(
            o.component(light, "foreground", 0).unwrap_or(default_fg),
            bg.unwrap_or(default_bg),
            o.floor(bg.unwrap_or(default_bg)),
        ));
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contrast_floors() {
        let options = Options::initial();
        assert_eq!(options.floor([0; 3]), 3.0);
        assert_eq!(options.floor([255; 3]), 4.5);
        for ratio in [1.1, 3.0, 4.5, 7.0, 9.7, 21.0] {
            let darkened = adjust([255; 3], [255; 3], ratio);
            assert!(1.05 / (luminance(darkened) + 0.05) >= ratio);
            let out = adjust([0; 3], [0; 3], ratio);
            assert!((luminance(out) + 0.05) / 0.05 >= ratio);
        }
        assert_eq!(adjust([128; 3], [128; 3], 21.0), [0; 3]);
        assert_eq!(luminance([0, 255, 0]), 0.7152);
        assert_eq!(adjust([1; 3], [0; 3], 1.0), [1; 3]);
        assert_eq!(adjust([255; 3], [0; 3], 4.5), [255; 3]);
    }
}

#[test]
fn terminal_scrollback_saved_rows_and_character_budget() {
    use crate::commands::workspace_tui::{agents_host::Preferences, prefs_effects_tests::World};
    World::run(|w| {
        let global = vibe_core::settings::settings_dir().unwrap();
        let output = b"x\r\n".repeat(50_010);
        for (rows, chars) in [(10_000, 2_097_152), (50_000, 6_000_000)] {
            w.set("scrollback", rows);
            let mut stage = Stage::default();
            Preferences::open_stage(&mut stage, &w.0, false, Some(&global), &w.0.join("state"))
                .unwrap();
            let mut screen = stage.settings.terminal_screen(32, 4);
            screen.feed(&output);
            assert_eq!(screen.grid().history.len(), rows);
            assert_eq!(screen.grid().backlog_char_cap(), chars);
        }
    });
}
