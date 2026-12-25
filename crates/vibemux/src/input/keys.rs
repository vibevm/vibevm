#![deny(unsafe_code)]
use super::{Direction, InputRoute, ShellAction};
use KeyCode as K;
use KeyModifiers as M;
pub use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::time::{Duration, Instant};
use vibe_mux::protocol::{BusCommand, ClientId, WindowId};
pub use vibe_tui_kit::collision::Leader as LeaderKey;
use vibe_tui_kit::keymap_bridge::event_to_key_with_repeat;

#[derive(Debug, Default, PartialEq, Eq, Clone, Copy)]
pub enum KeyTable {
    #[default]
    Root,
    Prefix,
    Move,
}

#[derive(Clone, Copy)]
pub struct KeyTip {
    pub tab: char,
    pub key: char,
    pub action: &'static str,
}

pub struct InputRouter {
    leader: LeaderKey,
    pub repeat_time: Duration,
    table: KeyTable,
    repeat: Option<(Instant, KeyTable)>,
    tab: Option<char>,
    tips: Vec<KeyTip>,
}

impl Default for InputRouter {
    fn default() -> Self {
        Self::new(LeaderKey::default())
    }
}

const ARROWS: [(K, Direction); 4] = [
    (K::Left, Direction::Left),
    (K::Right, Direction::Right),
    (K::Up, Direction::Up),
    (K::Down, Direction::Down),
];
const PREFIX: &str = "123456789 ao;gGhH>@Frds\"%cxz,&:?q{}[";
const MOVE: &str = "123456789abcdefghijklmnopqrstuvwxyz";

fn stroke(c: char) -> KeyEvent {
    let shift = c.is_uppercase() || ">@\"%&:?{}".contains(c);
    KeyEvent::new(K::Char(c), if shift { M::SHIFT } else { M::NONE })
}

// Compare through the bridge in both directions. Legacy terminals may omit
// Shift on printable symbols; never drop additional modifiers.
fn character(ev: &KeyEvent, choices: impl Iterator<Item = char>) -> Option<char> {
    if !(ev.modifiers - M::SHIFT).is_empty() {
        return None;
    }
    let key = event_to_key_with_repeat(ev)?;
    choices.into_iter().find(|&c| {
        let candidate = stroke(c);
        let matches = |ch| {
            Some(key.clone()) == event_to_key_with_repeat(&KeyEvent::new(K::Char(ch), ev.modifiers))
        };
        if ev.modifiers == M::SHIFT && candidate.modifiers.is_empty() {
            return false;
        }
        matches(c)
            || (ev.modifiers == M::SHIFT
                && c.is_ascii_uppercase()
                && matches(c.to_ascii_lowercase()))
    })
}

impl InputRouter {
    pub fn enter_move(&mut self) {
        self.table = KeyTable::Move;
        self.repeat = None;
        self.tab = None;
    }
    pub(crate) fn move_key(&mut self, direction: Direction) -> K {
        self.repeat = None;
        ARROWS.into_iter().find(|(_, d)| *d == direction).unwrap().0
    }
    pub fn new(leader: LeaderKey) -> Self {
        Self {
            leader,
            repeat_time: Duration::from_millis(500),
            table: KeyTable::Root,
            repeat: None,
            tab: None,
            tips: vec![],
        }
    }
    pub fn table(&self) -> KeyTable {
        self.table
    }
    /// Install only the badges displayed in the current UI language.
    pub fn with_tips(mut self, tips: Vec<KeyTip>) -> Self {
        self.tips = tips;
        self
    }

    pub fn catalogue(&self) -> Vec<Vec<KeyEvent>> {
        let l = self.leader.key();
        let g = stroke('g');
        let mut out = vec![vec![l, l], vec![l, KeyEvent::new(K::Tab, M::NONE)]];
        out.extend(PREFIX.chars().map(|c| vec![l, stroke(c)]));
        out.extend(MOVE.chars().map(|c| vec![l, g, stroke(c)]));
        for (code, _) in ARROWS {
            let arrow = KeyEvent::new(code, M::NONE);
            out.push(vec![l, arrow]);
            out.push(vec![l, KeyEvent::new(code, M::SHIFT)]);
            out.push(vec![l, g, arrow]);
        }
        out.extend(
            self.tips
                .iter()
                .map(|t| vec![l, stroke(t.tab), stroke(t.key)]),
        );
        out
    }

