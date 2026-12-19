//! Diff surfaces and signs use explicit xterm inks so dark tints survive projection.
#![deny(unsafe_code)]

use super::roles::Ink;
use super::{
    Color, Modifier, PaletteName, Rgb, Style, SyntaxTheme, SyntaxToken, Theme, Tier, contrast,
    projected_rgb, syntax_contrast,
};

struct DiffInks {
    added: Ink,
    word_added: Ink,
    removed: Ink,
    word_removed: Ink,
    modified: Ink,
    word_modified: Ink,
    conflict: Ink,
    header: Ink,
    plus: Ink,
    minus: Ink,
    change: Ink,
    alert: Ink,
}

impl PaletteName {
    #[rustfmt::skip]
    fn diff_inks(self) -> DiffInks {
        use PaletteName::*;
        let [added, word_added, removed, word_removed, modified, word_modified, conflict, header,
             plus, minus, change, alert] = match self {
            MisanthropicDark => [
                Ink(0x162b1f, 22), Ink(0x204730, 23), Ink(0x33181e, 52), Ink(0x57222d, 88),
                Ink(0x162436, 17), Ink(0x213b5c, 24), Ink(0x362812, 58), Ink(0x242320, 235),
                Ink(0x7ed49b, 114), Ink(0xffb2b6, 217), Ink(0x7ab4f5, 111), Ink(0xf0c25c, 221),
            ],
            MisanthropicLight => [
                Ink(0xe3f3e6, 194), Ink(0xc4e8cb, 157), Ink(0xf9e3e5, 224), Ink(0xf2c2c7, 217),
                Ink(0xe3edf8, 189), Ink(0xc2daf2, 153), Ink(0xf8ecd2, 230), Ink(0xeceae0, 254),
                Ink(0x1d6a3a, 22), Ink(0x761b24, 52), Ink(0x1e5599, 25), Ink(0x8a5600, 94),
            ],
            RosePine => [
                Ink(0x172b28, 22), Ink(0x214740, 23), Ink(0x361a26, 52), Ink(0x5c243a, 88),
                Ink(0x1a263d, 17), Ink(0x263d66, 24), Ink(0x382a18, 58), Ink(0x232033, 235),
                Ink(0x86d6be, 115), Ink(0xffb2ad, 217), Ink(0x6eb4ff, 75), Ink(0xf6c177, 222),
            ],
            Mocha => [
                Ink(0x1b3027, 22), Ink(0x264b3b, 23), Ink(0x381e28, 52), Ink(0x5c283b, 88),
                Ink(0x1e2a42, 17), Ink(0x2a4069, 24), Ink(0x3a2e1c, 58), Ink(0x2b2c3d, 236),
                Ink(0x94e2b8, 115), Ink(0xfa658e, 204), Ink(0x74b4fa, 75), Ink(0xf9e2af, 223),
            ],
            Macchiato => [
                Ink(0x1f352e, 22), Ink(0x2a4d41, 23), Ink(0x3d222d, 52), Ink(0x5e2c40, 88),
                Ink(0x212f4a, 17), Ink(0x2d446e, 24), Ink(0x3e3220, 58), Ink(0x31354a, 237),
                Ink(0x94dfba, 115), Ink(0xff719b, 204), Ink(0x78baff, 75), Ink(0xeed49f, 223),
            ],
            Frappe => [
                Ink(0x253b36, 22), Ink(0x2f524a, 23), Ink(0x452834, 52), Ink(0x613143, 88),
                Ink(0x273652, 17), Ink(0x334973, 19), Ink(0x453827, 53), Ink(0x3b3f54, 238),
                Ink(0x94dec0, 115), Ink(0xff809f, 210), Ink(0x82c4ff, 117), Ink(0xf0d296, 222),
            ],
            Latte => [
                Ink(0xdcf0df, 194), Ink(0xc4e5ca, 157), Ink(0xf7dce0, 225), Ink(0xf0c2c9, 224),
                Ink(0xdce7f7, 195), Ink(0xc2d6f2, 189), Ink(0xf5e8cc, 230), Ink(0xdce0e8, 253),
                Ink(0x176335, 22), Ink(0x913a0e, 89), Ink(0x1b5697, 24), Ink(0x855000, 94),
            ],
            Midnight => [
                Ink(0x00332b, 22), Ink(0x005245, 23), Ink(0x420a24, 52), Ink(0x6b123b, 88),
                Ink(0x2b126b, 54), Ink(0x441c9c, 55), Ink(0x3d3200, 58), Ink(0x102a6c, 19),
                Ink(0x6ef08c, 84), Ink(0xff7957, 209), Ink(0xc4b0ff, 183), Ink(0xffe650, 227),
            ],
        };
        DiffInks { added, word_added, removed, word_removed, modified, word_modified, conflict, header,
                   plus, minus, change, alert }
    }
}

