#![deny(unsafe_code)]
use crate::term::Color;
use std::{
    collections::BTreeMap,
    io::{self, Read},
    path::Path,
};
#[derive(Default, Clone)]
pub enum Theme {
    #[default]
    TerminalDefault,
    Dark,
    Light,
    Imported(BTreeMap<String, Color>),
}
#[derive(Clone, Copy)]
pub enum Tier {
    T0,
    T1,
    T2,
    T3,
}
const ANSI: [u32; 16] = [
    0, 0x800000, 0x008000, 0x808000, 0x000080, 0x800080, 0x008080, 0xc0c0c0, 0x808080, 0xff0000,
    0x00ff00, 0xffff00, 0x0000ff, 0xff00ff, 0x00ffff, 0xffffff,
];
fn rgb(v: u32) -> Color {
    let [_, r, g, b] = v.to_be_bytes();
    Color::Rgb(r, g, b)
}
fn palette(i: u8) -> Color {
    match i {
        0..=15 => rgb(ANSI[i as usize]),
        16..=231 => {
            let v = i - 16;
            let f = |n: u8| [0, 95, 135, 175, 215, 255][n as usize];
            Color::Rgb(f(v / 36), f(v / 6 % 6), f(v % 6))
        }
        _ => {
            let v = 8 + (i - 232) * 10;
            Color::Rgb(v, v, v)
        }
    }
}
impl Theme {
    pub fn terminal_colors(light: bool) -> [[u8; 3]; 2] {
        let theme = if light { Self::Light } else { Self::Dark };
        [false, true].map(|bg| match theme.map(Color::Default, bg, Tier::T3) {
            Color::Rgb(r, g, b) => [r, g, b],
            _ => unreachable!("built-in themes have truecolor defaults"),
        })
    }
    pub fn map(&self, c: Color, background: bool, tier: Tier) -> Color {
        let mapped = match (self, c) {
            (Self::Dark, Color::Default) => rgb(if background { 0x101820 } else { 0xddeeff }),
            (Self::Light, Color::Default) => rgb(if background { 0xfafafa } else { 0x182028 }),
            (Self::Imported(p), _) => {
                let k = match c {
                    Color::Default => if background {
                        "background"
                    } else {
                        "foreground"
                    }
                    .to_owned(),
                    Color::Indexed(i) => format!("color{i}"),
                    _ => String::new(),
                };
                p.get(&k).copied().unwrap_or(c)
            }
            _ => c,
        };
        let max = match tier {
            Tier::T3 => return mapped,
            Tier::T2 => 255,
            Tier::T1 => 15,
            Tier::T0 => return Color::Default,
        };
        let target = match mapped {
            Color::Indexed(i) if i > max => palette(i),
            _ => mapped,
        };
        let Color::Rgb(r, g, b) = target else {
            return target;
        };
        let sq = |a: u8, b: u8| i32::from(a.abs_diff(b)).pow(2);
        Color::Indexed(
            (0..=max)
                .min_by_key(|i| match palette(*i) {
                    Color::Rgb(x, y, z) => sq(r, x) + sq(g, y) + sq(b, z),
                    _ => i32::MAX,
                })
                .unwrap_or(0),
        )
    }
}
pub struct Preview {
    colors: BTreeMap<String, Color>,
    pub unused: Vec<String>,
}
impl Preview {
    pub fn inspect(&self) -> Theme {
        Theme::Imported(self.colors.clone())
    }
    pub fn apply(self, slot: &mut Theme) {
        *slot = Theme::Imported(self.colors)
    }
}
/// Parse only literal palette keys. Never follow includes or evaluate theme directives.
pub fn preview(path: &Path) -> io::Result<Preview> {
    if !path.symlink_metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut text = String::new();
    std::fs::File::open(path)?
        .take(1_048_577)
        .read_to_string(&mut text)?;
    if text.len() > 1_048_576 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut out = Preview {
        colors: BTreeMap::new(),
        unused: vec![],
    };
    let mut offset = 0;
    for line in text.lines().take(16384) {
        let s = line.trim();
        if s.starts_with('#') || s.is_empty() {
            continue;
        }
        if s == "bright:" {
            offset = 8;
            continue;
        }
        if s == "normal:" {
            offset = 0;
            continue;
        }
        if s == "terminal_colors:" {
            continue;
        }
        let (key, value) = s.split_once(['=', ':', ' ', '\t']).unwrap_or((s, ""));
        let mut k = key.to_owned();
        let mut v = value.trim_start_matches([' ', ':', '=', '\t']);
        if key == "palette"
            && let Some((i, col)) = v.split_once('=')
        {
            k = format!("color{}", i.trim());
            v = col.trim()
        }
        if let Some(i) = [
            "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
        ]
        .iter()
        .position(|n| *n == key)
        {
            k = format!("color{}", i + offset)
        }
        let hex = v.trim_matches(['\'', '"']).trim_start_matches('#');
        if (matches!(k.as_str(), "foreground" | "background")
            || k.strip_prefix("color")
                .is_some_and(|n| n.parse::<u8>().is_ok()))
            && hex.len() == 6
            && let Ok(n) = u32::from_str_radix(hex, 16)
        {
            out.colors.insert(k, rgb(n));
        } else {
            out.unused
                .push(format!("{key}: не используется в терминальном интерфейсе"))
        }
    }
    if out.colors.is_empty() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(out)
}
#[test]
fn slots() {
    let f = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(f.path(),"palette = 1=#112233\nforeground #abcdef\nterminal_colors:\n  bright:\n    red: '#ffeedd'\nfont_size 12").unwrap();
    let p = preview(f.path()).unwrap();
    assert_eq!(p.unused.len(), 1);
    let mut t = Theme::default();
    assert_eq!(t.map(Color::Indexed(9), false, Tier::T3), Color::Indexed(9));
    p.apply(&mut t);
    assert_eq!(t.map(Color::Indexed(9), false, Tier::T3), rgb(0xffeedd));
    assert_eq!(t.map(rgb(0xff0000), false, Tier::T1), Color::Indexed(9))
}
