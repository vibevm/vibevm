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
    hint.base_digit
        .filter(|d| hint.shifted && (1..=3).contains(d))
}

pub const PROBE_CHORDS: [&str; 15] = [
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
];

#[derive(Debug, Default)]
pub struct TerminalKeyProbe {
    pub observations: Vec<(KeyEvent, Option<PhysicalKeyHint>)>,
    delivered: [bool; 15],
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
        let shift = KeyModifiers::SHIFT;
        let alt = KeyModifiers::ALT;
        let ctrl = KeyModifiers::CONTROL;
        let index = if !event
            .modifiers
            .intersects(ctrl | alt | KeyModifiers::SUPER | KeyModifiers::HYPER | KeyModifiers::META)
            && let Some(d) = resolve_shift_digit_layer1(hint)
        {
            Some(usize::from(d - 1))
        } else {
            match (event.code, event.modifiers) {
                (KeyCode::Char(c @ '1'..='3'), m) if m == shift => Some(c as usize - '1' as usize),
                (KeyCode::Char(c @ ('!' | '@' | '#')), m) if m == shift || m.is_empty() => {
                    ['!', '@', '#'].iter().position(|v| *v == c)
                }
                (KeyCode::F(3), m) if m == shift => Some(3),
                (KeyCode::F(6), m) if m == shift => Some(4),
                (KeyCode::F(8), m) if m == shift => Some(5),
                (KeyCode::Delete, m) if m == shift => Some(6),
                (KeyCode::Char('>'), m) if m == alt || m == alt | shift => Some(7),
                (KeyCode::Char('<'), m) if m == alt || m == alt | shift => Some(8),
                (KeyCode::Char('\\'), m) if m == ctrl => Some(9),
                (KeyCode::Enter, m) if m == ctrl => Some(10),
                (KeyCode::Char('k' | 'K'), m) if m == ctrl | shift => Some(11),
                (KeyCode::F(7), m) if m == shift => Some(12),
                (KeyCode::Up, m) if m == alt => Some(13),
                (KeyCode::Down, m) if m == alt => Some(14),
                _ => None,
            }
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
