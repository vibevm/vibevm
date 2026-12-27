#![deny(unsafe_code)]
//! Inspect only the outer element. Never resolve DTD entities or resources.
fn element(mut s: &str) -> Option<&str> {
    loop {
        s = s.trim_start().strip_prefix('<')?;
        if let Some(rest) = s.strip_prefix("!--") {
            s = rest.split_once("-->")?.1;
            continue;
        }
        if let Some(rest) = s.strip_prefix('?') {
            s = rest.split_once("?>")?.1;
            continue;
        }
        let mut depth = 0;
        let mut pos = 0;
        while pos < s.len() {
            match s.as_bytes()[pos] {
                b'\'' | b'"' => {
                    let q = s.as_bytes()[pos];
                    pos += 1;
                    pos += s.as_bytes()[pos..].iter().position(|&b| b == q)?
                }
                b'<' if s[pos..].starts_with("<!--") => pos += s[pos..].find("-->")? + 2,
                b'[' => depth += 1,
                b']' => depth -= 1,
                b'>' if depth == 0 => break,
                _ => {}
            }
            pos += 1
        }
        let tag = s.get(..pos)?;
        s = s.get(pos + 1..)?;
        if !tag.starts_with("!DOCTYPE") {
            return Some(tag);
        }
    }
}
fn unit(s: &str) -> Option<f64> {
    let i = s.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(s.len());
    let n = s[..i].trim().parse::<f64>().ok()?;
    let scale = match &s[i..] {
        "" | "px" => 1.,
        "pt" => 96. / 72.,
        "pc" => 16.,
        "in" => 96.,
        "cm" => 96. / 2.54,
        "mm" => 96. / 25.4,
        "q" => 96. / 101.6,
        _ => return None,
    };
    Some(n * scale)
}
pub fn intrinsic(data: &[u8]) -> Option<(f64, f64)> {
    let source = std::str::from_utf8(data).ok()?;
    if source.contains('\0') {
        return None;
    }
    let tag = element(source)?.trim_end_matches('/');
    let (name, mut attrs) = tag.split_once(char::is_whitespace)?;
    if name.rsplit(':').next()? != "svg" {
        return None;
    }
    let (mut w, mut h, mut view) = (None, None, None);
    while !attrs.trim().is_empty() {
        let (k, v) = attrs.split_once('=')?;
        let v = v.trim_start();
        let q = v.chars().next()?;
        if !matches!(q, '\'' | '"') {
            return None;
        }
        let (value, rest) = v[1..].split_once(q)?;
        attrs = rest;
        match k.trim() {
            "width" => w = unit(value),
            "height" => h = unit(value),
            "viewBox" => {
                let nums: Vec<f64> = value
                    .split(|c: char| c.is_ascii_whitespace() || c == ',')
                    .filter(|v| !v.is_empty())
                    .map(str::parse)
                    .collect::<Result<_, _>>()
                    .ok()?;
                if let [_, _, a, b] = nums[..]
                    && a > 0.
                    && b > 0.
                {
                    view = Some((a, b))
                }
            }
            _ => {}
        }
    }
    let (x, y) = match (w, h, view) {
        (Some(a), Some(b), _) => (a, b),
        (Some(a), None, Some((x, y))) => (a, a * y / x),
        (None, Some(b), Some((x, y))) => (b * x / y, b),
        (None, None, Some(pair)) => pair,
        _ => return None,
    };
    (x.is_finite() && y.is_finite() && x > 0. && y > 0.).then_some((x, y))
}
