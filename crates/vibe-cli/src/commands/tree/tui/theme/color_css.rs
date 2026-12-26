#![deny(unsafe_code)]
//! Data-only paint values: no CSS substitution or contextual colors.
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
const NAMES: &str = "aliceblue antiquewhite aqua aquamarine azure beige bisque black blanchedalmond blue blueviolet brown burlywood cadetblue chartreuse chocolate coral cornflowerblue cornsilk crimson cyan darkblue darkcyan darkgoldenrod darkgray darkgreen darkgrey darkkhaki darkmagenta darkolivegreen darkorange darkorchid darkred darksalmon darkseagreen darkslateblue darkslategray darkslategrey darkturquoise darkviolet deeppink deepskyblue dimgray dimgrey dodgerblue firebrick floralwhite forestgreen fuchsia gainsboro ghostwhite gold goldenrod gray green greenyellow grey honeydew hotpink indianred indigo ivory khaki lavender lavenderblush lawngreen lemonchiffon lightblue lightcoral lightcyan lightgoldenrodyellow lightgray lightgreen lightgrey lightpink lightsalmon lightseagreen lightskyblue lightslategray lightslategrey lightsteelblue lightyellow lime limegreen linen magenta maroon mediumaquamarine mediumblue mediumorchid mediumpurple mediumseagreen mediumslateblue mediumspringgreen mediumturquoise mediumvioletred midnightblue mintcream mistyrose moccasin navajowhite navy oldlace olive olivedrab orange orangered orchid palegoldenrod palegreen paleturquoise palevioletred papayawhip peachpuff peru pink plum powderblue purple rebeccapurple red rosybrown royalblue saddlebrown salmon sandybrown seagreen seashell sienna silver skyblue slateblue slategray slategrey snow springgreen steelblue tan teal thistle tomato transparent turquoise violet wheat white whitesmoke yellow yellowgreen";
const SPACES: &str = "srgb srgb-linear display-p3 display-p3-linear a98-rgb prophoto-rgb rec2020 xyz xyz-d50 xyz-d65";
fn number(s: &str) -> Option<f64> {
    if s.ends_with('.') || s.contains(".e") {
        return None;
    }
    s.parse::<f64>().ok().filter(|n| n.is_finite())
}
fn channel(s: &str) -> bool {
    number(s.strip_suffix('%').unwrap_or(s)).is_some()
}
fn hue(s: &str) -> bool {
    ["grad", "rad", "turn", "deg", ""]
        .iter()
        .any(|u| s.strip_suffix(u).and_then(number).is_some())
}
fn mix(body: &str) -> Option<bool> {
    let mut depth = 0u32;
    let mut parts = vec![];
    let mut start = 0;
    for (i, c) in body.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.checked_sub(1)?,
            ',' if depth == 0 => {
                parts.push(body[start..i].trim());
                start = i + 1
            }
            _ => {}
        }
    }
    parts.push(body[start..].trim());
    let [method, a, b] = parts.as_slice() else {
        return None;
    };
    let words: Vec<_> = method.split_whitespace().collect();
    let ["in", space, rest @ ..] = words.as_slice() else {
        return None;
    };
    let polar = matches!(*space, "hsl" | "hwb" | "lch" | "oklch");
    if !polar
        && !matches!(*space, "lab" | "oklab")
        && !SPACES.split_whitespace().any(|v| v == *space)
    {
        return None;
    }
    if !rest.is_empty()
        && !(polar
            && matches!(
                rest,
                ["shorter" | "longer" | "increasing" | "decreasing", "hue"]
            ))
    {
        return None;
    }
    fn stop(s: &str) -> Option<f64> {
        let (paint, w) = if let Some((p, w)) = s.rsplit_once(' ').filter(|(_, w)| w.ends_with('%'))
        {
            (p.trim(), number(w.strip_suffix('%')?)?)
        } else if let Some((w, p)) = s.split_once(' ').filter(|(w, _)| w.ends_with('%')) {
            (p.trim(), number(w.strip_suffix('%')?)?)
        } else {
            (s, 100.)
        };
        ((0.0..=100.).contains(&w) && valid(paint)).then_some(w)
    }
    Some(stop(a)? + stop(b)? > 0.)
}
fn valid(s: &str) -> bool {
    if let Some(h) = s.strip_prefix('#') {
        return matches!(h.len(), 3 | 4 | 6 | 8) && h.bytes().all(|b| b.is_ascii_hexdigit());
    }
    let Some((name, body)) = s.strip_suffix(')').and_then(|v| v.split_once('(')) else {
        return NAMES.split_whitespace().any(|v| v == s);
    };
    if name == "color-mix" {
        return mix(body) == Some(true);
    }
    let legacy = body.contains(',');
    let mut fields: Vec<_>;
    if legacy {
        if !matches!(name, "rgb" | "rgba" | "hsl" | "hsla") {
            return false;
        }
        fields = body.split(',').map(str::trim).collect();
        if fields.len() == 4 && !channel(fields.pop().unwrap_or_default()) {
            return false;
        }
    } else {
        let mut parts = body.split('/');
        fields = parts
            .next()
            .unwrap_or_default()
            .split_whitespace()
            .collect();
        if parts
            .next()
            .is_some_and(|a| a.trim() != "none" && !channel(a.trim()))
            || parts.next().is_some()
        {
            return false;
        }
    }
    if name == "color" {
        if fields.len() != 4 || !SPACES.split_whitespace().any(|v| v == fields[0]) {
            return false;
        }
        fields.remove(0);
    }
    fields.len() == 3
        && fields.iter().enumerate().all(|(i, &v)| {
            if !legacy && v == "none" {
                return true;
            }
            match name {
                "rgb" | "rgba" => {
                    channel(v) && (!legacy || v.ends_with('%') == fields[0].ends_with('%'))
                }
                "hsl" | "hsla" | "hwb" if i == 0 => hue(v),
                "hsl" | "hsla" | "hwb" => channel(v) && (!legacy || v.ends_with('%')),
                "lch" | "oklch" if i == 2 => hue(v),
                "lab" | "oklab" | "lch" | "oklch" | "color" => channel(v),
                _ => false,
            }
        })
        && matches!(
            name,
            "rgb" | "rgba" | "hsl" | "hsla" | "hwb" | "lab" | "oklab" | "lch" | "oklch" | "color"
        )
}
pub fn validate(value: &str) -> bool {
    value.len() <= 256
        && value.bytes().all(|b| (32..=126).contains(&b))
        && valid(&value.trim().to_ascii_lowercase())
}
#[derive(serde::Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Pack {
    pub name: String,
    pub palettes: BTreeMap<String, BTreeMap<String, String>>,
}
pub fn load(bytes: &[u8], pin: [u8; 32]) -> Result<Pack, &'static str> {
    if Sha256::digest(bytes)[..] != pin {
        return Err("theme digest mismatch");
    }
    let p: Pack = serde_json::from_slice(bytes).map_err(|_| "invalid theme manifest")?;
    if p.name.trim().is_empty()
        || p.palettes.is_empty()
        || p.palettes.iter().any(|(name, roles)| {
            name.trim().is_empty()
                || roles.is_empty()
                || roles
                    .iter()
                    .any(|(k, v)| k.trim().is_empty() || !validate(v))
        })
    {
        return Err("invalid theme palette");
    }
    Ok(p)
}
pub fn bundled() -> [Result<Pack, &'static str>; 2] {
    [
        load(
            br##"{
  "name": "GitHub Themes",
  "palettes": {
    "Light Default": {
      "background": "#ffffff",
      "foreground": "#1f2328",
      "border": "#d0d7de"
    },
    "Light High Contrast": {
      "background": "#ffffff",
      "foreground": "#0e1116",
      "border": "#57606a"
    },
    "Dark Default": {
      "background": "#0d1117",
      "foreground": "#e6edf3",
      "border": "#30363d"
    },
    "Dark High Contrast": {
      "background": "#0a0c10",
      "foreground": "#ffffff",
      "border": "#7a828e"
    },
    "Dark Dimmed": {
      "background": "#22272e",
      "foreground": "#adbac7",
      "border": "#444c56"
    }
  }
}"##,
            [
                48, 253, 159, 191, 99, 183, 133, 190, 117, 100, 249, 193, 96, 242, 237, 42, 214,
                122, 34, 247, 251, 173, 83, 172, 227, 105, 69, 32, 2, 96, 32, 190,
            ],
        ),
        load(
            br##"{
  "name": "VS Code Default Themes",
  "palettes": {
    "Dark+": {
      "background": "#1e1e1e",
      "foreground": "#d4d4d4",
      "border": "#454545"
    },
    "Dark Modern": {
      "background": "#1f1f1f",
      "foreground": "#cccccc",
      "border": "#2b2b2b"
    },
    "Light+": {
      "background": "#ffffff",
      "foreground": "#333333",
      "border": "#c8c8c8"
    },
    "Light Modern": {
      "background": "#ffffff",
      "foreground": "#3b3b3b",
      "border": "#e5e5e5"
    }
  }
}"##,
            [
                216, 92, 207, 249, 208, 0, 55, 155, 232, 44, 153, 165, 70, 250, 102, 146, 14, 23,
                10, 64, 243, 213, 216, 230, 57, 254, 233, 204, 102, 141, 61, 224,
            ],
        ),
    ]
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paints() {
        for v in [
            "#fff8",
            "REBECCAPURPLE",
            "rgb(2, 4, 8)",
            "hsl(.5turn 50% 20%)",
            "lab(20 30 -5)",
            "color(display-p3 1 0 .3)",
            "color-mix(in oklch, oklch(70% .1 40 / 80%) 30%, rgb(1,2,3))",
        ] {
            assert!(validate(v), "{v}")
        }
    }
    #[test]
    fn rejects() {
        for v in [
            "#abc;",
            "var(--x)",
            "currentcolor",
            "light-dark(red, blue)",
            "rgb(1,2%,3)",
            "lab(0 1 3rad)",
            "rgb(1. 0 0)",
            "rgb(1 2 3) red",
            "hsl(0foo 2% 2%)",
            "color-mix(in srgb, red 0%,blue 0%)",
            "url(x)",
            "blacK",
            "rgb(1 2 3\n)",
            "var(none none none)",
        ] {
            assert!(!validate(v), "{v}")
        }
    }
    #[test]
    fn pinned() {
        assert_eq!(bundled().map(|p| p.unwrap().palettes.len()), [5, 4]);
        let b = br##"{"name":"Dark","palettes":{"dim":{"border":"#fff"}}}"##;
        assert!(load(b, Sha256::digest(b).into()).is_ok());
        assert!(load(b, [0; 32]).is_err());
        assert!(load(b"{}", Sha256::digest(b"{}").into()).is_err())
    }
}
