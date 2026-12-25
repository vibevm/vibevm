#![deny(unsafe_code)]
//! Physical digit normalization and a passive terminal delivery checklist.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use crate::commands::tg_i18n::UiLang;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhysicalKeySource {
    KittyBaseLayout,
    Win32VirtualKey,
    CharFallback,
}

#[test]
fn physical_input_commit_probe_requires_exact_modifiers_and_delivery() {
    let mut probe = TerminalKeyProbe::new();
    for modifiers in [
        KeyModifiers::NONE,
        KeyModifiers::SHIFT,
        KeyModifiers::CONTROL | KeyModifiers::SHIFT,
        KeyModifiers::CONTROL | KeyModifiers::ALT,
    ] {
        probe.record(KeyEvent::new(KeyCode::Enter, modifiers), None);
        assert_eq!(probe.preferred_commit_submit_key(), "Ctrl+S");
    }
    let mut release = KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL);
    release.kind = KeyEventKind::Release;
    probe.record(release, None);
    assert_eq!(probe.preferred_commit_submit_key(), "Ctrl+S");
    probe.record(KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL), None);
    assert_eq!(probe.preferred_commit_submit_key(), "Ctrl+Enter");
    for c in ['k', 'K'] {
        let mut probe = TerminalKeyProbe::new();
        probe.record(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL), None);
        assert!(!probe.received("Ctrl+Shift+K"));
        probe.record(
            KeyEvent::new(
                KeyCode::Char(c),
                KeyModifiers::CONTROL | KeyModifiers::SHIFT,
            ),
            None,
        );
        assert!(probe.received("Ctrl+Shift+K"));
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PhysicalKeyHint {
    pub base_digit: Option<u8>,
    pub shifted: bool,
    pub source: PhysicalKeySource,
}

fn number(s: &str) -> Option<u32> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

pub fn parse_kitty_csi_u_physical_digit(seq: &str) -> Option<PhysicalKeyHint> {
    let payload = seq.strip_prefix("\x1b[").unwrap_or(seq).strip_suffix('u')?;
    let (keys, modifiers) = payload.split_once(';')?;
    let fields: Vec<_> = keys.split(':').collect();
    if fields.is_empty() || fields.len() > 3 {
        return None;
    }
    let code = number(fields[0])?;
    char::from_u32(code)?;
    if let Some(shifted) = fields.get(1) {
        // Kitty permits an omitted shifted alternate before the base key.
        if !shifted.is_empty() {
            char::from_u32(number(shifted)?)?;
        } else if fields.len() != 3 {
            return None;
        }
    }
    let base = match fields.get(2) {
        Some(base) => number(base)?,
        None => code,
    };
    if !(48..=57).contains(&base) {
        return None;
    }
    let mut mods = modifiers.split(':');
    let bits = number(mods.next()?)?.checked_sub(1)?;
    if bits & !1 != 0 {
        return None;
    }
    if let Some(event) = mods.next() {
        if !matches!(number(event)?, 1 | 2) {
            return None;
        }
    }
    if mods.next().is_some() {
        return None;
    }
    Some(PhysicalKeyHint {
        base_digit: Some((base - 48) as u8),
        shifted: bits & 1 != 0,
        source: PhysicalKeySource::KittyBaseLayout,
    })
}

pub fn from_win32_vk(
    vk_code: u16,
    shift_down: bool,
    ctrl_or_alt_down: bool,
) -> Option<PhysicalKeyHint> {
    if ctrl_or_alt_down || !(0x30..=0x39).contains(&vk_code) {
        return None;
    }
    Some(PhysicalKeyHint {
        base_digit: Some((vk_code - 0x30) as u8),
        shifted: shift_down,
        source: PhysicalKeySource::Win32VirtualKey,
    })
}

pub fn resolve_shift_digit_layer1(hint: Option<PhysicalKeyHint>) -> Option<u8> {
    let hint = hint?;
    hint.base_digit.filter(|d| hint.shifted && *d <= 9)
}

fn digit(c: char, shifted: bool) -> Option<u8> {
    if shifted && c.is_ascii_digit() {
        return Some(c as u8 - b'0');
    }
    ["us", "ru"]
        .into_iter()
        .find_map(|layout| super::keyboard_layout::shifted_symbol(layout, c))
}

pub(crate) fn shifted_digit(event: KeyEvent) -> Option<u8> {
    use ratatui_crossterm::crossterm::event::Event;
    if !(event.modifiers - KeyModifiers::SHIFT).is_empty() {
        return None;
    }
    let key = crate::commands::tree::tui::keymap_bridge::event_to_key(&Event::Key(event))?;
    let vibe_actions::KeyCode::Char(c) = key.code else {
        return None;
    };
    digit(c, event.modifiers == KeyModifiers::SHIFT)
}

fn digit_index(d: u8) -> Option<usize> {
    PROBE_CHORDS.iter().position(|name| {
        name.strip_prefix("Shift+")
            .and_then(|v| v.parse::<u8>().ok())
            == Some(d)
    })
}

