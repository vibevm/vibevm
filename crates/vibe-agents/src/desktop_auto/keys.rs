#![deny(unsafe_code)]
use super::Error;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Mac,
    Windows,
    Linux,
}
pub fn shortcut(os: Os, keys: &str) -> Result<Option<&'static str>, Error> {
    static FORMAT: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"[\p{Cc}\p{Cf}\s]").unwrap());
    let clean = FORMAT
        .replace_all(keys, "")
        .to_lowercase()
        .replace('⌘', "cmd+")
        .replace('⌥', "alt+")
        .replace('⇧', "shift+")
        .replace('⌃', "ctrl+");
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut meta = false;
    let mut key = None;
    for part in clean.split('+').filter(|s| !s.is_empty()) {
        match part.trim_start_matches("xk_").trim_end_matches(
            ["_l", "_r"]
                .iter()
                .copied()
                .find(|s| part.ends_with(s))
                .unwrap_or(" "),
        ) {
            "cmd" | "command" | "win" | "windows" | "super" | "meta" | "logo" | "mod4" => {
                meta = true
            }
            "ctrl" | "control" | "ctl" => ctrl = true,
            "option" | "opt" | "alt" | "mod1" => alt = true,
            "shift" => shift = true,
            k => {
                if key.replace(k).is_some() {
                    return Err(Error::Invalid);
                }
            }
        }
    }
    let k = key
        .or_else(|| clean.ends_with('+').then_some("+"))
        .ok_or(Error::Invalid)?;
    if (ctrl || meta) && k == "v" || shift && matches!(k, "insert" | "ins" | "kp_insert") {
        return Err(Error::Blocked);
    }
    let esc = matches!(k, "esc" | "escape");
    let del = matches!(k, "del" | "delete" | "kp_delete");
    let effect = match os {
        Os::Mac if meta && ctrl && k == "q" => "lock screen",
        Os::Mac if meta && shift && k == "q" => "log out",
        Os::Mac if meta && alt && esc => "force quit",
        Os::Mac if meta && shift && (del || k == "backspace") => "empty trash",
        Os::Mac if meta && k == "q" => "quit app",
        Os::Windows | Os::Linux if alt && k == "f4" => "close app",
        Os::Windows | Os::Linux if meta && k == "l" => "lock screen",
        Os::Windows if ctrl && shift && esc => "task manager",
        Os::Linux
            if k.starts_with("xf86")
                || k.starts_with(|c: char| c.is_ascii_digit())
                || k.strip_prefix('u')
                    .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit())) =>
        {
            "system keysym"
        }
        Os::Linux
            if ctrl
                && alt
                && (del
                    || matches!(k, "backspace" | "l" | "l1" | "l2")
                    || k.strip_prefix('f')
                        .and_then(|f| f.parse::<u8>().ok())
                        .is_some_and(|i| (1..=12).contains(&i))) =>
        {
            "system session control"
        }
        Os::Linux if ctrl && k == "q" => "quit app",
        _ => return Ok(None),
    };
    Ok(Some(effect))
}
