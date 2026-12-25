#![deny(unsafe_code)]
//! Warm editorial light and dark palettes.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#palette-tokens");

use super::{Palette, Rgb, Role};

/// Warm parchment palette.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct MisanthropicLight;
/// Warm obsidian palette.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct MisanthropicDark;

fn color(role: Role, colors: [Rgb; 13]) -> Rgb {
    match role {
        Role::Base => colors[0],
        Role::Surface0 | Role::Paper => colors[1],
        Role::Surface1 | Role::ButtonOff => colors[2],
        Role::Muted | Role::Border => colors[3],
        Role::Subtext => colors[4],
        Role::Text => colors[5],
        Role::Accent | Role::Selection | Role::ButtonOn => colors[6],
        Role::Love => colors[7],
        Role::Iris => colors[12],
        Role::Gold => colors[8],
        Role::Foam => colors[9],
        Role::Rose => colors[10],
        Role::VibeOrange => colors[11],
    }
}

const LIGHT: [Rgb; 13] = [
    Rgb(250, 249, 245),
    Rgb(240, 238, 230),
    Rgb(229, 226, 215),
    Rgb(135, 133, 126),
    Rgb(94, 93, 89),
    Rgb(20, 20, 19),
    Rgb(193, 95, 60),
    Rgb(181, 51, 51),
    Rgb(166, 109, 31),
    Rgb(47, 111, 109),
    Rgb(217, 119, 87),
    Rgb::hex(0x9e501e),
    Rgb(55, 0, 175),
];
const DARK: [Rgb; 13] = [
    Rgb(20, 20, 19),
    Rgb(34, 33, 30),
    Rgb(50, 48, 43),
    Rgb(148, 144, 134),
    Rgb(194, 190, 178),
    Rgb(250, 249, 245),
    Rgb(217, 119, 87),
    Rgb(224, 108, 101),
    Rgb(229, 181, 103),
    Rgb(127, 181, 168),
    Rgb(232, 155, 126),
    Rgb::hex(0xe7a269),
    Rgb(175, 175, 255),
];

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#palette-tokens"
)]
impl Palette for MisanthropicLight {
    fn rainbow(&self) -> &[Rgb; 8] {
        const SLOTS: [Rgb; 8] = [
            Rgb::hex(0xaa3a37),
            Rgb::hex(0x9e501e),
            Rgb::hex(0x6a721f),
            Rgb::hex(0x327452),
            Rgb::hex(0x256e7a),
            Rgb::hex(0x455e98),
            Rgb::hex(0x764c91),
            Rgb::hex(0xa73e69),
        ];
        &SLOTS
    }

    fn role(&self, role: Role) -> Rgb {
        color(role, LIGHT)
    }
    fn is_light(&self) -> bool {
        true
    }
    fn name(&self) -> &'static str {
        "misanthropic-light"
    }
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#palette-tokens"
)]
impl Palette for MisanthropicDark {
    fn rainbow(&self) -> &[Rgb; 8] {
        const SLOTS: [Rgb; 8] = [
            Rgb::hex(0xe98276),
            Rgb::hex(0xe7a269),
            Rgb::hex(0xc3ca7c),
            Rgb::hex(0x82b99b),
            Rgb::hex(0x87c1c7),
            Rgb::hex(0x98aae0),
            Rgb::hex(0xbb9bd2),
            Rgb::hex(0xdf96b5),
        ];
        &SLOTS
    }

    fn role(&self, role: Role) -> Rgb {
        color(role, DARK)
    }
    fn is_light(&self) -> bool {
        false
    }
    fn name(&self) -> &'static str {
        "misanthropic-dark"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_values_and_aliases() {
        let roles = [
            Role::Base,
            Role::Surface0,
            Role::Surface1,
            Role::Muted,
            Role::Subtext,
            Role::Text,
            Role::Accent,
            Role::Love,
            Role::Gold,
            Role::Foam,
            Role::Rose,
            Role::VibeOrange,
            Role::Iris,
        ];
        for (palette, expected) in [
            (&MisanthropicLight as &dyn Palette, LIGHT),
            (&MisanthropicDark as &dyn Palette, DARK),
        ] {
            for (role, rgb) in roles.into_iter().zip(expected) {
                assert_eq!(palette.role(role), rgb);
            }
            for (derived, base) in [
                (Role::Selection, Role::Accent),
                (Role::Border, Role::Muted),
                (Role::Paper, Role::Surface0),
                (Role::ButtonOn, Role::Accent),
                (Role::ButtonOff, Role::Surface1),
            ] {
                assert_eq!(palette.role(derived), palette.role(base));
            }
        }
    }
}
