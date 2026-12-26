#![deny(unsafe_code)]
use super::*;
use crate::commands::{agents, prefs, tg_i18n::UiLang, workspace_tui::agents_browser::Preview};
use std::path::Path;
use vibe_agents::browser::session;

fn browser(root: &Path) -> toml::Table {
    let mut table = toml::Table::new();
    if let Ok(p) = prefs::load(root) {
        for layer in [p.raw.l1, p.raw.l2, p.raw.l3] {
            if let Some(values) = layer
                .get("agents")
                .and_then(|a| a.get("browser"))
                .and_then(toml::Value::as_table)
            {
                table.extend(values.clone());
            }
        }
    }
    table
}

pub(in super::super) fn click_mode(
    root: &Path,
    middle: bool,
    modified: bool,
    plain: usize,
) -> usize {
    if modified {
        return 1;
    }
    if !middle {
        return plain;
    }
    match browser(root)
        .get("terminal_url_middle_click")
        .and_then(toml::Value::as_str)
    {
        Some("actions") => 0,
        Some("none") => 2,
        _ => 1,
    }
}

// Hint labels are short key sequences. Reserve non-key labels for the two
// foreground viewer layouts while the link overlay owns keyboard focus.
const SPLIT: &str = "browser:split";
const TAB: &str = "browser:tab";
impl Hit {
    pub fn web(&self) -> bool {
        self.raw.starts_with("https://") || self.raw.starts_with("http://")
    }
    fn viewer_area(&self, mut area: Rect) -> Option<Rect> {
        match self.label.as_str() {
            SPLIT => {
                area.x += area.width / 2;
                area.width -= area.width / 2;
            }
            TAB => (),
            _ => return None,
        }
        Some(area)
    }
}
impl Stage {
    pub(super) fn route_browser(
        &mut self,
        target: &links::Target,
        hit: &Hit,
        modified: bool,
    ) -> bool {
        let links::Target::Browser(url) = target else {
            return false;
        };
        if !url.starts_with("http://") && !url.starts_with("https://") {
            return false;
        }
        let prefs = browser(&self.sessions[&hit.target.0].root);
        let on = |key: &str| prefs.get(key).and_then(toml::Value::as_bool) == Some(true);
        if on("link_routing") == (modified && on("link_routing_modifier_inverts")) {
            return false;
        }
        let background = on("link_routing_background");
        self.link_popup = false;
        self.link = None;
        if open_tab(&self.sessions[&hit.target.0].root, url, background).is_err() {
            self.status = if self.ru {
                "Не удалось открыть вкладку"
            } else {
                "Cannot open browser tab"
            }
            .into();
        } else if !background {
            let mut view = hit.clone();
            view.label =
                if prefs.get("link_placement").and_then(toml::Value::as_str) == Some("tab") {
                    TAB
                } else {
                    SPLIT
                }
                .into();
            self.link = Some(view);
        }
        true
    }
    pub(in crate::commands::workspace_tui) fn session_preview(&self, hit: &Hit) -> Option<Preview> {
        let root = self.sessions.get(&hit.target.0)?.root.canonicalize().ok()?;
        Some(Preview::for_session(
            agents::state_dir().ok()?,
            root.to_str()?,
        ))
    }
    pub(super) fn draw_browser(
        &self,
        hit: &Hit,
        b: &mut Buffer,
        area: Rect,
        theme: &Theme,
    ) -> bool {
        let Some(rect) = hit.viewer_area(area) else {
            return false;
        };
        let Some(mut preview) = self.session_preview(hit) else {
            return false;
        };
        preview.draw(
            b,
            theme,
            if self.ru { UiLang::Ru } else { UiLang::En },
            rect,
            false,
        );
        true
    }
    pub(in super::super) fn browser_key(&mut self, k: KeyEvent) -> bool {
        if !self
            .link
            .as_ref()
            .is_some_and(|h| matches!(h.label.as_str(), SPLIT | TAB))
        {
            return false;
        }
        let Some(mut preview) = self.link.as_ref().and_then(|hit| self.session_preview(hit)) else {
            self.link = None;
            return true;
        };
        if k.code == K::Esc {
            if !preview.escape() {
                self.link = None;
            }
        } else if k.kind == KeyEventKind::Press {
            match k.code {
                K::Backspace => {
                    preview.key("Backspace");
                }
                K::Char('r') if k.modifiers.contains(M::CONTROL) => {
                    preview.key("Ctrl+R");
                }
                _ => (),
            }
        }
        true
    }
}