pub const PROBE_CHORDS: [&str; 56] = [
    "Shift+1",
    "Shift+2",
    "Shift+3",
    "Shift+F3",
    "Shift+F6",
    "Shift+F8",
    "Shift+Delete",
    "Alt+>",
    "Alt+<",
    "Ctrl+\\",
    "Ctrl+Enter",
    "Ctrl+Shift+K",
    "Shift+F7",
    "Alt+Up",
    "Alt+Down",
    "Alt+Z",
    "Alt+U",
    "Alt+8",
    "Alt+X",
    "Alt+4",
    "Alt+5",
    "Alt+6",
    "Alt+,",
    "Alt+.",
    "Alt+[",
    "Alt+]",
    "Ctrl+-",
    "Ctrl+=",
    "Ctrl+L",
    "Shift+F5",
    "Shift+F9",
    "Shift+Enter",
    "Alt+Shift+Up",
    "Alt+Shift+Down",
    "Alt+Shift+Left",
    "Alt+Shift+Right",
    "Alt+F",
    "Alt+H",
    "Alt+N",
    "Alt+L",
    "Alt+W",
    "Alt+J",
    "Alt+K",
    "Alt+R",
    "F5",
    "Alt+PageDown",
    "Alt+PageUp",
    "Alt+M",
    "Ctrl+F11",
    "Shift+F11",
    "Alt+-",
    "Alt+=",
    "Alt+I",
    "Alt+B",
    "Alt+Shift+R",
    "Shift+6",
];

// The settings checklist and the shortcut warning must recognize the same strokes.
pub(crate) fn probe_index(mut key: vibe_actions::Key) -> Option<usize> {
    use vibe_actions::{Key, KeyCode as K, KeyModifiers as M};
    static KEYS: std::sync::LazyLock<[Key; PROBE_CHORDS.len()]> = std::sync::LazyLock::new(|| {
        PROBE_CHORDS.map(|name| Key::parse(name).expect("valid terminal probe chord"))
    });
    if let K::Char(c) = key.code {
        if key.mods == M::SHIFT
            && let Some(d) = digit(c, true)
        {
            return digit_index(d);
        }
        match (c, key.mods) {
            ('<' | '>', mods) if mods == M::ALT.with_shift() => key.mods = M::ALT,
            _ if key.mods.contains(M::SHIFT) => key.code = K::Char(c.to_ascii_uppercase()),
            _ if key.mods != M::NONE => key.code = K::Char(c.to_ascii_lowercase()),
            _ => {}
        }
    }
    KEYS.iter().position(|k| *k == key)
}

#[derive(Debug)]
pub struct TerminalKeyProbe {
    pub observations: Vec<(KeyEvent, Option<PhysicalKeyHint>)>,
    delivered: [bool; PROBE_CHORDS.len()],
}
impl Default for TerminalKeyProbe {
    fn default() -> Self {
        Self {
            observations: Vec::new(),
            delivered: [false; PROBE_CHORDS.len()],
        }
    }
}
impl TerminalKeyProbe {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&mut self, event: KeyEvent, hint: Option<PhysicalKeyHint>) {
        self.observations.push((event, hint));
        if event.kind == KeyEventKind::Release {
            return;
        }
        if event
            .modifiers
            .intersects(KeyModifiers::SUPER | KeyModifiers::HYPER | KeyModifiers::META)
        {
            return;
        }
        let index = if !event
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
            && let Some(d) = resolve_shift_digit_layer1(hint)
        {
            digit_index(d)
        } else if event.modifiers.is_empty()
            && let KeyCode::Char(c) = event.code
        {
            digit(c, false).and_then(digit_index)
        } else {
            use ratatui_crossterm::crossterm::event::Event;
            crate::commands::tree::tui::keymap_bridge::event_to_key(&Event::Key(KeyEvent::new(
                event.code,
                event.modifiers,
            )))
            .and_then(probe_index)
        };
        if let Some(i) = index {
            self.delivered[i] = true;
        }
    }

    pub fn preferred_commit_submit_key(&self) -> &'static str {
        if self.received("Ctrl+Enter") {
            "Ctrl+Enter"
        } else {
            "Ctrl+S"
        }
    }

    pub fn received(&self, chord: &str) -> bool {
        PROBE_CHORDS
            .iter()
            .position(|c| *c == chord)
            .is_some_and(|i| self.delivered[i])
    }

    pub fn report_lines(&self) -> Vec<String> {
        self.report_lines_for(UiLang::En)
    }

    pub fn report_lines_for(&self, lang: UiLang) -> Vec<String> {
        self.report_entries(lang)
            .into_iter()
            .map(|(line, _)| line)
            .collect()
    }

    pub fn report_entries(&self, lang: UiLang) -> Vec<(String, bool)> {
        let mut lines = vec![(
            lang.tr(
                "Press each key combination below to verify delivery",
                "Нажмите сочетания клавиш ниже для проверки доставки",
            )
            .into(),
            false,
        )];
        lines.extend(
            PROBE_CHORDS
                .iter()
                .zip(self.delivered)
                .map(|(chord, received)| {
                    let status = if received {
                        lang.tr("✓ received", "✓ получено")
                    } else {
                        lang.tr("· not yet tested", "· ещё не проверено")
                    };
                    (format!("{chord:<14} {status}"), received)
                }),
        );
        lines.push((
            lang.tr(
                "Menu fallback: F2/F9 or F1 search",
                "Запасной способ: меню F2/F9 или поиск F1",
            )
            .into(),
            false,
        ));
        lines
    }
}
