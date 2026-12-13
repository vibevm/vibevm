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
        if self.embedded_focused() && self.embedded_files.captures() {
            return Some(self.embedded_input(event));
        }
        let point = (m.column, m.row).into();
        let click = m.kind == M::Down(MouseButton::Left);
        if self.embedded_visible() && self.worktrees.layout.right.contains(point) {
            if click {
                self.worktrees.files_focus = true;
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
            self.toggle_worktree_pref(c);
            return Some(Control::Changed);
        }
        if self.worktrees.layout.area.contains(point) {
            if click {
                self.worktrees.files_focus = false;
                if let Some(id) = self
                    .worktrees
                    .layout
                    .tiles
                    .iter()
                    .find(|t| t.rect.contains(point))
                    .map(|t| t.id)
                {
                    self.worktrees.select(id);
                }
            } else if matches!(m.kind, M::ScrollUp | M::ScrollDown) {
                let code = if m.kind == M::ScrollUp {
                    K::Up
                } else {
                    K::Down
                };
                return Some(self.navigate_left_pane(code));
            }
            return Some(Control::Changed);
        }
        None
    }
    pub(in crate::commands::workspace_tui) fn worktree_key(
        &mut self,
        k: KeyEvent,
    ) -> Control<AppEvent> {
        if self.embedded_focused() && self.embedded_files.captures() {
            return self.embedded_input(&Event::Key(k));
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
                self.worktrees.files_focus = !self.worktrees.files_focus;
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
        if let Some(command) = actions::WorktreeCommand::from_key(code) {
            if self.is_selector() {
                if matches!(command, actions::WorktreeCommand::Create) {
                    self.worktrees.selector_prompt = Some((String::new(), None));
                    self.dismiss_toasts();
                    return Control::Changed;
                }
                return self.inspection_only();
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
        self.navigate_left_pane(code)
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
    assert_eq!(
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
