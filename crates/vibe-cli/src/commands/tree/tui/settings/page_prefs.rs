#![deny(unsafe_code)]
//! Sheet-and-text preferences shared by every editor that uses the editor
//! chrome layer (Markdown, source code, later the structural editors): page
//! padding, paragraph spacing, the scroll safety band, soft wrap and special
//! characters. They are not part of any appearance preset.

use vibe_settings::{
    resolver::ResolvedPrefs,
    schema::{KeyMeta, KeyType, Schema, SchemaError, Scope},
};

pub const PAGE_PADDING_LEFT: &str = "vibe.editor.page.padding-left";
pub const PAGE_SIZE_LOCK: &str = "vibe.editor.page.size-lock";
pub const PAGE_SHEET_LEFT_OFFSET: &str = "vibe.editor.page.sheet-left-offset";
pub const PAGE_SHEET_RIGHT_OFFSET: &str = "vibe.editor.page.sheet-right-offset";

// Keep wire names, parsers and schema defaults in one declaration.
macro_rules! shell_options {
 ($($field:ident: $ty:ident, $key:literal, $description:literal, $default:expr, {$($variant:ident => $wire:literal),+};)+) => {
 $(#[derive(Debug,Clone,Copy,PartialEq,Eq)]
 pub enum $ty { $($variant),+ }
 impl $ty {
 pub fn label(self)-> &'static str { match self { $(Self::$variant => $wire),+ } }
 pub fn parse(value:&str)->Option<Self>{match value {$($wire=>Some(Self::$variant),)+ _=>None}}
 })+
 #[derive(Debug,Clone,Copy,PartialEq,Eq)]
 pub struct ShellAppearancePrefs { $(pub $field:$ty),+ }
 impl Default for ShellAppearancePrefs {fn default()->Self {Self { $($field:$default),+ }}}
 impl ShellAppearancePrefs {
 fn read(prefs:&ResolvedPrefs)->Self { Self { $($field:prefs.get(concat!("vibe.editor.shell.",$key)).and_then(toml::Value::as_str).and_then($ty::parse).unwrap_or($default)),+ } }
 fn register(schema:&mut Schema)->Result<(),SchemaError>{
 let d=Self::default();
 $(schema.register(KeyMeta::new(concat!("vibe.editor.shell.",$key),KeyType::String,Scope::User,$description)?.with_default(d.$field.label().into()))?;)+
 Ok(())
 }
 }
 };
}
shell_options! {
 ribbon: RibbonMode,"ribbon","Ribbon / Лента",RibbonMode::Full,{Full=>"full",Compact=>"compact",Tabs=>"tabs",Hidden=>"hidden"};
 ruler: RulerMode,"ruler","Ruler / Линейка",RulerMode::Full,{Off=>"off",Thin=>"thin",Full=>"full"};
 status_bar: StatusBarMode,"status-bar","Status bar / Строка состояния",StatusBarMode::Word,{Word=>"word",Quiet=>"quiet"};
 keytips: KeyTipsMode,"keytips","Key tips / Подсказки клавиш",KeyTipsMode::Tabs,{OnEntry=>"on-entry",Tabs=>"tabs",Always=>"always"};
 icons: IconSet,"icons","Icons / Значки",if cfg!(windows){IconSet::Simple}else{IconSet::Full},{Full=>"full",Simple=>"simple"};
 ambiguous_width: AmbiguousWidth,"ambiguous-width","Ambiguous width / Неоднозначная ширина",AmbiguousWidth::Auto,{Auto=>"auto",Narrow=>"narrow",Wide=>"wide"};
 macos_option_as_alt: MacosOptionAsAlt,"macos-option-as-alt","Option as Alt / Option на macOS как Alt",MacosOptionAsAlt::Auto,{Auto=>"auto",Yes=>"yes",No=>"no"};
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppearancePreset {
    Word,
    Minimum,
    Keyboard,
    Custom,
}
impl AppearancePreset {
    pub fn from_shell_prefs(p: &ShellAppearancePrefs) -> Self {
        [Self::Word, Self::Minimum, Self::Keyboard]
            .into_iter()
            .find(|v| v.apply_values() == (p.ribbon, p.ruler, p.status_bar, p.keytips))
            .unwrap_or(Self::Custom)
    }
    /// Custom is a derived label, not a selectable preset. Ignore it on apply.
    pub fn apply_values(self) -> (RibbonMode, RulerMode, StatusBarMode, KeyTipsMode) {
        match self {
            Self::Word => (
                RibbonMode::Full,
                RulerMode::Full,
                StatusBarMode::Word,
                KeyTipsMode::Tabs,
            ),
            Self::Minimum => (
                RibbonMode::Tabs,
                RulerMode::Thin,
                StatusBarMode::Quiet,
                KeyTipsMode::OnEntry,
            ),
            Self::Keyboard => (
                RibbonMode::Compact,
                RulerMode::Thin,
                StatusBarMode::Word,
                KeyTipsMode::Always,
            ),
            Self::Custom => (
                RibbonMode::Hidden,
                RulerMode::Off,
                StatusBarMode::Quiet,
                KeyTipsMode::OnEntry,
            ),
        }
    }
}
pub const PAGE_PADDING_RIGHT: &str = "vibe.editor.page.padding-right";
pub const PAGE_PADDING_TOP: &str = "vibe.editor.page.padding-top";
pub const PAGE_PADDING_BOTTOM: &str = "vibe.editor.page.padding-bottom";
pub const PAGE_COMPACT: &str = "vibe.editor.page.compact";
pub const PAGE_HEADING_RHYTHM: &str = "vibe.editor.page.heading-rhythm";
pub const PAGE_PARAGRAPH_SPACING: &str = "vibe.editor.page.paragraph-spacing";
pub const PAGE_SCROLL_OFF: &str = "vibe.editor.page.scroll-off";
pub const PAGE_SCROLL_OFF_H: &str = "vibe.editor.page.scroll-off-horizontal";
pub const PAGE_SOFT_WRAP: &str = "agents.editor.word_wrap";
pub const PAGE_SPECIAL_CHARS: &str = "vibe.editor.page.special-chars";
pub const PAGE_CODE_WIDTH: &str = "vibe.editor.page.code-width";

/// Every page key, in Settings order.
pub const PAGE_KEYS: [&str; 15] = [
    PAGE_SHEET_LEFT_OFFSET,
    PAGE_SHEET_RIGHT_OFFSET,
    PAGE_SIZE_LOCK,
    PAGE_PADDING_LEFT,
    PAGE_PADDING_RIGHT,
    PAGE_PADDING_TOP,
    PAGE_PADDING_BOTTOM,
    PAGE_COMPACT,
    PAGE_PARAGRAPH_SPACING,
    PAGE_HEADING_RHYTHM,
    PAGE_SCROLL_OFF,
    PAGE_SCROLL_OFF_H,
    PAGE_SOFT_WRAP,
    PAGE_SPECIAL_CHARS,
    PAGE_CODE_WIDTH,
];

/// Show-special-characters level (Word ¶ Show/Hide, render-whitespace).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SpecialChars {
    #[default]
    Off,
    /// Tabs, hard breaks, no-break spaces, soft hyphens, zero-width characters.
    Important,
    /// Everything, including every space, line ends and wrap continuations.
    All,
}

