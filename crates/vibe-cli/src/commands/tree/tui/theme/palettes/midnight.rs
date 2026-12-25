#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#palette-tokens");

use super::{Palette, Rgb, Role};

/// Classic Midnight Commander blue panels and cyan cursor.
pub struct Midnight;

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#palette-tokens"
)]
impl Palette for Midnight {
    fn name(&self) -> &'static str {
        "midnight"
    }
    fn is_light(&self) -> bool {
        false
    }

    fn role(&self, role: Role) -> Rgb {
        match role {
            Role::Base => Rgb::hex(0x000087),
            Role::Surface0 | Role::Paper => Rgb::hex(0x102a6c),
            Role::Surface1 | Role::ButtonOff => Rgb::hex(0x1e3f8a),
            Role::Muted | Role::Border => Rgb::hex(0x8cb8e6),
            Role::Subtext => Rgb::hex(0xc8e1ff),
            Role::Text => Rgb::hex(0xf5faff),
            Role::Accent | Role::Selection | Role::ButtonOn => Rgb::hex(0x00bed6),
            Role::Love => Rgb::hex(0xff6b7a),
            Role::Iris => Rgb(175, 175, 255),
            Role::Gold => Rgb::hex(0xffe650),
            Role::Foam => Rgb::hex(0x6ef08c),
            Role::Rose => Rgb::hex(0xf0a8ff),
            Role::VibeOrange => self.rainbow()[1],
        }
    }

    fn rainbow(&self) -> &[Rgb; 8] {
        const SLOTS: [Rgb; 8] = [
            Rgb::hex(0xff7b89),
            Rgb::hex(0xffa657),
            Rgb::hex(0xe8d44d),
            Rgb::hex(0x66db84),
            Rgb::hex(0x4bd0e5),
            Rgb::hex(0x82b8ff),
            Rgb::hex(0xc79bff),
            Rgb::hex(0xff94d2),
        ];
        &SLOTS
    }
}
