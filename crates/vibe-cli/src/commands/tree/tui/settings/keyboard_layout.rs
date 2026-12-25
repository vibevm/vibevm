#![deny(unsafe_code)]
//! Data-driven digit-row discovery and ordered layout composition.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use crate::commands::tg_i18n::UiLang;

#[derive(Clone, Copy, Debug)]
pub struct KeyboardLayoutSpec {
    pub id: &'static str,
    pub label_en: &'static str,
    pub label_ru: &'static str,
    pub shift_digits: [char; 3],
    pub digits_require_shift: bool,
    pub unshifted_digit_chars: Option<[char; 10]>,
}
pub const BUILTIN_LAYOUTS: &[KeyboardLayoutSpec] = &[
    KeyboardLayoutSpec {
        id: "us",
        label_en: "US",
        label_ru: "США",
        shift_digits: ['!', '@', '#'],
        digits_require_shift: false,
        unshifted_digit_chars: None,
    },
    KeyboardLayoutSpec {
        id: "ru",
        label_en: "Russian",
        label_ru: "Русская",
        shift_digits: ['!', '"', '№'],
        digits_require_shift: false,
        unshifted_digit_chars: None,
    },
    KeyboardLayoutSpec {
        id: "de",
        label_en: "German",
        label_ru: "Немецкая",
        shift_digits: ['!', '"', '§'],
        digits_require_shift: false,
        unshifted_digit_chars: None,
    },
    KeyboardLayoutSpec {
        id: "uk",
        label_en: "UK",
        label_ru: "Британская",
        shift_digits: ['!', '"', '£'],
        digits_require_shift: false,
        unshifted_digit_chars: None,
    },
    KeyboardLayoutSpec {
        id: "fr-azerty",
        label_en: "French AZERTY",
        label_ru: "Французская AZERTY",
        shift_digits: ['&', 'é', '"'],
        digits_require_shift: true,
        unshifted_digit_chars: Some(['&', 'é', '"', '\'', '(', '-', 'è', '_', 'ç', 'à']),
    },
    KeyboardLayoutSpec {
        id: "es",
        label_en: "Spanish",
        label_ru: "Испанская",
        shift_digits: ['!', '"', '·'],
        digits_require_shift: false,
        unshifted_digit_chars: None,
    },
];

// Probe order is 2, 3, 1; each observation filters the same preset data.
const PROBE_ORDER: [usize; 3] = [1, 2, 0];
const PROMPTS: [(&str, &str); 4] = [
    (
        "Press Shift+2 (AZERTY: key 2 without Shift)",
        "Нажмите Shift+2 (AZERTY: клавиша 2 без Shift)",
    ),
    (
        "Press Shift+3 (AZERTY: key 3 without Shift)",
        "Нажмите Shift+3 (AZERTY: клавиша 3 без Shift)",
    ),
    (
        "Confirm Shift+1 (AZERTY: key 1 without Shift)",
        "Подтвердите Shift+1 (AZERTY: клавиша 1 без Shift)",
    ),
    ("Layout ready", "Раскладка готова"),
];
#[derive(Debug, Default)]
pub struct LayoutAssistantState {
    observed: Vec<char>,
}
impl LayoutAssistantState {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn feed_char(&mut self, c: char) {
        if self.observed.len() < PROBE_ORDER.len() {
            self.observed.push(c);
        }
    }
    fn candidates(&self) -> impl Iterator<Item = &'static KeyboardLayoutSpec> + '_ {
        BUILTIN_LAYOUTS.iter().filter(|layout| {
            self.observed
                .iter()
                .zip(PROBE_ORDER)
                .all(|(c, i)| layout.shift_digits[i] == *c)
        })
    }
    pub fn detected_layout_id(&self) -> Option<&'static str> {
        let mut candidates = self.candidates();
        let first = candidates.next()?;
        if candidates.next().is_none() {
            Some(first.id)
        } else {
            None
        }
    }
    /// Unknown probe characters become the bindings in physical 1, 2, 3 order.
    pub fn custom_shift_digits(&self) -> Option<[char; 3]> {
        if self.candidates().next().is_some() {
            return None;
        }
        match self.observed.as_slice() {
            [two, three, one] => Some([*one, *two, *three]),
            _ => None,
        }
    }
    pub fn prompt_text(&self, lang: UiLang) -> &'static str {
        let (en, ru) = PROMPTS[self.observed.len()];
        lang.tr(en, ru)
    }
}

#[derive(Debug)]
pub struct EffectiveLayoutMap {
    layouts: Vec<&'static KeyboardLayoutSpec>,
    custom: Option<[char; 3]>,
}
pub(super) fn shifted_symbol(layout: &str, c: char) -> Option<u8> {
    let symbols = match layout {
        "us" => "!@#$%^&*()",
        "ru" => r#"!"№;%:?*()"#,
        _ => return None,
    };
    symbols
        .chars()
        .position(|v| v == c)
        .map(|i| ((i + 1) % 10) as u8)
}
impl EffectiveLayoutMap {
    pub fn from_ids(ids: &[String], custom: Option<[char; 3]>) -> Self {
        let mut layouts: Vec<_> = ids
            .iter()
            .filter_map(|id| BUILTIN_LAYOUTS.iter().find(|l| l.id == id))
            .collect();
        if layouts.is_empty() {
            layouts.push(&BUILTIN_LAYOUTS[0]);
        }
        Self { layouts, custom }
    }
    pub fn resolve_shift_digit(&self, c: char) -> Option<u8> {
        self.custom
            .iter()
            .chain(self.layouts.iter().map(|l| &l.shift_digits))
            .find_map(|chars| chars.iter().position(|v| *v == c).map(|i| (i + 1) as u8))
            .or_else(|| self.layouts.iter().find_map(|l| shifted_symbol(l.id, c)))
    }
    pub fn detect_foreign_shift_punctuation(
        &self,
        c: char,
        hint_already_dismissed: bool,
        physical_supported: bool,
    ) -> bool {
        !physical_supported
            && !hint_already_dismissed
            && ['"', '№', '§', '£', '=', '&', 'é'].contains(&c)
            && self.resolve_shift_digit(c).is_none()
    }
    pub fn badge_for_subtab(&self, tab: u8) -> String {
        if !(1..=3).contains(&tab) {
            return String::new();
        }
        let index = usize::from(tab - 1);
        if let Some(custom) = self.custom {
            return custom[index].to_string();
        }
        if let Some(layout) = self.layouts.first()
            && layout.digits_require_shift
        {
            return layout.shift_digits[index].to_string();
        }
        format!("⇧{tab}")
    }
}