fn open_tab(root: &Path, url: &str, background: bool) -> anyhow::Result<()> {
    // Use the viewer's canonical session key, not the terminal's transient cwd.
    let tree = root.canonicalize()?;
    let host =
        vibe_core::settings::settings_toml_path().ok_or_else(|| anyhow::anyhow!("missing host"))?;
    let tree = tree
        .to_str()
        .ok_or_else(|| anyhow::anyhow!("invalid workspace"))?;
    session::transaction_at(&agents::state_dir()?, &host, tree, |_, s| {
        let previous = s.tabs.current();
        let id = s.tabs.open(url, None, 0).ok()??;
        s.pages.entry(id).or_default();
        if background && let Some(old) = previous {
            s.tabs.switch(old).ok()?;
        }
        Some(())
    })?
    .ok_or_else(|| anyhow::anyhow!("cannot open tab"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::{AgentModeArg, PrefsArgs, PrefsSetArgs, PrefsSubcommand};
    use std::{env, process::Command};
    fn save(key: &str, value: &str) {
        let ctx = crate::output::Context::from_flags(true, false, None, false, AgentModeArg::Cli);
        prefs::run(
            &ctx,
            PrefsArgs {
                command: Some(PrefsSubcommand::Set(PrefsSetArgs {
                    key: format!("agents.browser.{key}"),
                    value: value.into(),
                    layer: None,
                    path: "worktree".into(),
                })),
            },
            true,
        )
        .unwrap();
    }
    #[test]
    fn saved_click_routes() {
        if env::var_os("LINK_TEST_CHILD").is_none() {
            let tmp = tempfile::tempdir().unwrap();
            let name = std::thread::current().name().unwrap().to_owned();
            let out = Command::new(env::current_exe().unwrap())
                .args(["--exact", &name, "--nocapture"])
                .current_dir(tmp.path())
                .env("LINK_TEST_CHILD", "1")
                .env("HOME", tmp.path())
                .env("USERPROFILE", tmp.path())
                .env("VIBE_SETTINGS", tmp.path().join("settings"))
                .env("VIBE_AGENTS_STATE_DIR", tmp.path().join("state"))
                .env_remove("VIBE_AGENT_SESSION")
                .env_remove("VIBE_AGENT_TOKEN")
                .env_remove("VIBE_BOT_ID")
                .output()
                .unwrap();
            assert!(
                out.status.success() && String::from_utf8_lossy(&out.stdout).contains("1 passed"),
                "{out:?}"
            );
            return;
        }
        let root = env::current_dir()
            .unwrap()
            .canonicalize()
            .unwrap()
            .join("worktree");
        std::fs::create_dir_all(&root).unwrap();
        // SET-BROWSER-TERMINAL-URL-MIDDLE-CLICK
        for (value, mode) in [("actions", 0), ("none", 2), ("open", 1)] {
            save("terminal_url_middle_click", value);
            assert_eq!(click_mode(&root, true, false, 0), mode);
            assert_eq!(click_mode(&root, false, true, 0), 1);
            assert_eq!(click_mode(&root, false, false, 2), 2);
        }
        let mut st = Stage::default();
        let id = Id::Agent(vibe_agents::sets::HostQualifiedId {
            host: "local".into(),
            id: "sample".into(),
        });
        st.order.push(id.clone());
        st.sessions.insert(
            id.clone(),
            Session {
                root: root.clone(),
                ..Default::default()
            },
        );
        let hit = Hit {
            target: st.target(&id),
            raw: "https://example.org/".into(),
            slot: 0,
            x: 0,
            y: 0,
            label: String::new(),
            picked: false,
        };
        let read = || {
            session::read(&agents::state_dir().unwrap(), root.to_str().unwrap())
                .unwrap()
                .tabs
        };
        let open = |st: &mut Stage, modified| st.open_modified(hit.clone(), false, modified);
        // SET-BROWSER-LINK-ROUTING
        save("link_routing", "false");
        open(&mut st, false);
        assert!(matches!(
            st.requests.pop_front(),
            Some(Request::Navigate(links::Target::Browser(_)))
        ));
        save("link_routing", "true");
        open(&mut st, false);
        assert_eq!(read().list().count(), 1);
        // SET-BROWSER-LINK-PLACEMENT
        let area = Rect::new(0, 0, 100, 24);
        for (value, width) in [("tab", 100), ("split", 50)] {
            save("link_placement", value);
            open(&mut st, false);
            assert_eq!(
                st.link.as_ref().unwrap().viewer_area(area).unwrap().width,
                width
            );
        }
        // SET-BROWSER-LINK-ROUTING-BACKGROUND
        for background in [true, false] {
            let old = read().current();
            let count = read().list().count();
            save("link_routing_background", &background.to_string());
            open(&mut st, false);
            assert_eq!(read().list().count(), count + 1);
            assert_eq!(read().current() == old, background);
            assert_eq!(st.link.is_none(), background);
        }
        // SET-BROWSER-LINK-ROUTING-MODIFIER-INVERTS
        for invert in [false, true] {
            save("link_routing_modifier_inverts", &invert.to_string());
            let count = read().list().count();
            open(&mut st, true);
            assert_eq!(st.requests.pop_front().is_some(), invert);
            assert_eq!(read().list().count(), count + usize::from(!invert));
        }
    }
}