    /// `bytes` is the terminal encoder's original input for the focused pane,
    /// not the physical command translation (which would corrupt typed text).
    pub fn key(
        &mut self,
        ev: KeyEvent,
        now: Instant,
        client: ClientId,
        window: WindowId,
        bytes: &[u8],
    ) -> InputRoute {
        use InputRoute::*;
        use ShellAction::*;
        if ev.kind == KeyEventKind::Release {
            return Consumed;
        }
        let table = std::mem::take(&mut self.table);
        let tab = self.tab.take();
        let repeat = self.repeat.take().filter(|(at, _)| {
            now.checked_duration_since(*at)
                .is_some_and(|d| d < self.repeat_time)
        });
        let leader = self.leader.key();
        if ev.modifiers == leader.modifiers
            && (event_to_key_with_repeat(&ev) == event_to_key_with_repeat(&leader)
                || (self.leader == LeaderKey::CtrlB && ev.code == K::Char('B')))
        {
            if table == KeyTable::Prefix && tab.is_none() {
                return PaneBytes(match self.leader {
                    LeaderKey::CtrlB => vec![2],
                    LeaderKey::F12 => b"\x1b[24~".to_vec(),
                });
            }
            self.table = KeyTable::Prefix;
            return Consumed;
        }
        if let Some(tab) = tab {
            let mut actions = self.tips.iter().filter(|t| t.tab == tab);
            return actions
                .find(|t| character(&ev, std::iter::once(t.key)).is_some())
                .map_or(Consumed, |t| Shell(RibbonAction(t.action)));
        }
        if let Some((_, dir)) = ARROWS.into_iter().find(|(k, _)| *k == ev.code) {
            let active = repeat.map_or(table, |(_, t)| t);
            let action = match (active, ev.modifiers, dir) {
                (KeyTable::Move, M::NONE, d) => Some(Move(d)),
                (KeyTable::Prefix, M::SHIFT, d) => Some(Focus(d)),
                (KeyTable::Prefix, M::NONE, Direction::Left) => Some(PreviousDesktop),
                (KeyTable::Prefix, M::NONE, Direction::Right) => Some(NextDesktop),
                _ => None,
            };
            if let Some(action) = action {
                self.repeat = Some((now, active));
                return Shell(action);
            }
        }
        if table == KeyTable::Root {
            return PaneBytes(bytes.to_vec());
        }
        if table == KeyTable::Move {
            return match character(&ev, MOVE.chars()) {
                Some(c @ '1'..='9') => Shell(MoveToDesktop(c as u8 - b'0')),
                Some(c) => Shell(GridSlot(c)),
                None => Consumed,
            };
        }
        if ev.modifiers.is_empty() {
            match ev.code {
                K::Up => return Shell(MissionControl),
                K::Down => return Shell(Expose),
                K::Tab => return Shell(Switcher),
                _ => {}
            }
        }
        let binding = character(&ev, PREFIX.chars());
        if binding.is_none()
            && let K::Char(ch) = ev.code
            && (ev.modifiers - M::SHIFT).is_empty()
        {
            let upper = ch.to_uppercase().next().unwrap_or(ch);
            let tabs = || self.tips.iter().map(|t| t.tab);
            let tab = tabs()
                .find(|t| t.to_uppercase().next() == Some(upper))
                .or_else(|| {
                    let physical = event_to_key_with_repeat(&stroke(upper))?;
                    tabs().find(|t| {
                        let badge = t.to_uppercase().next().unwrap_or(*t);
                        event_to_key_with_repeat(&stroke(badge)).as_ref() == Some(&physical)
                    })
                });
            if let Some(tab) = tab {
                self.tab = Some(tab);
                self.table = KeyTable::Prefix;
                return Shell(RibbonTab(tab));
            }
        }
        let Some(c) = binding else {
            return Consumed;
        };
        Shell(match c {
            '1'..='9' => SelectDesktop(c as u8 - b'0'),
            ' ' => SearchEverywhere,
            'a' => RibbonAction("launch"),
            'o' => NextPane,
            ';' => LastPane,
            'g' => {
                self.enter_move();
                return Consumed;
            }
            'G' => GridPicker,
            'h' => Minimize(window),
            'H' => RestoreLastMinimized,
            '>' => GreenMenu(window),
            '@' | 'F' => ToggleFloating(window),
            'r' => return Command(BusCommand::RefreshClient { client, window }),
            'd' => Detach,
            's' => Sessions,
            '"' => SplitVertical,
            '%' => SplitHorizontal,
            'c' => NewWindow,
            'x' => KillPane,
            'z' => ZoomPane,
            ',' => RenameWindow,
            '[' => EnterScroll,
            '&' => CloseWindow(window),
            ':' => CommandPrompt,
            '?' => Help,
            'q' => DisplayPanes,
            '{' => SwapPreviousPane,
            '}' => SwapNextPane,
            _ => unreachable!("prefix catalogue and actions must agree"),
        })
    }
}
