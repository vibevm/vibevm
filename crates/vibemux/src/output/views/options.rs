#![deny(unsafe_code)]
use super::*;
use serde::Deserialize;
use std::collections::BTreeMap;
#[derive(Deserialize)]
#[serde(default)]
pub(crate) struct Extra {
    pub direct_keys: bool,
    pub tmux_shim: bool,
    pub theme: String,
    #[serde(skip)]
    pub launch_filter: String,
    #[serde(skip)]
    pub kinds: BTreeMap<String, String>,
    pub restore: Restore,
}
impl Default for Extra {
    fn default() -> Self {
        Self {
            direct_keys: false,
            tmux_shim: true,
            theme: "system".into(),
            launch_filter: "terminal".into(),
            kinds: Default::default(),
            restore: Default::default(),
        }
    }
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
mod catalog;
mod editor;
pub(crate) use editor::Editor;
impl Views {
    pub(crate) fn appearance(&self, b: &mut Buffer, d: Display) {
        if self.page == "confirm-close" && d.height >= 2 {
            let process = if self.config.process.is_empty() {
                "sh"
            } else {
                &self.config.process
            };
            let text = format!(
                "{} {process}?",
                d.lang
                    .tr("Close window running", "Закрыть окно с процессом")
            );
            let hint = d.lang.tr(
                "Enter — close · Esc — cancel",
                "Enter — закрыть · Esc — отмена",
            );
            let width = (text.chars().count().max(hint.chars().count()) + 4).min(d.width as usize);
            let x = (d.width - width as u16) / 2;
            let style = vibe_tui_kit::UiTokens::for_tier(d.tier).ribbon;
            for (i, line) in [text.as_str(), hint].into_iter().enumerate() {
                b.set_stringn(
                    x,
                    d.height / 2 - 1 + i as u16,
                    format!("{line:^width$}"),
                    width,
                    style,
                );
            }
        }
        use ratatui_core::style::Color;
        if d.tier != vibe_tui_kit::UiTier::T3 {
            return;
        }
        use vibe_tui_kit::theme::{light_palette as light, palette::*};
        let (bg, fg) = match self.draft().theme {
            settings::Appearance::System => return,
            settings::Appearance::Dark => (Color::Black, Color::White),
            settings::Appearance::Light => (light::BG, light::TXT),
        };
        // Any non-token chrome paint is a blend; project it onto the light ramp.
        let map = |color| match color {
            BG => light::BG,
            PANEL => light::PANEL,
            CARD => light::CARD,
            BAR => light::BAR,
            CARD2 => light::CARD2,
            SEL => light::SEL,
            TXT => light::TXT,
            DIM => light::DIM,
            FAINT => light::FAINT,
            ACC => light::ACC,
            ACCD => light::ACCD,
            TEAL => light::TEAL,
            AMBER => light::AMBER,
            RED => light::RED,
            BLUE => light::BLUE,
            GREEN => light::GREEN,
            PINK => light::PINK,
            ORANGE => light::ORANGE,
            Color::Reset => Color::Reset,
            _ => light::DIM,
        };
        for cell in &mut b.content {
            if bg == light::BG {
                cell.bg = match cell.bg {
                    BG
                    | PANEL
                    | CARD
                    | BAR
                    | CARD2
                    | SEL
                    | ACC
                    | ACCD
                    | TEAL
                    | AMBER
                    | RED
                    | BLUE
                    | GREEN
                    | PINK
                    | ORANGE
                    | Color::Reset => map(cell.bg),
                    _ => light::CARD,
                };
                cell.fg = if matches!(cell.bg, light::SEL | light::ACC) {
                    light::TXT
                } else {
                    map(cell.fg)
                };
            }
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
    pub(crate) fn status(
        &mut self,
        d: Display,
        m: &ModelSnapshot,
        id: ClientId,
        frame: &mut crate::shell::host::ShellFrame,
    ) {
        use crate::shell::desktop::slim_bar;
        if let Some(page) = self.settings.as_mut() {
            let opts = &m.sessions[&m.clients[&id].session].options;
            page.repeat_ms = opts.number("repeat-time");
            let mouse = opts.value("mouse") == "on";
            let previous = self.config.last_mouse.replace(mouse);
            if self.config.pending_mouse.is_none()
                && (previous.is_some_and(|old| old != mouse)
                    || (previous.is_none()
                        && self
                            .preferences
                            .as_ref()
                            .is_none_or(|p| !p.has_local("mouse"))))
            {
                page.draft.mouse = mouse;
                // A server-side set-option can update L1 between UI edits.
                self.config
                    .refresh_mouse_source(&mut self.preferences, mouse);
            }
            if self.page == "options" {
                self.config.options.seed(opts);
            }
        }
        if !self.draft().slim {
            return;
        }
        let sid = m.clients[&id].session;
        let session = &m.sessions[&sid];
        let wid = session.active_window.unwrap();
        if self.page != "confirm-close"
            && self
                .settings
                .as_ref()
                .is_some_and(|s| s.controls.value(settings::Setting::ConfirmClose) == "on")
        {
            let pane = &m.panes[&m.windows[&wid].active_pane];
            self.config.process = pane
                .pid
                .and_then(|pid| std::fs::read_to_string(format!("/proc/{pid}/comm")).ok())
                .or_else(|| std::env::var("SHELL").ok())
                .unwrap_or_else(|| "sh".into())
                .trim()
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or("sh")
                .chars()
                .filter(|c| !c.is_control())
                .collect();
        }
        let ctx = vibe_mux::bus::formats::FormatContext::from_snapshot(
            m,
            sid,
            wid,
            m.windows[&wid].active_pane,
            Some(id),
        );
        let rows = session.options.status_rows(d.height, &ctx);
        if rows.is_empty() || d.width == 0 {
            return;
        }
        // The unformatted single row is the native shell header (including
        // the size-owner banner). Formatted rows use terminal coordinates.
        let native = rows.len() == 1 && rows[0].1.is_empty();
        for (i, (y, text)) in rows.into_iter().enumerate() {
            let mut bar = if i == 0 && text.is_empty() {
                let mut bar = slim_bar::live(
                    d,
                    m,
                    slim_bar::Context {
                        session: sid,
                        client: id,
                        time: &clock(),
                    },
                    None,
                    &mut self.pointer.layers,
                );
                if m.panes
                    .values()
                    .any(|p| p.window == wid && p.floating && !p.minimized)
                {
                    crate::shell::desktop::floating::mode_chip(
                        &mut bar.cells,
                        d.tier,
                        d.lang,
                        true,
                    );
                }
                if native {
                    frame.zones = bar.exclusive_zone;
                    frame.layers.push(bar);
                    return;
                }
                for (r, _) in &mut self.pointer.layers {
                    r.y = y;
                }
                bar.rect.height = 1;
                bar.cells.resize(Rect::new(0, 0, d.width, 1));
                bar
            } else {
                slim_bar::notice(d, &text)
            };
            bar.rect.y = y;
            bar.exclusive_zone = Default::default();
            if session.options.value("status-position") == "top" {
                frame.zones.top += 1;
            } else {
                frame.zones.bottom += 1;
            }
            frame.layers.push(bar);
        }
    }
    pub(crate) fn hover_focus(
        &self,
        (_, x, y): (u8, u16, u16),
        p: &FrameProjection,
        pane: PaneId,
        out: &mut Pending,
    ) {
        if self.modal()
            || !self.draft().mouse
            || self
                .pointer
                .layers
                .iter()
                .any(|(r, _)| Rect::new(r.x, r.y, r.width, r.height).contains((x, y).into()))
        {
            return;
        }
        let hit = p
            .tiles
            .iter()
            .filter(|t| {
                let r = t.rect();
                Rect::new(r.x, r.y, r.width, r.height).contains((x, y).into())
            })
            .map(|t| match *t {
                wm::ProjectedTile::Window { id, floating, .. } => (floating, PaneId(id)),
                wm::ProjectedTile::Stack { active, .. } => (false, PaneId(active)),
            })
            .max_by_key(|t| t.0);
        if let Some((_, target)) = hit
            && target != pane
        {
            out.script = Some(format!("select-pane -t {target}"));
        }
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
    pub(crate) fn take_size(&self, out: &mut Pending) {
        if !self.modal()
            && self
                .settings
                .as_ref()
                .is_some_and(|s| s.controls.value(settings::Setting::HandOver) == "off")
        {
            // Explicit take bypasses only the latest-owner idle timeout.
            out.script = Some(match out.script.take() {
                Some(cmd) => format!("refresh-client ; {cmd}"),
                None => "refresh-client".into(),
            });
        }
    }
    pub(crate) fn child_path(&mut self, out: &mut Pending) {
        if out.script.is_none()
            && let Some(mouse) = self.config.pending_mouse.take()
        {
            out.script = Some(mouse.into());
            return;
        }
        if let Some(page) = &self.settings
            && let Some(script) = out.script.as_mut()
        {
            use settings::Setting::*;
            let op = script.split_whitespace().next().unwrap_or_default();
            if matches!(op, "kill-pane" | "kill-window")
                && page.controls.value(ConfirmClose) == "on"
            {
                if !std::mem::take(&mut self.config.confirmed) {
                    self.config.close_request = out.script.take();
                    self.page = "confirm-close";
                    return;
                }
            } else if op == "new-window" && page.controls.value(DesktopMode) == "floating" {
                script.push_str(" ; toggle-floating");
            } else if op == "new-window"
                && page.controls.value(DesktopMode) == "grid"
                && let Some(prefs) = &self.preferences
            {
                let gallery = grids::Gallery::load(prefs);
                if let Some(spec) = gallery
                    .grids
                    .iter()
                    .find(|g| g.spec.id == page.controls.value(DefaultGrid))
                    .and_then(|g| g.spec.to_vmx1())
                {
                    script.push_str(&format!(" ; select-layout {}", super::launch::quote(&spec)));
                }
            }
        }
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
    // Explicit L1 takes precedence over allow-listed snapshot programs.
    // Never use pane titles, terminal output, arguments or expansion.
    pub(crate) fn fresh_session(&mut self) -> String {
        // Only a bare executable from a saved user session can be auto-restored.
        #[derive(Deserialize)]
        struct Snapshot {
            program: String,
        }
        let saved = self
            .config
            .path
            .as_deref()
            .and_then(|p| p.parent())
            .and_then(|dir| std::fs::read(dir.join("vibemux/session.json")).ok())
            .and_then(|bytes| serde_json::from_slice::<Snapshot>(&bytes).ok())
            .map(|s| s.program);
        self.restore_session(saved.as_deref())
    }
    pub(super) fn restore_session(&mut self, saved: Option<&str>) -> String {
        let restore = &self.config.extra.restore;
        let mut cmd = String::from("new-session");
        let saved = saved.filter(|s| restore.allow_list.iter().any(|v| v == s));
        if let Some(program) = restore
            .program
            .as_deref()
            .filter(|s| !s.is_empty())
            .or(saved)
            && !program.is_empty()
            && !program.starts_with('-')
            && program
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_-+".contains(&c))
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
