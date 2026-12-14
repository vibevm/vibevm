specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::{PickerOutcome, fuzzy};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};
use std::path::PathBuf;
#[derive(Default, Clone)]
pub(super) struct Row {
    pub(super) path: PathBuf,
    pub(super) branch: String,
    pub(super) slot: String,
    pub(super) port: String,
    pub(super) link: String,
    pub(super) hook: String,
    pub(super) ci: String,
    pub(super) disk: String,
    pub(super) dirty: String,
    pub(super) integration: String,
    pub(super) base: String,
    pub(super) common: PathBuf,
    pub(super) key: String,
}
impl Row {
    pub(super) fn index(&mut self) {
        let pr = self
            .branch
            .strip_prefix("pr/")
            .map(|n| format!("pr:{n} mr:{n}"))
            .unwrap_or_default();
        self.key = format!(
            "{} {} slot:{} {pr} {} {} {} {}",
            self.branch,
            self.path.display(),
            self.slot,
            self.dirty,
            self.integration,
            self.hook,
            self.ci
        )
        .to_lowercase();
    }
}
#[derive(Default)]
pub(super) enum Focus {
    #[default]
    Nav,
    Query,
    Name(String),
    Confirm(PickerOutcome),
}
#[derive(Default)]
pub(super) struct Model {
    pub(super) rows: Vec<Row>,
    pub(super) order: Vec<usize>,
    pub(super) cursor: usize,
    pub(super) top: usize,
    pub(super) height: usize,
    pub(super) query: String,
    pub(super) focus: Focus,
    pub(super) tab: usize,
    pub(super) message: String,
    pub(super) preview: String,
}
impl Model {
    pub(super) fn rank(&mut self) {
        let selected = self.current();
        let q = self.query.to_lowercase();
        let mut hits: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(i, r)| Some((i, fuzzy::score(&q, &r.key)?)))
            .collect();
        hits.sort_by(|(i, a), (j, b)| {
            b.cmp(a)
                .then_with(|| self.rows[*i].branch.cmp(&self.rows[*j].branch))
                .then_with(|| self.rows[*i].path.cmp(&self.rows[*j].path))
        });
        self.order = hits.into_iter().map(|(i, _)| i).collect();
        self.cursor = selected
            .and_then(|id| self.order.iter().position(|v| *v == id))
            .unwrap_or(0);
        self.scroll(0);
    }
    pub(super) fn current(&self) -> Option<usize> {
        self.order.get(self.cursor).copied()
    }
    pub(super) fn scroll(&mut self, n: isize) {
        self.cursor = self
            .cursor
            .saturating_add_signed(n)
            .min(self.order.len().saturating_sub(1));
        self.top = self
            .top
            .min(self.cursor)
            .max((self.cursor + 1).saturating_sub(self.height.max(1)));
    }
    pub(super) fn visible(&self) -> &[usize] {
        self.order
            .get(self.top..self.top.saturating_add(self.height).min(self.order.len()))
            .unwrap_or_default()
    }
    #[cfg(test)]
    pub(super) fn key(&mut self, k: KeyEvent, host_exec: bool) -> Option<PickerOutcome> {
        self.key_with_capabilities(k, super::PickerCapabilities::standard(host_exec))
    }
    pub(super) fn key_with_capabilities(
        &mut self,
        k: KeyEvent,
        caps: super::PickerCapabilities,
    ) -> Option<PickerOutcome> {
        if k.kind != ratatui_crossterm::crossterm::event::KeyEventKind::Press {
            return None;
        }
        if matches!(self.focus, Focus::Nav) && opens_full(k) {
            if !caps.allow_open_full {
                self.message =
                    "Selection mode: full overview unavailable during agent selection".into();
                return None;
            }
            if let Some(i) = self.current() {
                return Some(PickerOutcome::OpenFull(self.rows[i].path.clone()));
            }
            self.message = "Select a worktree to open in full mode".into();
            return None;
        }
        if k.code == K::Esc || (k.modifiers.contains(M::CONTROL) && k.code == K::Char('c')) {
            return Some(PickerOutcome::Cancelled);
        }
        if let Focus::Confirm(action) = &self.focus {
            if k.code == K::Enter {
                return Some(action.clone());
            }
            self.focus = Focus::Nav;
            return None;
        }
        if let Focus::Name(name) = &mut self.focus {
            match k.code {
                K::Enter => {
                    // Reject git shorthand expansion as well as invalid refs. No subprocess on each keystroke.
                    if valid_name(name) {
                        self.focus = Focus::Confirm(PickerOutcome::Create(name.clone()));
                        self.message.clear();
                    } else {
                        self.message = "Enter a valid literal Git branch name".into();
                    }
                }
                K::Backspace => {
                    name.pop();
                }
                K::Char(c) if !c.is_control() && name.len() < 240 => name.push(c),
                _ => (),
            }
            return None;
        }
        let target = self.current().map(|i| self.rows[i].path.clone());
        if k.modifiers.contains(M::CONTROL) {
            match k.code {
                K::Char('n') => self.focus = Focus::Name(self.query.clone()),
                K::Char('x') => {
                    if !caps.allow_remove {
                        self.message =
                            "Selection mode: remove disabled; choose a worktree or press Esc"
                                .into();
                        return None;
                    }
                    if let Some(t) = target {
                        self.focus = Focus::Confirm(PickerOutcome::Remove(t));
                    }
                }
                K::Char('e') => {
                    if caps.allow_exec_agent {
                        return target.map(PickerOutcome::ExecAgent);
                    } else if !caps.allow_remove && !caps.allow_open_full {
                        self.message =
                            "Selection mode: press Enter to launch in the highlighted worktree"
                                .into();
                    } else {
                        self.message = "Host action unavailable. Run: vibe wt agent --help".into();
                    }
                }
                _ => (),
            }
            return None;
        }
        match k.code {
            K::Enter => return target.map(PickerOutcome::Switch),
            K::Up => self.scroll(-1),
            K::Down => self.scroll(1),
            K::PageUp => self.scroll(-(self.height as isize)),
            K::PageDown => self.scroll(self.height as isize),
            K::End => self.scroll(isize::MAX),
            K::Home => self.scroll(isize::MIN),
            K::Tab => self.tab = (self.tab + 1) % 4,
            K::BackTab => self.tab = (self.tab + 3) % 4,
            K::Char('q') if matches!(self.focus, Focus::Nav) => {
                return Some(PickerOutcome::Cancelled);
            }
            K::Char(c @ '1'..='4') if matches!(self.focus, Focus::Nav) => {
                self.tab = (c as u8 - b'1') as usize
            }
            K::Char('/') if matches!(self.focus, Focus::Nav) => self.focus = Focus::Query,
            K::Backspace => {
                self.query.pop();
                if self.query.is_empty() {
                    self.focus = Focus::Nav;
                }
                self.rank();
            }
            K::Char(c) if !c.is_control() && self.query.len() < 240 => {
                self.focus = Focus::Query;
                self.query.push(c);
                self.rank();
            }
            _ => (),
        }
        None
    }
}
fn opens_full(k: KeyEvent) -> bool {
    match (k.code, k.modifiers) {
        (K::F(11), M::NONE) | (K::Char('f' | 'F' | 'а' | 'А'), M::NONE | M::SHIFT) => true,
        (K::Char('Z' | 'Я'), M::CONTROL) => true,
        (K::Char('z' | 'Z' | 'я' | 'Я'), m) => {
            m == M::ALT || m == M::ALT | M::SHIFT || m == M::CONTROL | M::SHIFT
        }
        _ => false,
    }
}
#[test]
fn vfs1_picker_nav_emits_open_full_handles_empty_query_name_confirm_and_ignores_repeat() {
    use ratatui_crossterm::crossterm::event::KeyEventKind;
    let mut m = Model::default();
    let f = KeyEvent::new(K::Char('f'), M::NONE);
    assert_eq!(m.key(f, false), None);
    assert!(m.message.contains("Select a worktree"));
    m.rows.push(Row {
        path: "picked".into(),
        ..Default::default()
    });
    m.rank();
    let expected = Some(PickerOutcome::OpenFull("picked".into()));
    let mut keys = vec![KeyEvent::new(K::F(11), M::NONE)];
    for c in "fFаА".chars() {
        keys.push(KeyEvent::new(K::Char(c), M::NONE));
    }
    for c in "zZяЯ".chars() {
        for modifiers in [M::CONTROL | M::SHIFT, M::ALT] {
            keys.push(KeyEvent::new(K::Char(c), modifiers));
        }
    }
    for c in ['Z', 'Я'] {
        for modifiers in [M::CONTROL, M::ALT | M::SHIFT] {
            keys.push(KeyEvent::new(K::Char(c), modifiers));
        }
    }
    for key in keys {
        for kind in [KeyEventKind::Repeat, KeyEventKind::Release] {
            assert_eq!(m.key(KeyEvent { kind, ..key }, false), None);
        }
        assert_eq!(m.key(key, false), expected);
    }
    assert_eq!(m.key(KeyEvent::new(K::Char('z'), M::CONTROL), false), None);
    m.focus = Focus::Query;
    for c in "fFаА".chars() {
        assert_eq!(m.key(KeyEvent::new(K::Char(c), M::NONE), false), None);
    }
    assert_eq!(m.query, "fFаА");
    m.query.clear();
    m.rank();
    m.focus = Focus::Name(String::new());
    assert_eq!(m.key(f, false), None);
    assert!(matches!(&m.focus, Focus::Name(s) if s == "f"));
    m.focus = Focus::Confirm(PickerOutcome::Remove("picked".into()));
    assert_eq!(m.key(f, false), None);
    assert!(matches!(m.focus, Focus::Nav));
}

fn valid_name(s: &str) -> bool {
    crate::git::validate_branch_name(s).is_ok()
        && !s.starts_with('-')
        && !s.ends_with('.')
        && s != "@"
        && s != "HEAD"
        && !s.chars().any(|c| c.is_control() || " ~^:?*[\\".contains(c))
        && s.split('/')
            .all(|c| !c.is_empty() && !c.starts_with('.') && !c.ends_with(".lock"))
}
