#![deny(unsafe_code)]
use super::drops::Refusal;
use std::collections::BTreeSet;
#[derive(Default)]
pub struct SessionPaths(BTreeSet<String>);
impl SessionPaths {
    pub fn validate(
        &mut self,
        paths: &[String],
        trusted: bool,
        mut approve: impl FnMut(&str) -> bool,
    ) -> Result<(), Refusal> {
        if !trusted {
            return Err(Refusal::Untrusted);
        }
        if paths.len() > 256 {
            return Err(Refusal::TooManyPaths);
        }
        if paths.iter().map(String::len).sum::<usize>() > 262144 {
            return Err(Refusal::PathsTooLarge);
        }
        if paths.is_empty() || paths.iter().any(|s| s.is_empty() || s.contains('\0')) {
            return Err(Refusal::Invalid);
        }
        let mut approved = BTreeSet::new();
        for path in paths {
            if path.replace('\\', "/").starts_with("//") && !self.0.contains(path) {
                if !approve(path) {
                    return Err(Refusal::Denied);
                }
                approved.insert(path.clone());
            }
        }
        self.0.extend(approved);
        Ok(())
    }
}
pub fn wsl_path(path: &str, distro: &str) -> String {
    let normalized = path.replace('\\', "/");
    let translated = if let Some(unc) = normalized.strip_prefix("//") {
        let mut parts = unc.splitn(3, '/');
        let host = parts.next().unwrap_or_default();
        if !(host.eq_ignore_ascii_case("wsl.localhost") || host.eq_ignore_ascii_case("wsl$"))
            || !parts.next().is_some_and(|s| s.eq_ignore_ascii_case(distro))
        {
            return path.into();
        }
        format!("/{}", parts.next().unwrap_or_default())
    } else if let [drive, b':', b'/', ..] = normalized.as_bytes()
        && drive.is_ascii_alphabetic()
    {
        format!(
            "/mnt/{}/{}",
            drive.to_ascii_lowercase() as char,
            &normalized[3..]
        )
    } else {
        return path.into();
    };
    translated.replace('\u{f05c}', "\\")
}
pub fn escaped(path: &str, windows: bool) -> Option<String> {
    if path.contains('\0') {
        return None;
    }
    let controls = path.chars().any(|c| c.is_ascii_control());
    if windows {
        return (!controls).then(|| format!("\"{}\"", path.replace('"', "\"\"")));
    }
    if !controls {
        return Some(format!("'{}'", path.replace('\'', "'\\''")));
    }
    let mut out = String::from("$'");
    for c in path.chars() {
        match c {
            '\\' | '\'' => {
                out.push('\\');
                out.push(c)
            }
            c if c.is_ascii_control() => out.push_str(&format!("\\x{:02x}", c as u32)),
            _ => out.push(c),
        }
    }
    out.push('\'');
    Some(out)
}
pub fn terminal_paths(paths: &[String], windows: bool, distro: Option<&str>) -> String {
    paths
        .iter()
        .filter_map(|p| {
            let path = distro.map_or_else(|| p.clone(), |d| wsl_path(p, d));
            let quoted = escaped(&path, windows && distro.is_none())?;
            let ext = path.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
            Some(
                if matches!(
                    ext.as_deref(),
                    Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp")
                ) {
                    format!("\x1b[200~{quoted}\x1b[201~")
                } else {
                    quoted
                },
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}
#[test]
fn translation() {
    assert_eq!(
        wsl_path(r"\\wsl.localhost\Ubuntu\home\a", "ubuntu"),
        "/home/a"
    );
    let f = r"\\wsl$\Fedora\home";
    assert_eq!(wsl_path(f, "ubuntu"), f);
    assert_eq!(wsl_path("C:\\a\u{f05c}b", "u"), "/mnt/c/a\\b");
    assert_eq!(escaped("x\ny", false).unwrap(), "$'x\\x0ay'");
    assert_eq!(escaped("a\"b", true).unwrap(), "\"a\"\"b\"");
    assert!(escaped("x\ny", true).is_none());
}
#[test]
fn approvals() {
    let mut s = SessionPaths::default();
    let p = [r"\\host\share".to_owned()];
    assert_eq!(s.validate(&p, true, |_| false), Err(Refusal::Denied));
    s.validate(&p, true, |_| true).unwrap();
    s.validate(&p, true, |_| panic!()).unwrap();
    assert_eq!(
        s.validate(&vec!["a".into(); 257], true, |_| true),
        Err(Refusal::TooManyPaths)
    );
}
