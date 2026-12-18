//! Stable family foregrounds, independent of syntax and legacy worktree shades.
#![deny(unsafe_code)]

use super::{Color, PaletteName, Rgb, Theme, Tier};

impl Theme {
    #[rustfmt::skip]
    pub(crate) fn family_slots(&self) -> [Color; 8] {
        use PaletteName::*;
        match self.tier {
            Tier::T3 => match self.name {
                MisanthropicDark => [0xb9a36f,0x7fb5a8,0x93acd0,0xb58fb5,0xa3a28b,0x84a5f2,0xd5ecff,0x85bf78],
                MisanthropicLight => [0x6f6217,0x465999,0x174642,0x2a2330,0x646464,0x24683a,0x2f6f6d,0x135672],
                RosePine | Mocha | Macchiato => [0xb9a36f,0x7dc9e7,0x91e8b3,0xdcdad4,0x7fb5a8,0xcfd479,0x85bf78,0xb2f88e],
                Frappe => [0xb9a36f,0x7dc9e7,0x91e8b3,0xf3f2db,0x7fb5a8,0xcfd479,0x85bf78,0xb2f88e],
                Latte => [0x6f6217,0x303652,0x2f6f6d,0x2a3c22,0x646464,0x24683a,0x476e00,0x262f35],
                Midnight => [0xb9a36f,0x91e8b3,0xdcdad4,0xcfd479,0x85bf78,0xb2f88e,0xa3a28b,0xe8cb75],
            }.map(|hex| { let Rgb(r,g,b) = Rgb::hex(hex); Color::Rgb(r,g,b) }),
            Tier::T2 => match self.name {
                MisanthropicDark => [144,99,45,189,46,32,43,220],
                MisanthropicLight => [58,21,16,23,60,28,238,63],
                RosePine => [179,69,51,82,102,72,38,230],
                Mocha => [143,39,50,231,82,246,35,37],
                Macchiato => [143,39,50,231,82,35,37,226],
                Frappe => [142,75,50,82,109,226,195,151],
                Latte => [58,19,16,23,242,53,22,237],
                Midnight => [179,201,50,34,147,190,230,47],
            }.map(Color::Indexed),
            Tier::T1 => std::array::from_fn(|i| [Color::Green, Color::Cyan, Color::Blue, Color::Gray][i % 4]),
            Tier::T0 => [Color::Reset; 8],
        }
    }

    pub(crate) fn family_slot(&self, slot: usize) -> Color {
        self.family_slots()[slot % 8]
    }

    pub(crate) fn graph_lane(&self, lane: usize) -> Color {
        self.family_slot(lane % 7)
    }
}