impl SpecialChars {
    pub const OPTIONS: &'static [&'static str] = &["off", "important", "all"];
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Important => "important",
            Self::All => "all",
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "off" => Some(Self::Off),
            "important" => Some(Self::Important),
            "all" => Some(Self::All),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HeadingRhythm {
    #[default]
    Even,
    ByLevel,
}

/// The resolved page preferences. `compact` wins over padding and spacing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PagePrefs {
    pub padding_left: u16,
    pub padding_right: u16,
    pub padding_top: u16,
    pub padding_bottom: u16,
    pub sheet_left_offset: i16,
    pub sheet_right_offset: i16,
    pub size_lock: bool,
    pub shell: ShellAppearancePrefs,
    pub compact: bool,
    pub heading_rhythm: HeadingRhythm,
    pub paragraph_spacing: u16,
    pub scroll_off: u16,
    pub scroll_off_h: u16,
    pub soft_wrap: bool,
    pub special: SpecialChars,
    pub code_width: u16,
}

impl Default for PagePrefs {
    fn default() -> Self {
        Self {
            padding_left: 4,
            padding_right: 4,
            padding_top: 1,
            padding_bottom: 1,
            sheet_left_offset: 0,
            sheet_right_offset: 0,
            size_lock: true,
            shell: Default::default(),
            compact: false,
            paragraph_spacing: 1,
            heading_rhythm: HeadingRhythm::Even,
            scroll_off: 3,
            scroll_off_h: 8,
            soft_wrap: true,
            special: SpecialChars::Off,
            code_width: 100,
        }
    }
}