impl Theme {
    pub(crate) fn diff_added_bg(&self) -> Color {
        self.ink(self.name.diff_inks().added, Color::Reset)
    }
    pub(crate) fn diff_word_added_bg(&self) -> Color {
        self.ink(self.name.diff_inks().word_added, Color::Reset)
    }
    pub(crate) fn diff_removed_bg(&self) -> Color {
        self.ink(self.name.diff_inks().removed, Color::Reset)
    }
    pub(crate) fn diff_word_removed_bg(&self) -> Color {
        self.ink(self.name.diff_inks().word_removed, Color::Reset)
    }
    pub(crate) fn diff_modified_bg(&self) -> Color {
        self.ink(self.name.diff_inks().modified, Color::Reset)
    }
    pub(crate) fn diff_word_modified_bg(&self) -> Color {
        self.ink(self.name.diff_inks().word_modified, Color::Reset)
    }
    pub(crate) fn diff_conflict_bg(&self) -> Color {
        self.ink(self.name.diff_inks().conflict, Color::Reset)
    }
    pub(crate) fn diff_hunk_header_bg(&self) -> Color {
        self.ink(self.name.diff_inks().header, Color::Reset)
    }

    pub(crate) fn diff_added_sign(&self) -> Style {
        Style::new().fg(self.ink(self.name.diff_inks().plus, Color::Green))
    }
    pub(crate) fn diff_removed_sign(&self) -> Style {
        Style::new().fg(self.ink(self.name.diff_inks().minus, Color::Red))
    }
    pub(crate) fn diff_modified_sign(&self) -> Style {
        let ansi = if self.is_light() {
            Color::Blue
        } else {
            Color::LightBlue
        };
        Style::new().fg(self.ink(self.name.diff_inks().change, ansi))
    }
    pub(crate) fn diff_conflict_sign(&self) -> Style {
        Style::new()
            .fg(self.ink(self.name.diff_inks().alert, Color::Yellow))
            .add_modifier(Modifier::BOLD)
    }
    pub(crate) fn diff_hunk_header(&self) -> Style {
        self.text()
            .bg(self.diff_hunk_header_bg())
            .add_modifier(Modifier::BOLD)
    }
    pub(crate) fn diff_fold(&self) -> Style {
        self.muted_text()
    }

    // Preserve the syntax foreground on rich tiers. Reserve reversal for the cursor.
    fn diff_word(&self, bg: Color, sign: Style, removed: bool) -> Style {
        match self.tier {
            Tier::T3 | Tier::T2 => Style::new().bg(bg),
            Tier::T1 => sign.bg(bg).add_modifier(
                Modifier::BOLD
                    | if removed {
                        Modifier::CROSSED_OUT
                    } else {
                        Modifier::UNDERLINED
                    },
            ),
            Tier::T0 => Style::new().add_modifier(if removed {
                Modifier::UNDERLINED
            } else {
                Modifier::BOLD
            }),
        }
    }
    pub(crate) fn diff_word_added(&self) -> Style {
        self.diff_word(self.diff_word_added_bg(), self.diff_added_sign(), false)
    }
    pub(crate) fn diff_word_removed(&self) -> Style {
        self.diff_word(self.diff_word_removed_bg(), self.diff_removed_sign(), true)
    }
    pub(crate) fn diff_word_modified(&self) -> Style {
        self.diff_word(
            self.diff_word_modified_bg(),
            self.diff_modified_sign(),
            false,
        )
    }

    pub(crate) fn diff_syntax_style(&self, token: SyntaxToken) -> Style {
        self.diff_syntax_styles[token.index()]
    }

    pub(super) fn prepare_diff_syntax(&mut self) {
        if self.tier < Tier::T2 {
            return;
        }
        // The brightest dark-theme tint (darkest on light themes) is generally
        // a word highlight, but xterm conflict 58 can be brighter than any word.
        let light = self.is_light();
        let pole = if light {
            Rgb(0, 0, 0)
        } else {
            Rgb(255, 255, 255)
        };
        let bg = [
            self.diff_word_added_bg(),
            self.diff_word_removed_bg(),
            self.diff_word_modified_bg(),
            self.diff_added_bg(),
            self.diff_removed_bg(),
            self.diff_modified_bg(),
            self.diff_conflict_bg(),
        ]
        .into_iter()
        .filter_map(projected_rgb)
        .min_by_key(|&c| contrast(c, pole).to_bits())
        .expect("rich tier diff backgrounds");
        let mut floors = if self.syntax_theme == SyntaxTheme::Calm(self.name) {
            [3.; 16]
        } else {
            [4.5; 16]
        };
        if self.syntax_theme != SyntaxTheme::Calm(self.name) {
            floors[SyntaxToken::Comment.index()] = 3.6;
        }
        let colors = std::array::from_fn(|i| {
            let fg = self.syntax_styles[i]
                .fg
                .and_then(projected_rgb)
                .expect("rich tier syntax foreground");
            syntax_contrast::clamp(fg, bg, light, floors[i])
        });
        let projected = if self.tier == Tier::T2 {
            syntax_contrast::project_256(colors, bg, floors)
        } else {
            colors.map(|Rgb(r, g, b)| Color::Rgb(r, g, b))
        };
        self.diff_syntax_styles = std::array::from_fn(|i| self.syntax_styles[i].fg(projected[i]));
    }
}
