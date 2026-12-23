#![deny(unsafe_code)]
//! Persist only navigational identities; localized labels come from current providers.
use super::{
    Screen, WorkspaceApp,
    search_everywhere::Target,
    tui_store::{TuiStoreLayout, safe_alias},
};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct ShellState {
    schema: u32,
    last_screen: Option<Screen>,
    recent: Vec<Target>,
}

fn coord(v: &str) -> bool {
    let (name, version) = v
        .rsplit_once('@')
        .map_or((v, None), |(n, ver)| (n, Some(ver)));
    name.split_once('/')
        .is_some_and(|(g, n)| safe_alias(g) && safe_alias(n))
        && version.is_none_or(safe_alias)
}
fn permitted(t: &Target) -> bool {
    match t {
        Target::Repo { repo, scope } => {
            safe_alias(repo) && matches!(scope.as_str(), "project" | "global" | "user" | "embedded")
        }
        Target::Package {
            repo,
            scope,
            coordinate,
        } => {
            safe_alias(repo)
                && matches!(scope.as_str(), "project" | "global" | "user" | "embedded")
                && coord(coordinate)
        }
        Target::Torrent { info_hash } => {
            vibe_registry::spot::torrent::config::validate_info_hash(info_hash).is_ok()
        }
        Target::Tree(node) => coord(node), // Positional spec ids are not stable across projects.
        Target::Setting { page, key } => {
            page.starts_with("vibe.prefs.")
                && safe_alias(page)
                && key
                    .as_deref()
                    .is_none_or(|k| k.starts_with("vibe.") && safe_alias(k))
        }
        Target::Telegram { repo, account } => {
            account.as_deref().is_none_or(safe_alias) && repo.as_deref().is_none_or(safe_alias)
        }
        // Area names and local paths can contain private information; keep these session-only.
        Target::Contrib { .. } | Target::Dir { .. } | Target::Worktree { .. } => false,
        Target::Agent(_) => false,
        Target::Action(_) => true,
    }
}
fn recent(input: &[Target]) -> Vec<Target> {
    let mut out = Vec::new();
    for t in input.iter().filter(|t| permitted(t)) {
        if !out.contains(t) {
            out.push(t.clone());
            if out.len() == 8 {
                break;
            }
        }
    }
    out
}
impl WorkspaceApp {
    pub(super) fn restore_ui(&mut self, layout: &TuiStoreLayout) {
        let shell: ShellState = layout.read_toml(&layout.shell_file());
        if shell.schema == 1 {
            self.omni.search.recents = recent(&shell.recent);
            self.last_screen = shell.last_screen;
        }
        // Explicit commands (`tg`, `repo`, `tree`, `prefs ui`) retain their entry screen.
        // Only resume a child of the requested tab. Never override an unrelated launch.
        if self.active == Screen::Worktrees && self.last_screen == Some(Screen::Branches) {
            self.navigate(Screen::Branches, super::NavIntent::Plain);
        }
        self.repos.restore_ui(layout);
        self.tg.restore_ui(layout);
        self.repos.restore_packs(layout);
    }
    pub(super) fn save_ui(&mut self, layout: &TuiStoreLayout) {
        let state = ShellState {
            schema: 1,
            last_screen: Some(self.active),
            recent: recent(&self.omni.search.recents),
        };
        let _ = layout.write_toml(&layout.shell_file(), &state);
        let _ = self.repos.save_ui(layout);
        let _ = self.tg.save_ui(layout);
        let _ = self.repos.save_packs(layout);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::workspace_tui::search_everywhere::Action;
    #[test]
    fn history_only_keeps_bounded_safe_target_identities() {
        let mut input = vec![
            Target::Repo {
                repo: "token=SECRET".into(),
                scope: "global".into(),
            },
            Target::Telegram {
                account: Some("+12025550144".into()),
                repo: None,
            },
            Target::Tree("in-place:0".into()),
        ];
        input.extend(
            [
                Action::Publish,
                Action::Add,
                Action::Add,
                Action::Login,
                Action::Gc,
                Action::Sync,
                Action::Refresh,
                Action::Palette,
                Action::Mode,
                Action::Create,
            ]
            .map(Target::Action),
        );
        let value = recent(&input);
        assert_eq!(value.len(), 8);
        assert_eq!(value[0], Target::Action(Action::Publish));
        let root = tempfile::tempdir().unwrap();
        let layout = TuiStoreLayout::from_settings_dir(root.path());
        layout
            .write_toml(
                &layout.shell_file(),
                &ShellState {
                    schema: 1,
                    last_screen: Some(Screen::Network),
                    recent: value.clone(),
                },
            )
            .unwrap();
        let stored: ShellState = layout.read_toml(&layout.shell_file());
        assert_eq!(value, stored.recent);
        assert_eq!(stored.last_screen, Some(Screen::Network));
        let raw = std::fs::read_to_string(layout.shell_file()).unwrap();
        assert!(!raw.contains("SECRET") && !raw.contains("1202555"));
    }
}