impl PagePrefs {
    /// `[left, right, top, bottom]` after «Компактный вид».
    #[must_use]
    pub fn padding(&self) -> [u16; 4] {
        if self.compact {
            return [0; 4];
        }
        [
            self.padding_left,
            self.padding_right,
            self.padding_top,
            self.padding_bottom,
        ]
    }
    /// Virtual rows between prose blocks after «Компактный вид».
    #[must_use]
    pub fn spacing(&self) -> u16 {
        if self.compact {
            0
        } else {
            self.paragraph_spacing
        }
    }
}

pub fn read_page_prefs(prefs: &ResolvedPrefs) -> PagePrefs {
    let d = PagePrefs::default();
    let int = |key, fallback: u16, max: i64| {
        prefs
            .get(key)
            .and_then(toml::Value::as_integer)
            .map_or(fallback, |v| v.clamp(0, max) as u16)
    };
    let flag = |key, fallback| {
        prefs
            .get(key)
            .and_then(toml::Value::as_bool)
            .unwrap_or(fallback)
    };
    let offset = |key| {
        prefs
            .get(key)
            .and_then(toml::Value::as_integer)
            .unwrap_or_default()
            .clamp(i16::MIN.into(), i16::MAX.into()) as i16
    };
    PagePrefs {
        sheet_left_offset: offset(PAGE_SHEET_LEFT_OFFSET),
        sheet_right_offset: offset(PAGE_SHEET_RIGHT_OFFSET),
        size_lock: flag(PAGE_SIZE_LOCK, d.size_lock),
        shell: ShellAppearancePrefs::read(prefs),
        padding_left: int(PAGE_PADDING_LEFT, d.padding_left, 16),
        padding_right: int(PAGE_PADDING_RIGHT, d.padding_right, 16),
        padding_top: int(PAGE_PADDING_TOP, d.padding_top, 4),
        padding_bottom: int(PAGE_PADDING_BOTTOM, d.padding_bottom, 4),
        compact: flag(PAGE_COMPACT, d.compact),
        paragraph_spacing: int(PAGE_PARAGRAPH_SPACING, d.paragraph_spacing, 2),
        heading_rhythm: match prefs.get(PAGE_HEADING_RHYTHM).and_then(toml::Value::as_str) {
            Some("by-level") => HeadingRhythm::ByLevel,
            _ => HeadingRhythm::Even,
        },
        scroll_off: int(PAGE_SCROLL_OFF, d.scroll_off, 10),
        scroll_off_h: int(PAGE_SCROLL_OFF_H, d.scroll_off_h, 20),
        soft_wrap: flag(PAGE_SOFT_WRAP, d.soft_wrap),
        special: prefs
            .get(PAGE_SPECIAL_CHARS)
            .and_then(toml::Value::as_str)
            .and_then(SpecialChars::parse)
            .unwrap_or_default(),
        code_width: int(PAGE_CODE_WIDTH, d.code_width, 200).max(40),
    }
}

