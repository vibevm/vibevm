#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::*;
use ratatui_crossterm::crossterm::event::{MouseButton, MouseEventKind as M};
impl WorkspaceApp {
    pub(in crate::commands::workspace_tui) fn worktree_mouse(
        &mut self,
        event: &Event,
    ) -> Option<Control<AppEvent>> {
        let Event::Mouse(m) = event else { return None };
        if self.active != Screen::Worktrees {
            return None;
        }
        let point = (m.column, m.row).into();
        let captured = self.embedded_focused() && self.embedded_files.captures();
        let over_files = self.embedded_visible()
            && (self.worktrees.layout.right.contains(point)
                || (self.embedded_focused() && self.embedded_files.mouse_hit(event)));
        if m.kind == M::Moved {
            return (captured || over_files).then_some(Control::Continue);
        }
        if captured {
            return Some(self.embedded_input(event));
        }
        let click = m.kind == M::Down(MouseButton::Left);
        if click
            && let Some(&(_, n)) = self
                .worktrees
                .layout
                .key_hits
                .iter()
                .find(|(r, _)| r.contains(point))
        {
            return Some(match n {
                1 => self
                    .open_search_action(false)
                    .ok()
                    .flatten()
                    .unwrap_or(Control::Continue),
                10 => Control::Quit,
                _ => self.worktree_command(KeyEvent::new(K::F(n), KeyModifiers::NONE)),
            });
        }
        if over_files {
            if click {
                self.set_embedded_focus(true);
            }
            return Some(self.embedded_input(event));
        }
        if click
            && let Some(&(_, c)) = self
                .worktrees
                .layout
                .pills
                .iter()
                .find(|(r, _)| r.contains(point))
        {
            if c == 'g' {
                self.sidebar_key(K::Char(c));
            } else {
                self.toggle_worktree_pref(c);
            }
            return Some(Control::Changed);
        }
        if self.worktrees.layout.area.contains(point) {
            if click {
                self.set_embedded_focus(false);
                if let Some(id) = self
                    .worktrees
                    .layout
                    .tiles
                    .iter()
                    .find(|t| t.rect.contains(point))
                    .map(|t| t.id)
                {
                    self.worktrees.select(id);
                    self.sync_embedded();
                }
            } else if matches!(m.kind, M::ScrollUp | M::ScrollDown) {
                let code = if m.kind == M::ScrollUp {
                    K::Up
                } else {
                    K::Down
                };
                let result = self.navigate_left_pane(code);
                self.sync_embedded();
                return Some(result);
            }
            return Some(Control::Changed);
        }
        None
    }
    pub(in crate::commands::workspace_tui) fn worktree_key(
        &mut self,
        k: KeyEvent,
    ) -> Control<AppEvent> {
        if k.kind != ratatui_crossterm::crossterm::event::KeyEventKind::Press {
            return Control::Continue;
        }
        if self.worktrees.has_blocking_overlay()
            || self.embedded_focused() && self.embedded_files.captures()
        {
            return self.worktree_command(k);
        }
        let files = self.embedded_focused();
        let Some(k) = self.worktrees.keys.event(k, |a| {
            !files
                || matches!(
                    a.name(),
                    "focus"
                        | "swap"
                        | "provider"
                        | "menu"
                        | "dual"
                        | "relink"
                        | "more"
                        | "less"
                        | "shrink"
                        | "grow"
                        | "view"
                        | "family"
                        | "colors"
                        | "files"
                        | "metric"
                )
        }) else {
            return Control::Continue;
        };
        self.worktree_command(k)
    }
    pub(super) fn worktree_command(&mut self, k: KeyEvent) -> Control<AppEvent> {
        if let Some(result) = self.slot_key(k) {
            self.sync_embedded();
            return result;
        }
        if self.embedded_focused() && self.embedded_files.captures() {
            return self.embedded_input(&Event::Key(k));
        }
        if !self.is_selector()
            && !self.embedded_focused()
            && k.code == K::Char('C')
            && !k
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            // Deprecated commit.dialog bindings now enter the normal Commit workflow.
            if let Some(target) = self.worktrees.selected_worktree_path() {
                self.navigate(Screen::Commit, NavIntent::OpenCommit(target));
            } else {
                self.worktree_notice("Select a worktree to commit");
            }
            return Control::Changed;
        }
        if !self.embedded_focused()
            && k.modifiers == KeyModifiers::CONTROL
            && matches!(k.code, K::Char('n' | 'N' | 'т' | 'Т'))
        {
            if self.is_selector() {
                self.worktrees.selector_prompt = Some((String::new(), None));
                self.dismiss_toasts();
            } else {
                self.open_lifecycle(actions::WorktreeCommand::Create);
            }
            return Control::Changed;
        }
        if k.modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return if self.embedded_focused() {
                self.embedded_input(&Event::Key(k))
            } else {
                Control::Continue
            };
        }
        let code = match k.code {
            K::Char('х') => K::Char('['),
            K::Char('ъ') => K::Char(']'),
            K::Char('д') => K::Char('l'),
            K::Char(c) => K::Char(screens::normalize_command_char(c)),
            v => v,
        };
        match code {
            K::Tab if self.embedded_visible() => {
                self.set_embedded_focus(!self.worktrees.is_files_focused());
                self.sync_embedded();
                return Control::Changed;
            }
            K::Char('F') => {
                self.open_worktree_compare();
                return Control::Changed;
            }
            K::Char(c @ ('v' | 'h' | 'z' | 'c' | 'w' | '[' | ']')) => {
                self.toggle_worktree_pref(c);
                return Control::Changed;
            }
            _ => {}
        }
        if self.embedded_focused() {
            return self.embedded_input(&Event::Key(KeyEvent { code, ..k }));
        }
        if self.sidebar_key(code) {
            return Control::Changed;
        }
        if let Some(command) = actions::WorktreeCommand::from_key(code)
            && (code != K::F(8) || k.modifiers.is_empty())
        {
            if self.is_selector() {
                if matches!(command, actions::WorktreeCommand::Create) {
                    self.worktrees.selector_prompt = Some((String::new(), None));
                    self.dismiss_toasts();
                    return Control::Changed;
                }
                return self.inspection_only();
            }
            if matches!(command, actions::WorktreeCommand::Remove)
                && self
                    .worktrees
                    .sidebar
                    .fast_remove(&self.worktrees.model, self.worktrees.cursor())
            {
                return self.remove_clean_leaf();
            }
            self.open_lifecycle(command);
            return Control::Changed;
        }
        if code == K::Char('q') {
            return Control::Quit;
        }
        let selector = self.is_selector();
        if selector && code == K::Enter {
            return if k.modifiers.is_empty()
                && k.kind == ratatui_crossterm::crossterm::event::KeyEventKind::Press
            {
                self.choose_worktree()
            } else {
                Control::Continue
            };
        }
        let result = self.navigate_left_pane(code);
        self.sync_embedded();
        result
    }

    fn navigate_left_pane(&mut self, code: K) -> Control<AppEvent> {
        let selector = self.is_selector();
        let w = &mut self.worktrees;
        let Some(i) = w.cursor() else {
            return Control::Continue;
        };
        let node = &w.model.nodes[i];
        let l = &w.layout;
        let pos = l.order.iter().position(|v| *v == i).unwrap_or(0);
        let destination = match code {
            K::Char('a') => {
                let path = node.key.path.clone();
                return self.request_foreground(ForegroundRequest::Agent(path));
            }
            K::Char('f') => {
                self.open_worktree_compare();
                return Control::Changed;
            }
            K::Enter | K::Right | K::Char('l')
                if (code == K::Enter || selector)
                    && l.view == View::Treemap
                    && self.worktree_prefs.family_mode
                    && !node.children.is_empty() =>
            {
                if let Some(tile) = l.tiles.iter().find(|t| t.id == i) {
                    w.zoom
                        .push((node.key.clone(), tile.token, node.key.clone()));
                }
                node.children.first().copied()
            }
            K::Enter | K::Char('p') => {
                let path = node.key.path.clone();
                self.navigate(Screen::Tree, NavIntent::OpenProject(path));
                return Control::Changed;
            }
            K::Backspace if l.view == View::Treemap => {
                w.zoom.pop().and_then(|z| w.model.resolve(&z.2))
            }
            K::PageDown | K::PageUp if l.view == View::Treemap => {
                let step = l.page_size.max(1);
                l.order
                    .get(if code == K::PageUp {
                        pos.saturating_sub(step)
                    } else {
                        (pos + step).min(l.order.len().saturating_sub(1))
                    })
                    .copied()
            }
            K::Left | K::Right | K::Up | K::Down | K::Char('l' | 'j' | 'k') => {
                let (dx, dy) = match code {
                    K::Left => (-1, 0),
                    K::Right | K::Char('l') => (1, 0),
                    K::Up | K::Char('k') => (0, -1),
                    _ => (0, 1),
                };
                match l.view {
                    View::Treemap => treemap::neighbor(l, i, dx, dy),
                    View::List if dx != 0 && self.worktree_prefs.family_mode => {
                        if dx < 0 {
                            if !node.children.is_empty() && w.collapsed.insert(node.key.clone()) {
                                None
                            } else {
                                node.parent
                            }
                        } else if w.collapsed.remove(&node.key) {
                            None
                        } else {
                            node.children.first().copied()
                        }
                    }
                    View::Bricks => {
                        let cols = bricks::columns(l.area.width);
                        let next = pos as i64 + dy * cols as i64 + dx;
                        if next < 0 || dx != 0 && next as usize / cols != pos / cols {
                            None
                        } else {
                            l.order.get(next as usize).copied()
                        }
                    }
                    _ if dy != 0 => l.order.get(pos.saturating_add_signed(dy as isize)).copied(),
                    _ => None,
                }
            }
            _ => return Control::Continue,
        };
        if let Some(id) = destination {
            w.select(id);
        }
        Control::Changed
    }
}

