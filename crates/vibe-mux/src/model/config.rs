#![deny(unsafe_code)]
use crate::bus::parser;
use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

pub(crate) type Overrides = BTreeMap<String, BTreeMap<String, String>>;

const OPTIONS: &[(&str, &str)] = &[
    ("mouse", "on"),
    ("history-limit", "2000"),
    ("status", "on"),
    ("status-position", "bottom"),
    ("status-left", ""),
    ("status-right", ""),
    ("status-format[]", ""),
    ("mode-keys", "emacs"),
    ("synchronize-panes", "off"),
    ("escape-time", "10"),
    ("set-clipboard", "external"),
    ("focus-events", "off"),
    ("monitor-activity", "off"),
    ("monitor-silence", "0"),
    ("repeat-time", "500"),
    ("focus-follows-mouse", "off"),
    ("default-size", "80x24"),
    ("aggressive-resize", "off"),
    ("extended-keys", "off"),
    ("extended-keys-format", "xterm"),
    ("exit-empty", "on"),
    ("exit-unattached", "off"),
    ("automatic-rename", "on"),
    ("switch-mode-match-style", "reverse"),
    ("main-pane-width", "80"),
    ("main-pane-height", "24"),
    ("pane-border-status", "off"),
    ("allow-passthrough", "off"),
    ("base-index", "0"),
    ("window-size", "latest"),
    ("remain-on-exit", "off"),
];
pub fn list_all() -> impl Iterator<Item = (&'static str, &'static str)> {
    OPTIONS.iter().copied()
}
pub(crate) fn canonical(k: &str) -> &str {
    match k {
        "status-format" | "status-format[]" => "status-format[0]",
        _ => k,
    }
}
pub(crate) fn default_value(k: &str) -> Option<&'static str> {
    if matches!(
        k,
        "status-format[0]"
            | "status-format[1]"
            | "status-format[2]"
            | "status-format[3]"
            | "status-format[4]"
    ) {
        return Some("");
    }
    catalog().find(|x| x.0 == k).map(|x| x.1)
}
pub(crate) fn server(k: &str) -> bool {
    scope(k) == "-s"
}
pub(crate) fn window(k: &str) -> bool {
    matches!(scope(k), "-w" | "-p")
}
pub(crate) fn valid(k: &str, v: &str) -> bool {
    if v.chars().any(char::is_control) || v.len() > 8192 {
        return false;
    }
    match k {
        "remain-on-exit" => matches!(v, "on" | "off" | "failed" | "key" | "failed-key"),
        "base-index" => v.parse::<u32>().is_ok(),
        "allow-passthrough" => matches!(v, "off" | "on" | "all"),
        "window-size" => matches!(v, "latest" | "largest" | "smallest" | "manual"),
        "status" => matches!(v, "on" | "off" | "2" | "3" | "4" | "5"),
        "status-position" => matches!(v, "top" | "bottom"),
        "pane-border-status" => matches!(v, "top" | "bottom" | "off"),
        "mode-keys" => matches!(v, "vi" | "emacs"),
        "set-clipboard" => matches!(v, "on" | "off" | "external"),
        "extended-keys" => matches!(v, "on" | "off" | "always"),
        "extended-keys-format" => matches!(v, "xterm" | "csi-u"),
        "main-pane-width" | "main-pane-height" => v.parse::<u16>().is_ok_and(|n| n > 0),
        "default-size" => v.split_once('x').is_some_and(|(x, y)| {
            x.parse::<u16>().is_ok_and(|x| (2..=4096).contains(&x))
                && y.parse::<u16>().is_ok_and(|y| (1..=4096).contains(&y))
        }),
        "history-limit" | "repeat-time" | "escape-time" | "monitor-silence" => {
            v.parse::<u32>().is_ok()
        }
        "switch-mode-match-style" => !v.is_empty(),
        "input-buffer-size" => v.parse::<u32>().is_ok_and(|n| n >= 1048576),
        "buffer-limit"
        | "message-limit"
        | "prompt-history-limit"
        | "assume-paste-time"
        | "display-panes-time"
        | "display-time"
        | "lock-after-time"
        | "status-interval"
        | "status-left-length"
        | "status-right-length"
        | "other-pane-height"
        | "other-pane-width"
        | "pane-base-index" => v.parse::<i32>().is_ok_and(|n| n >= 0),
        "renumber-windows" | "set-titles" | "monitor-bell" | "wrap-search" | "allow-rename"
        | "alternate-screen" => matches!(v, "on" | "off"),
        "activity-action" | "bell-action" | "silence-action" => {
            matches!(v, "none" | "any" | "current" | "other")
        }
        "destroy-unattached" => matches!(v, "on" | "off" | "keep-group" | "keep-last"),
        "detach-on-destroy" => matches!(v, "on" | "off" | "no-detached" | "previous" | "next"),
        "visual-activity" | "visual-bell" | "visual-silence" => matches!(v, "on" | "off" | "both"),
        "status-justify" => matches!(v, "left" | "centre" | "right" | "absolute-centre"),
        "status-keys" => matches!(v, "emacs" | "vi"),
        "clock-mode-style" => matches!(v, "12" | "24" | "12-with-seconds" | "24-with-seconds"),
        "pane-border-lines" => matches!(
            v,
            "single" | "double" | "heavy" | "simple" | "number" | "spaces" | "none" | "rounded"
        ),
        "cursor-colour"
        | "clock-mode-colour"
        | "display-panes-active-colour"
        | "display-panes-colour" => colour(v),
        "message-style"
        | "message-command-style"
        | "status-left-style"
        | "status-right-style"
        | "status-style"
        | "mode-style"
        | "pane-active-border-style"
        | "pane-border-style"
        | "window-active-style"
        | "window-style" => style(v),
        "backspace" | "prefix" | "prefix2" => key_name(v),
        // Literal strings may be empty; common control and length limits still apply.
        "command-alias" | "copy-command" | "default-terminal" | "editor" | "history-file"
        | "terminal-features" | "terminal-overrides" | "user-keys" | "default-command"
        | "default-shell" | "key-table" | "lock-command" => true,
        _ if supplemental(k).is_some() => false,
        k if k.starts_with("status-") => default_value(k).is_some(),
        _ => default_value(k).is_some() && matches!(v, "on" | "off"),
    }
}
fn key_name(mut v: &str) -> bool {
    while let Some((modifier, rest)) = v.split_once('-') {
        if !matches!(modifier, "M" | "S" | "C") {
            break;
        }
        v = rest;
    }
    let lower = v.to_ascii_lowercase();
    v.chars().count() == 1
        || matches!(
            lower.as_str(),
            "none"
                | "space"
                | "enter"
                | "escape"
                | "tab"
                | "btab"
                | "bspace"
                | "up"
                | "down"
                | "left"
                | "right"
                | "home"
                | "end"
                | "ic"
                | "dc"
                | "ppage"
                | "npage"
                | "pgup"
                | "pgdn"
        )
        || lower
            .strip_prefix('f')
            .is_some_and(|s| s.parse::<u8>().is_ok_and(|n| (1..=64).contains(&n)))
        || lower.strip_prefix("0x").is_some_and(|s| {
            u32::from_str_radix(s, 16)
                .ok()
                .and_then(char::from_u32)
                .is_some()
        })
}
fn colour(v: &str) -> bool {
    let lower = v.to_ascii_lowercase();
    let s = lower.as_str();
    matches!(
        s,
        "default" | "terminal" | "grey" | "gray" | "orange" | "pink" | "purple"
    ) || matches!(
        s.strip_prefix("bright").unwrap_or(s),
        "black" | "red" | "green" | "yellow" | "blue" | "magenta" | "cyan" | "white"
    ) || s
        .strip_prefix("#")
        .is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|c| c.is_ascii_hexdigit()))
        || s.strip_prefix("colour")
            .or_else(|| s.strip_prefix("color"))
            .map_or_else(
                || {
                    s.parse::<u8>()
                        .is_ok_and(|n| n <= 8 || (90..=97).contains(&n))
                },
                |n| n.parse::<u8>().is_ok(),
            )
}
fn style(v: &str) -> bool {
    v.chars().any(|c| c.is_alphabetic())
        && v.split([',', ' '])
            .filter(|t| !t.is_empty())
            .all(|part| match part.split_once('=') {
                Some(("fg" | "bg" | "us", c)) => colour(c),
                Some(("align", align)) => matches!(
                    align,
                    "left" | "centre" | "right" | "absolute-centre" | "default"
                ),
                Some(_) => false,
                None => {
                    matches!(
                        part,
                        "default"
                            | "none"
                            | "push-default"
                            | "pop-default"
                            | "set-default"
                            | "ignore"
                            | "noignore"
                    ) || matches!(
                        part.strip_prefix("no").unwrap_or(part),
                        "bright"
                            | "bold"
                            | "dim"
                            | "underscore"
                            | "blink"
                            | "reverse"
                            | "hidden"
                            | "italics"
                            | "strikethrough"
                            | "double-underscore"
                            | "curly-underscore"
                            | "dotted-underscore"
                            | "dashed-underscore"
                            | "overline"
                    )
                }
            })
}
pub fn config_path() -> Option<PathBuf> {
    let absolute = |name| {
        env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let dir = absolute("VIBEMUX_CONFIG_DIR").or_else(|| {
        absolute("XDG_CONFIG_HOME")
            .or_else(|| {
                absolute("HOME")
                    .or_else(|| absolute("USERPROFILE"))
                    .map(|p| p.join(".config"))
            })
            .map(|p| p.join("vibemux"))
    })?;
    Some(dir.join("vibemux.conf"))
}
fn read(path: &Path) -> io::Result<String> {
    match fs::read_to_string(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        other => other,
    }
}
// Only interpret known option assignments. Never execute arbitrary startup commands.
fn assignment(line: &str) -> Option<(String, String, Option<String>, bool)> {
    let parsed = parser::parse(line).ok()?;
    let [cmd] = parsed.commands.as_slice() else {
        return None;
    };
    if cmd.spec.name != "set-option" {
        return None;
    }
    let key = canonical(cmd.args.first()?);
    default_value(key)?;
    let scope = cmd.value('t').unwrap_or("");
    if !scope.is_empty()
        && !(matches!(scope.as_bytes()[0], b'%' | b'@' | b'$') && scope[1..].parse::<u64>().is_ok())
    {
        return None;
    }
    let val = if cmd.has('u') {
        None
    } else {
        Some(cmd.args.get(1)?.clone())
    };
    let scoped = !scope.is_empty() || cmd.has('p') || cmd.has('w') || cmd.has('s');
    Some((scope.into(), key.into(), val, scoped))
}
pub(crate) type Sources = BTreeMap<(String, String), usize>;
pub(crate) fn load(path: &Path) -> io::Result<(Overrides, Sources, bool)> {
    let mut scoped_mouse = false;
    let mut sources = Sources::new();
    let mut all = Overrides::new();
    for (index, line) in read(path)?.lines().enumerate() {
        let Some((scope, key, value, scoped)) = assignment(line) else {
            continue;
        };
        scoped_mouse |= scoped && key == "mouse";
        let source = (scope.clone(), key.clone());
        let map = all.entry(scope).or_default();
        match value {
            Some(v) if valid(&key, &v) => {
                sources.insert(source, index + 1);
                map.insert(key, v);
            }
            None => {
                sources.remove(&source);
                map.remove(&key);
            }
            _ => (),
        }
    }
    Ok((all, sources, scoped_mouse))
}
pub(crate) fn persist(path: &Path, scope: &str, key: &str, value: Option<&str>) -> io::Result<()> {
    let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(dir)?;
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("vibemux.conf.lock"))?;
    lock.lock()?;
    let old = read(path)?;
    let mut body = String::new();
    for line in old.split_inclusive('\n') {
        if !assignment(line).is_some_and(|(s, k, _, _)| {
            k == key && (s == scope || (key == "mouse" && scope.is_empty()))
        }) {
            body.push_str(line)
        }
    }
    if let Some(v) = value {
        if !body.is_empty() && !body.ends_with('\n') {
            body.push('\n')
        }
        let flags = match scope.as_bytes().first() {
            Some(b'%') => format!("-p -t {scope}"),
            Some(b'@') => format!("-w -t {scope}"),
            Some(_) => format!("-t {scope}"),
            None => match self::scope(key) {
                "-s" => "-s",
                "-w" => "-gw",
                "-p" => "-gp",
                _ => "-g",
            }
            .into(),
        };
        let quoted = v.replace('\'', "'\\''");
        body.push_str(&format!("set-option {flags} {key} '{quoted}'\n"));
    }
    let tmp = dir.join(format!(".vibemux-{}", crate::nonce()?));
    let mut open = fs::File::options();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        open.mode(0o600);
    }
    let mut file = open.create_new(true).write(true).open(&tmp)?;
    let result = (|| {
        file.write_all(body.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

type Entry = (&'static str, &'static str);
const SERVER: &[Entry] = &[
    ("backspace", "C-?"),
    ("buffer-limit", "50"),
    ("command-alias", ""),
    ("copy-command", ""),
    ("default-terminal", "screen"),
    ("editor", "vi"),
    ("history-file", ""),
    ("input-buffer-size", "1048576"),
    ("message-limit", "1000"),
    ("prompt-history-limit", "100"),
    ("terminal-features", ""),
    ("terminal-overrides", ""),
    ("user-keys", ""),
];
const SESSION: &[Entry] = &[
    ("prefix", "C-b"),
    ("prefix2", "None"),
    ("activity-action", "other"),
    ("assume-paste-time", "1"),
    ("bell-action", "any"),
    ("default-command", ""),
    ("default-shell", "/bin/sh"),
    ("destroy-unattached", "off"),
    ("detach-on-destroy", "on"),
    ("display-panes-active-colour", "red"),
    ("display-panes-colour", "blue"),
    ("display-panes-time", "1000"),
    ("display-time", "750"),
    ("key-table", "root"),
    ("lock-after-time", "0"),
    ("lock-command", "lock -np"),
    ("message-style", "bg=yellow,fg=black"),
    ("message-command-style", "bg=black,fg=yellow"),
    ("renumber-windows", "off"),
    ("set-titles", "off"),
    ("silence-action", "other"),
    ("status-interval", "15"),
    ("status-justify", "left"),
    ("status-keys", "emacs"),
    ("status-left-length", "10"),
    ("status-left-style", "default"),
    ("status-right-length", "40"),
    ("status-right-style", "default"),
    ("status-style", "bg=green,fg=black"),
    ("visual-activity", "off"),
    ("visual-bell", "off"),
    ("visual-silence", "off"),
];
const WINDOW: &[Entry] = &[
    ("clock-mode-colour", "blue"),
    ("clock-mode-style", "24"),
    ("mode-style", "bg=yellow,fg=black"),
    ("monitor-bell", "on"),
    ("other-pane-height", "0"),
    ("other-pane-width", "0"),
    ("pane-active-border-style", "fg=green"),
    ("pane-base-index", "0"),
    ("pane-border-lines", "single"),
    ("pane-border-style", "default"),
    ("wrap-search", "on"),
];
const PANE: &[Entry] = &[
    ("allow-rename", "off"),
    ("alternate-screen", "on"),
    ("cursor-colour", "default"),
    ("window-active-style", "default"),
    ("window-style", "default"),
];
const EXTRA: &[(&str, &[Entry])] = &[
    ("-s", SERVER),
    ("-g", SESSION),
    ("-w", WINDOW),
    ("-p", PANE),
];

/// Complete persistence catalog, including options without dedicated model effects.
pub fn catalog() -> impl Iterator<Item = Entry> {
    list_all().chain(EXTRA.iter().flat_map(|(_, rows)| rows.iter().copied()))
}
fn supplemental(key: &str) -> Option<&'static str> {
    EXTRA
        .iter()
        .find(|(_, rows)| rows.iter().any(|(name, _)| *name == key))
        .map(|(flag, _)| *flag)
}
pub fn scope(key: &str) -> &'static str {
    if let Some(flag) = supplemental(key) {
        return flag;
    }
    match key {
        "remain-on-exit" | "allow-passthrough" | "synchronize-panes" => "-p",
        "window-size"
        | "mode-keys"
        | "monitor-activity"
        | "monitor-silence"
        | "aggressive-resize"
        | "automatic-rename"
        | "main-pane-width"
        | "main-pane-height"
        | "switch-mode-match-style"
        | "pane-border-status" => "-w",
        "exit-empty"
        | "exit-unattached"
        | "focus-events"
        | "extended-keys"
        | "extended-keys-format"
        | "escape-time"
        | "set-clipboard" => "-s",
        _ => "-g",
    }
}
