//! Off-thread inventory and selected-path memory for the worktree list.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::{
    dir_prober::{Listing, ProbeOwner, Update},
    screens::normalize_command_char,
    *,
};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::HashMap;
#[derive(Default)]
pub(super) struct Worktrees {
    pub paths: Vec<PathBuf>,
    common: Option<PathBuf>,
    launch_path: Option<PathBuf>,
    focus: Option<(PathBuf, PathBuf)>,
    selected: usize,
    remember: HashMap<PathBuf, PathBuf>,
    generation: u64,
    error: Option<String>,
}
impl WorkspaceApp {
    pub(super) fn refresh_worktrees(&mut self, focus: Option<(PathBuf, PathBuf)>) -> bool {
        let w = &mut self.worktrees;
        let generation = w.generation + 1;
        let root = focus
            .as_ref()
            .map_or_else(|| self.root.clone(), |(_, p)| p.clone());
        if !self.prober.submit(
            ProbeOwner::Inventory,
            generation,
            Listing::Worktrees(root.clone()),
        ) {
            return false;
        }
        if let (Some(common), Some(path)) = (&w.common, w.paths.get(w.selected)) {
            w.remember.insert(common.clone(), path.clone());
        }
        w.generation = generation;
        w.launch_path = Some(root);
        w.focus = focus;
        w.paths.clear();
        w.common = None;
        w.selected = 0;
        w.error = None;
        true
    }
    pub(super) fn probe_tick(&mut self) -> bool {
        let w = &mut self.worktrees;
        if self.active == Screen::Files {
            self.files.visible_probe_requests(&mut self.prober);
        }
        let changed = self.files.tick();
        changed
            | self.prober.drain(&mut self.dir_cache, |pane, event| {
                if pane != ProbeOwner::Inventory {
                    self.files.apply_probe_updates(pane, event);
                    return;
                }
                match event {
                    Update::WorktreeInventory(inventory) => {
                        let common = Some(inventory.common_dir);
                        let paths: Vec<_> =
                            inventory.rows.into_iter().map(|row| row.path).collect();
                        w.error = inventory.family_error;
                        let wanted = w
                            .focus
                            .take()
                            .filter(|(c, _)| common.as_ref() == Some(c))
                            .map(|(_, p)| p)
                            .or_else(|| common.as_ref().and_then(|c| w.remember.get(c).cloned()))
                            .or_else(|| w.launch_path.take());
                        w.selected = wanted
                            .and_then(|p| paths.iter().position(|v| *v == p))
                            .unwrap_or(0);
                        w.paths = paths;
                        w.common = common
                    }
                    Update::Error(e) => w.error = Some(e),
                    _ => {}
                }
            })
    }
    pub(super) fn draw_worktrees(&mut self, area: Rect, buf: &mut Buffer) {
        if area.is_empty() {
            return;
        }
        let w = &self.worktrees;
        let theme = &self.theme;
        let g = theme.glyphs();
        if w.paths.is_empty() {
            buf.set_stringn(
                area.x,
                area.y,
                w.error.as_deref().unwrap_or(
                    self.lang
                        .tr("No worktrees loaded", "Рабочие деревья не загружены"),
                ),
                area.width as usize,
                theme.dim(),
            );
            return;
        }
        let mut area = area;
        if let Some(message) = &w.error {
            buf.set_stringn(area.x, area.y, message, area.width as usize, theme.dim());
            area.y += 1;
            area.height -= 1;
        }
        let start = (w.selected + 1).saturating_sub(area.height as usize);
        for (i, path) in w
            .paths
            .iter()
            .enumerate()
            .skip(start)
            .take(area.height as usize)
        {
            let meta = self.dir_cache.get(path);
            let mut text = format!(
                "{} {}",
                if i == w.selected { ">" } else { " " },
                repos::safe_text(&path.display().to_string())
            );
            let mut style = theme.text();
            if let Some(row) = meta {
                style = theme.worktree_accent(
                    row.rainbow_slot.unwrap_or(0),
                    u8::from(row.parent_family_id.is_some()),
                    &self.color_policy,
                );
                if let Some(branch) = &row.worktree_branch {
                    text.push_str(&format!(" {} {}", g.wt_branch, repos::safe_text(branch)))
                }
                if row.vibe_coord.is_some() {
                    text.push_str(g.vibe_folder)
                }
            }
            buf.set_stringn(
                area.x,
                area.y + (i - start) as u16,
                text,
                area.width as usize,
                style,
            );
        }
    }
    pub(super) fn worktree_key(&mut self, k: KeyEvent) -> Control<AppEvent> {
        let w = &mut self.worktrees;
        let code = match k.code {
            KeyCode::Char(c) => KeyCode::Char(normalize_command_char(c)),
            v => v,
        };
        if k.modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return Control::Continue;
        }
        match code {
            KeyCode::Up | KeyCode::Char('k') => w.selected = w.selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                w.selected = (w.selected + 1).min(w.paths.len().saturating_sub(1))
            }
            KeyCode::Char('q') => return Control::Quit,
            _ => {
                let Some(path) = w.paths.get(w.selected).cloned() else {
                    return Control::Continue;
                };
                match code {
                    KeyCode::Enter => {
                        self.navigate(Screen::Tree, NavIntent::OpenProject(path));
                    }
                    KeyCode::Char('f' | 'F') => {
                        self.navigate(
                            Screen::Files,
                            NavIntent::OpenFiles {
                                left: path,
                                right: None,
                            },
                        );
                    }
                    KeyCode::Char('a') => {
                        self.foreground = Some(ForegroundRequest::Agent(path));
                        return Control::Quit;
                    }
                    _ => return Control::Continue,
                }
            }
        }
        Control::Changed
    }
}