#[test]
fn left_pane_wheel_scrolls_worktrees_even_when_embedded_files_is_focused() {
    use super::tests_views::{app, draw, key};
    use ratatui_crossterm::crossterm::event::MouseEvent;
    let mut a = app(3, false);
    a.worktree_prefs.default_view = View::List;
    a.worktree_prefs.right_pane_visible = true;
    let buf = draw(&mut a, 100, 30);
    let left = a.worktrees.layout.area;
    assert!(matches!(buf[(left.x, left.y)].symbol(), "▎" | ">"));
    assert_ne!(
        buf[(left.right() - 1, left.y)].style().bg,
        a.theme.selection().bg
    );
    key(&mut a, K::Tab);
    assert!(a.embedded_focused());
    let first = a.worktrees.cursor();
    for (kind, index) in [(M::ScrollDown, 1), (M::ScrollUp, 0)] {
        let _ = a.worktree_mouse(&Event::Mouse(MouseEvent {
            kind,
            column: left.x,
            row: left.y,
            modifiers: KeyModifiers::NONE,
        }));
        assert_eq!(a.worktrees.cursor(), Some(a.worktrees.layout.order[index]));
        assert!(a.embedded_focused());
        let buf = draw(&mut a, 100, 30);
        let y = left.y + index as u16;
        assert_eq!(buf[(left.x, y)].symbol(), " ");
        assert_eq!(
            buf[(left.right() - 1, y)].style().bg,
            a.theme.row_selection().bg
        );
    }
    assert_eq!(a.worktrees.cursor(), first);
}

