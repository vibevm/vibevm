//! Syntax themes are independent of the UI palette and rendering tier.

use super::{
    Palette, PaletteName, Rgb, Role, SyntaxToken, Tier, palettes, syntax, syntax_contrast, tier,
};
use crate::commands::tg_i18n::UiLang;
use ratatui_core::style::{Color, Style};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SyntaxTheme {
    #[default]
    FlatVibrant,
    SuperVibrant,
    Calm(PaletteName),
}

impl SyntaxTheme {
    pub const ALL: &'static [Self] = &[
        Self::FlatVibrant,
        Self::SuperVibrant,
        Self::Calm(PaletteName::MisanthropicDark),
        Self::Calm(PaletteName::MisanthropicLight),
        Self::Calm(PaletteName::RosePine),
        Self::Calm(PaletteName::Mocha),
        Self::Calm(PaletteName::Macchiato),
        Self::Calm(PaletteName::Frappe),
        Self::Calm(PaletteName::Latte),
        Self::Calm(PaletteName::Midnight),
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::FlatVibrant => "flat-vibrant",
            Self::SuperVibrant => "super-vibrant",
            Self::Calm(name) => name.label(),
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|theme| theme.id() == id)
    }

    pub fn parse_or_default(id: &str) -> Self {
        Self::from_id(id).unwrap_or_default()
    }

    pub fn label(self, lang: UiLang) -> &'static str {
        use PaletteName::*;
        match self {
            Self::FlatVibrant if matches!(lang, UiLang::Ru) => "Яркая",
            Self::SuperVibrant if matches!(lang, UiLang::Ru) => "Сверхъяркая",
            Self::FlatVibrant => "Flat Vibrant",
            Self::SuperVibrant => "Super Vibrant",
            Self::Calm(MisanthropicDark) => "Misanthropic Dark",
            Self::Calm(MisanthropicLight) => "Misanthropic Light",
            Self::Calm(RosePine) => "Rosé Pine",
            Self::Calm(Mocha) => "Catppuccin Mocha",
            Self::Calm(Macchiato) => "Catppuccin Macchiato",
            Self::Calm(Frappe) => "Catppuccin Frappé",
            Self::Calm(Latte) => "Catppuccin Latte",
            Self::Calm(Midnight) => "Midnight",
        }
    }

    pub(super) fn styles(self, ui: PaletteName, palette: &dyn Palette, tier: Tier) -> [Style; 16] {
        let light = palette.is_light();
        let tokens: [SyntaxToken; 16] = SyntaxToken::ALL.try_into().expect("16 syntax tokens");
        let colors = match tier {
            Tier::T0 => [Color::Reset; 16],
            Tier::T1 => tokens.map(|token| match self {
                Self::Calm(_) => tier::syntax_ansi_16(token, light),
                _ => tier::vibrant_syntax_ansi_16(token, light),
            }),
            Tier::T2 | Tier::T3 => {
                let bg = palette.role(Role::Surface0);
                let raw = match self {
                    Self::Calm(source) => {
                        let source = palettes::resolve(source);
                        tokens.map(|token| syntax::default_syntax_rgb(&*source, token))
                    }
                    _ => {
                        let column =
                            2 * usize::from(light) + usize::from(self == Self::SuperVibrant);
                        tokens.map(|token| vibrant_rgb(token, column, palette))
                    }
                };
                let floors = tokens.map(|token| {
                    if self == Self::Calm(ui) {
                        3.0
                    } else if token == SyntaxToken::Comment {
                        3.6
                    } else {
                        4.5
                    }
                });
                let rgb =
                    std::array::from_fn(|i| syntax_contrast::clamp(raw[i], bg, light, floors[i]));
                if tier == Tier::T2 {
                    syntax_contrast::project_256(rgb, bg, floors)
                } else {
                    rgb.map(|Rgb(r, g, b)| Color::Rgb(r, g, b))
                }
            }
        };
        tokens.map(|token| {
            let modifiers = if tier == Tier::T0 {
                syntax::t0_modifiers(token)
            } else {
                syntax::syntax_modifiers(token)
            };
            Style::new()
                .fg(colors[token.index()])
                .add_modifier(modifiers)
        })
    }
}

// Columns: dark Flat, dark Super, light Flat, light Super.
fn vibrant_rgb(token: SyntaxToken, column: usize, palette: &dyn Palette) -> Rgb {
    use SyntaxToken::*;
    let shades = match token {
        Keyword | Tag => [0xf59ac5, 0xff66c3, 0x9b336c, 0xba027a],
        Type => [0x73cff1, 0x2ee2ff, 0x066d8e, 0x066d8e],
        Function | Heading => [0xe0c572, 0xfbdf12, 0x7a6001, 0x7d6201],
        Method => [0xc7ce89, 0xd8f05f, 0x656818, 0x676c05],
        String => [0x96d089, 0x79f343, 0x327122, 0x227403],
        Number | Constant => [0xc5aaf7, 0xb58ffe, 0x6f47a7, 0x7313d5],
        Attribute => [0xf5a574, 0xfea24e, 0x9b4e01, 0xa75001],
        Escape => [0x77dac2, 0x3bf5c4, 0x04715a, 0x047258],
        Link => [0x8fb9f7, 0x66afff, 0x215db3, 0x0650da],
        Comment => [0x8e8d9e, 0x948dab, 0x6b6a7a, 0x6e6686],
        Operator => [0xe2bbcc, 0xf8a7d3, 0x6b4a59, 0x8d4369],
        Punctuation => [0xb0aea7, 0xc1bdb3, 0x605d57, 0x57554f],
        Variable => return palette.role(Role::Text),
    };
    Rgb::hex(shades[column])
}
