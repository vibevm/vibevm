#![deny(unsafe_code)]
use super::*;
use serde::Deserialize;
use std::collections::BTreeMap;
#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct Extra {
    pub direct_keys: bool,
    pub tmux_shim: bool,
    pub launcher: LauncherOptions,
    pub restore: Restore,
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct LauncherOptions {
    pub show: String,
    pub kind_override: BTreeMap<String, String>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct Restore {
    pub allow_list: Vec<String>,
    pub program: Option<String>,
}
pub(crate) fn clock() -> String {
    let minutes = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        / 60;
    format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60)
}
const OPTIONS: &str = "mouse history-limit status status-position status-left status-right status-format[0] mode-keys synchronize-panes escape-time set-clipboard focus-events monitor-activity monitor-silence repeat-time focus-follows-mouse allow-passthrough base-index pane-border-status window-size default-size aggressive-resize extended-keys extended-keys-format remain-on-exit exit-empty exit-unattached automatic-rename switch-mode-match-style main-pane-width main-pane-height prefix";
const LOCAL: [&str; 5] = [
    "direct_keys",
    "tmux_shim",
    "launcher.show",
    "launcher.kind_override",
    "restore.allow_list",
];
#[derive(Default)]
pub(crate) struct Editor {
    values: BTreeMap<String, String>,
    index: usize,
    edit: Option<String>,
    error: String,
}
impl Editor {
    pub fn load(&mut self, text: &str) {
        if text.starts_with("Error:") {
            self.error = text.into();
            return;
        }
        self.values = text
            .lines()
            .filter_map(|line| line.split_once(' '))
            .map(|(k, v)| (k.into(), v.into()))
            .collect();
        self.error.clear();
    }
}
impl Views {
    pub(super) fn save_extra(&mut self, key: &str, text: &str) -> Result<(), String> {
        use serde_json::json;
        let value = match key {
            "direct_keys" | "tmux_shim" => json!(text.parse::<bool>().map_err(|_| "true / false")?),
            "launcher.show" if matches!(text, "terminal" | "all") => json!(text),
            "launcher.kind_override" => {
                let map = serde_json::from_str::<BTreeMap<String, String>>(text)
                    .map_err(|e| e.to_string())?;
                if map
                    .values()
                    .any(|v| !matches!(v.as_str(), "gui" | "tui" | "command"))
                {
                    return Err("gui / tui / command".into());
                }
                json!(map)
            }
            "restore.allow_list" => {
                json!(serde_json::from_str::<Vec<String>>(text).map_err(|e| e.to_string())?)
            }
            _ => return Err("terminal / all".into()),
        };
        let prefs = self.preferences.as_mut().ok_or("missing settings")?;
        prefs.set_local(&key.split('.').collect::<Vec<_>>(), value)?;
        let extra = serde_json::from_value(
            serde_json::to_value(prefs.effective()).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        self.persist_preferences()?;
        self.config.extra = extra;
        Ok(())
    }
    pub(super) fn option_page(
        &mut self,
        d: Display,
        code: Option<K>,
        b: &mut Buffer,
        out: &mut Pending,
    ) {
        let keys: Vec<_> = OPTIONS.split_whitespace().chain(LOCAL).collect();
        let e = &mut self.config.options;
        let extra = &self.config.extra;
        for (k, v) in LOCAL.into_iter().zip([
            extra.direct_keys.to_string(),
            extra.tmux_shim.to_string(),
            if extra.launcher.show == "all" {
                "all"
            } else {
                "terminal"
            }
            .into(),
            serde_json::json!(extra.launcher.kind_override).to_string(),
            serde_json::json!(extra.restore.allow_list).to_string(),
        ]) {
            e.values.insert(k.into(), v);
        }
        let key = keys[e.index];
        match (code, e.edit.as_mut()) {
            (Some(K::Esc), Some(_)) => e.edit = None,
            (Some(K::Esc), None) => {
                self.page = "settings";
                return;
            }
            (Some(K::Char(c)), Some(v)) if !c.is_control() => v.push(c),
            (Some(K::Backspace), Some(v)) => {
                v.pop();
            }
            (Some(K::Enter), Some(v)) => {
                let value = v.clone();
                if LOCAL.contains(&key) {
                    match self.save_extra(key, &value) {
                        Ok(()) => {
                            self.config.options.edit = None;
                            self.config.options.error.clear()
                        }
                        Err(msg) => self.config.options.error = msg,
                    }
                    return;
                }
                let script = format!("set-option -g {key} '{}'", value.replace('\'', "'\\''"));
                if !vibe_mux::bus::parser::parse(&script).is_ok_and(|inv| {
                    inv.commands.len() == 1 && inv.commands[0].args == [key, &value]
                }) {
                    e.error = "Invalid value".into()
                } else {
                    out.script = Some(script);
                    e.edit = None;
                }
            }
            (Some(K::Enter), None) => e.edit = Some(e.values.get(key).cloned().unwrap_or_default()),
            (Some(K::Delete), None) if !LOCAL.contains(&key) => {
                out.script = Some(format!("set-option -gu {key}"))
            }
            (Some(K::Down), None) => e.index = (e.index + 1) % keys.len(),
            (Some(K::Up), None) => e.index = (e.index + keys.len() - 1) % keys.len(),
            _ => (),
        }
        b.reset();
        if d.height < 3 || d.width == 0 {
            return;
        }
        let t = vibe_tui_kit::UiTokens::for_tier(d.tier);
        b.set_stringn(
            0,
            0,
            d.lang.tr("All tmux options", "Все параметры tmux"),
            d.width as usize,
            t.ribbon,
        );
        let count = d.height as usize - 2;
        for (i, k) in keys
            .iter()
            .enumerate()
            .skip(e.index / count * count)
            .take(count)
        {
            let sel = i == e.index;
            let value = e.values.get(*k).map_or("—", String::as_str);
            let v = if sel {
                e.edit.as_deref().unwrap_or(value)
            } else {
                value
            };
            b.set_stringn(
                0,
                (i % count + 1) as u16,
                format!("{k:28} {v}"),
                d.width as usize,
                if sel { t.key_tip } else { t.ribbon },
            );
        }
        let hint = if !e.error.is_empty() {
            &e.error
        } else if e.edit.is_some() {
            "Enter — save · Esc — cancel"
        } else {
            "↑↓ · Enter — edit · Del — reset · Esc"
        };
        b.set_stringn(0, d.height - 1, hint, d.width as usize, t.ribbon);
    }
    pub(crate) fn appearance(&self, b: &mut Buffer, d: Display) {
        use ratatui_core::style::Color;
        if d.tier != vibe_tui_kit::UiTier::T3 {
            return;
        }
        let (bg, fg) = match self.draft().theme {
            settings::Appearance::System => return,
            settings::Appearance::Dark => (Color::Black, Color::White),
            settings::Appearance::Light => (Color::White, Color::Black),
        };
        for cell in &mut b.content {
            if cell.bg == Color::Reset {
                cell.bg = bg;
                if cell.fg == Color::Reset {
                    cell.fg = fg;
                }
            }
        }
    }
}

impl Views {
    pub(crate) fn bar(
        &mut self,
        d: Display,
        m: &ModelSnapshot,
        sid: SessionId,
        id: ClientId,
        floating: bool,
    ) -> crate::compositor::LayerSurface {
        use crate::shell::desktop::slim_bar;
        let views = self;
        let mut bar = slim_bar::live(
            d,
            m,
            slim_bar::Context {
                session: sid,
                client: id,
                time: &clock(),
            },
            None,
            &mut views.pointer.layers,
        );
        if floating {
            crate::shell::desktop::floating::mode_chip(&mut bar.cells, d.tier, d.lang, true);
        }
        bar
    }
    pub(crate) fn needs_strip(size: wm::Size, intention: &wm::ArrangementIntention) -> bool {
        wm::SizeClass::from_outer(size) == wm::SizeClass::Tiny
            && intention
                .ids()
                .iter()
                .filter(|&&id| !intention.is_minimized(id))
                .count()
                > 1
    }
    pub(crate) fn direct(&self, bytes: &[u8]) -> Option<String> {
        if !self.config.extra.direct_keys {
            return None;
        }
        match bytes {
            b"\x1b[1;10D" => Some("previous-window".into()),
            b"\x1b[1;10C" => Some("next-window".into()),
            _ => None,
        }
    }
    pub(crate) fn route_bytes(
        &self,
        m: &ModelSnapshot,
        pane: PaneId,
        bytes: Vec<u8>,
        out: &mut Pending,
    ) {
        if self.draft().broadcast
            && let Ok(text) = std::str::from_utf8(&bytes)
        {
            let cmds: Vec<_> = m
                .panes
                .iter()
                .filter(|(id, p)| {
                    **id != pane
                        && p.window == m.panes[&pane].window
                        && p.exit_code.is_none()
                        && !p.minimized
                })
                .map(|(id, _)| format!("send-keys -l -t {id} -- {}", super::launch::quote(text)))
                .collect();
            if !cmds.is_empty()
                && cmds.iter().all(|cmd| {
                    vibe_mux::bus::parser::parse(cmd)
                        .is_ok_and(|v| v.commands.len() == 1 && v.commands[0].args == [text])
                })
            {
                out.script = Some(cmds.join(" ; "));
            }
        }
        out.bytes = bytes;
    }
    pub(crate) fn child_path(&mut self, out: &mut Pending) {
        if !self.config.extra.tmux_shim {
            return;
        }
        let Some(script) = out.script.as_mut() else {
            return;
        };
        let op = script.split_whitespace().next().unwrap_or_default();
        if !matches!(op, "split-window" | "new-window" | "new-session") {
            return;
        }
        let Some(root) = self.config.path.as_deref().and_then(|p| p.parent()) else {
            return;
        };
        match shim(root) {
            Ok(path) => script.insert_str(
                op.len(),
                &format!(" -e {}", super::launch::quote(&format!("PATH={path}"))),
            ),
            Err(_) => self.config.error = true,
        }
    }
}
fn shim(root: &std::path::Path) -> std::io::Result<String> {
    use std::{env, fs, io};
    let dir = root.join("vibemux-shim");
    vibe_mux::private(&dir)?;
    let exe = env::current_exe()?;
    let link = dir.join(if cfg!(windows) { "tmux.exe" } else { "tmux" });
    #[cfg(unix)]
    let result = std::os::unix::fs::symlink(&exe, &link);
    #[cfg(windows)]
    let result = fs::hard_link(&exe, &link);
    if let Err(e) = result
        && (e.kind() != io::ErrorKind::AlreadyExists || fs::canonicalize(&link)? != exe)
    {
        return Err(e);
    }
    let path = env::var_os("PATH").unwrap_or_default();
    env::join_paths(std::iter::once(dir).chain(env::split_paths(&path)))
        .map_err(io::Error::other)?
        .into_string()
        .map_err(|_| io::ErrorKind::InvalidData.into())
}

impl Views {
    // Only the explicit L1 restore target may be run, never pane titles, terminal
    // output, or a repository-supplied shell command. No arguments or expansion.
    pub(crate) fn fresh_session(&mut self) -> String {
        let restore = &self.config.extra.restore;
        let mut cmd = String::from("new-session");
        if let Some(program) = restore.program.as_deref()
            && !program.is_empty()
            && !program.starts_with('-')
            && program
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_-+".contains(&c))
            && restore.allow_list.iter().any(|allowed| allowed == program)
        {
            cmd.push(' ');
            cmd.push_str(program);
        }
        let mut pending = Pending {
            script: Some(cmd),
            ..Default::default()
        };
        self.child_path(&mut pending);
        pending.script.unwrap()
    }
}