#[cfg(test)]
#[test]
fn ctrl_n_creates_in_browse_and_selector_while_f1_stays_search_everywhere_and_keybar_shares_one_source()
-> anyhow::Result<()> {
    use super::tests_views::{app, draw};
    use crate::commands::workspace_tui::{Purpose, shell, snapshot_headless};
    let ctrl_n = KeyEvent::new(K::Char('n'), KeyModifiers::CONTROL);
    let check_bar = |a: &mut WorkspaceApp| {
        a.lang = UiLang::En;
        let b = draw(a, 160, 30);
        assert!((0..30).any(|y| {
            (0..160)
                .map(|x| b[(x, y)].symbol())
                .collect::<String>()
                .contains("F7: New")
        }));
    };
    let mut sel = app(1, false);
    sel.purpose = Purpose::SelectWorktree {
        originating_common: "repo/.git".into(),
        selected: None,
    };
    check_bar(&mut sel);
    let _ = sel.worktree_key(ctrl_n);
    assert!(sel.worktrees.selector_prompt.is_some());
    assert!(sel.flash.is_none() && sel.foreground.is_none() && !sel.jobs_open());

    // Create verifies a live Git checkout and its pinned directory identity.
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().canonicalize()?;
    assert!(
        std::process::Command::new("git")
            .current_dir(&root)
            .args(["init", "-q", "-b", "main"])
            .status()?
            .success()
    );
    let mut browse = app(1, false);
    browse.purpose = Purpose::Browse;
    let w = &mut browse.worktrees;
    w.model.common = Some(root.join(".git"));
    let node = &mut w.model.nodes[0];
    node.key = SelectionKey {
        common: w.model.common.clone(),
        family_id: None,
        path: root.clone(),
    };
    node.branch = Some("main".into());
    node.pin = Some(std::sync::Arc::new(vibe_safefs::Project::open(&root)?));
    w.select(0);
    check_bar(&mut browse);
    assert!(!browse.embedded_focused());
    let _ = browse.worktree_key(ctrl_n);
    assert!(browse.worktrees.dialog.is_some());
    browse.worktrees.dialog = None;
    browse.worktree_prefs.default_view = View::List;
    browse.worktree_prefs.right_pane_visible = true;
    draw(&mut browse, 160, 30);
    let _ = browse.worktree_key(KeyEvent::new(K::Tab, KeyModifiers::NONE));
    assert!(browse.embedded_focused());
    let _ = browse.worktree_key(ctrl_n);
    assert!(browse.worktrees.dialog.is_none());

    let mut f1 = app(1, false);
    let _ = shell::handle(
        &Event::Key(KeyEvent::new(K::F(1), KeyModifiers::NONE)),
        &mut f1,
    )
    .unwrap();
    assert!(f1.navigation_open() && !f1.help.open);
    let mut help = app(1, false);
    help.lang = UiLang::En;
    help.help.open = true;
    let snapshot = snapshot_headless(&mut help, 160, 30, &[]).unwrap();
    let footer = snapshot.lines().last().unwrap();
    assert!(footer.contains("Esc: Close") && !footer.contains("F7: New"));
    Ok(())
}