pub(super) fn register(schema: &mut Schema) -> Result<(), SchemaError> {
    let d = PagePrefs::default();
    let int = |v: u16| toml::Value::Integer(i64::from(v));
    ShellAppearancePrefs::register(schema)?;
    for (key, ty, default, description) in [
        (
            PAGE_SHEET_LEFT_OFFSET,
            KeyType::Int,
            int(0),
            "Left edge offset / Левый край от центра",
        ),
        (
            PAGE_SHEET_RIGHT_OFFSET,
            KeyType::Int,
            int(0),
            "Right edge offset / Правый край от центра",
        ),
        (
            PAGE_SIZE_LOCK,
            KeyType::Bool,
            d.size_lock.into(),
            "Lock dimensions / Закрепить размеры",
        ),
        (
            PAGE_PADDING_LEFT,
            KeyType::Int,
            int(d.padding_left),
            "Page padding left (0..16) / Поле листа слева (0..16)",
        ),
        (
            PAGE_PADDING_RIGHT,
            KeyType::Int,
            int(d.padding_right),
            "Page padding right (0..16) / Поле листа справа (0..16)",
        ),
        (
            PAGE_PADDING_TOP,
            KeyType::Int,
            int(d.padding_top),
            "Page padding top (0..4) / Поле листа сверху (0..4)",
        ),
        (
            PAGE_PADDING_BOTTOM,
            KeyType::Int,
            int(d.padding_bottom),
            "Page padding bottom (0..4) / Поле листа снизу (0..4)",
        ),
        (
            PAGE_COMPACT,
            KeyType::Bool,
            d.compact.into(),
            "Compact view: no padding, no paragraph spacing / Компактный вид: без полей и интервала",
        ),
        (
            PAGE_PARAGRAPH_SPACING,
            KeyType::Int,
            int(d.paragraph_spacing),
            "Rows between paragraphs (0..2) / Интервал между блоками (0..2)",
        ),
        (
            PAGE_HEADING_RHYTHM,
            KeyType::String,
            "even".into(),
            "Heading rhythm / Ритм заголовков",
        ),
        (
            PAGE_SCROLL_OFF,
            KeyType::Int,
            int(d.scroll_off),
            "Scroll safety band, rows (0..10) / Запас прокрутки, строк (0..10)",
        ),
        (
            PAGE_SCROLL_OFF_H,
            KeyType::Int,
            int(d.scroll_off_h),
            "Horizontal scroll band, columns (0..20) / Запас прокрутки по горизонтали (0..20)",
        ),
        (
            PAGE_SOFT_WRAP,
            KeyType::Bool,
            d.soft_wrap.into(),
            "Soft wrap by words / Перенос по словам",
        ),
        (
            PAGE_SPECIAL_CHARS,
            KeyType::String,
            d.special.label().into(),
            "Special characters: off, important, all / Непечатаемые знаки: off, important, all",
        ),
        (
            PAGE_CODE_WIDTH,
            KeyType::Int,
            int(d.code_width),
            "Code sheet text width (40..200) / Ширина листа кода (40..200)",
        ),
    ] {
        schema.register(KeyMeta::new(key, ty, Scope::User, description)?.with_default(default))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use vibe_settings::{loader::load_all, resolver};

    fn resolve(dir: &std::path::Path) -> ResolvedPrefs {
        let schema = super::super::build_schema();
        let raw = load_all(
            &dir.join("settings.toml"),
            &dir.join("p.toml"),
            &dir.join("l.toml"),
        )
        .unwrap();
        resolver::resolve(raw, &schema, toml::Table::new(), toml::Table::new())
    }

    #[test]
    fn defaults_round_trip_and_compact_zeroes_air() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = read_page_prefs(&resolve(dir.path()));
        assert_eq!(prefs, PagePrefs::default());
        assert_eq!(prefs.padding(), [4, 4, 1, 1]);
        assert_eq!(prefs.spacing(), 1);
        let compact = PagePrefs {
            compact: true,
            ..prefs
        };
        assert_eq!((compact.padding(), compact.spacing()), ([0; 4], 0));
        for o in SpecialChars::OPTIONS {
            assert_eq!(SpecialChars::parse(o).unwrap().label(), *o);
        }
    }

    #[test]
    fn stored_values_are_read_and_clamped() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("settings.toml"),
            "agents.editor.word_wrap=false\n[vibe.editor.page]\npadding-left = 40\nscroll-off = 5\nspecial-chars = \"all\"\ncompact = true\n",
        )
        .unwrap();
        let prefs = read_page_prefs(&resolve(dir.path()));
        assert_eq!(prefs.padding_left, 16);
        assert_eq!(prefs.scroll_off, 5);
        assert!(!prefs.soft_wrap && prefs.compact);
        assert_eq!(prefs.special, SpecialChars::All);
        assert_eq!(prefs.padding(), [0; 4]);
    }
}

#[test]
fn presets_round_trip_and_custom_is_derived() {
    use AppearancePreset::*;
    let mut p = ShellAppearancePrefs::default();
    assert_eq!(AppearancePreset::from_shell_prefs(&p), Word);
    for preset in [Word, Minimum, Keyboard] {
        (p.ribbon, p.ruler, p.status_bar, p.keytips) = preset.apply_values();
        assert_eq!(AppearancePreset::from_shell_prefs(&p), preset);
    }
    p.ribbon = RibbonMode::Hidden;
    assert_eq!(AppearancePreset::from_shell_prefs(&p), Custom);
    assert_eq!(PAGE_KEYS.len(), 15);
}
