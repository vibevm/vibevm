#![deny(unsafe_code)]
//! Keep the model's persisted defaults authoritative. Additional options use
//! the server's runtime override store; indexed rows are not separate options.
use super::UiLang;

pub(super) type Entry = (&'static str, &'static str);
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

pub(super) fn entries() -> impl Iterator<Item = Entry> {
    vibe_mux::model::options::list_all()
        .map(|(k, v)| {
            (
                if k == "status-format[]" {
                    "status-format[0]"
                } else {
                    k
                },
                v,
            )
        })
        .chain(EXTRA.iter().flat_map(|(_, rows)| rows.iter().copied()))
}

pub(super) fn scope(key: &str) -> &'static str {
    if let Some((flag, _)) = EXTRA
        .iter()
        .find(|(_, rows)| rows.iter().any(|(name, _)| *name == key))
    {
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

pub(super) fn matches(key: &str, query: &str, lang: UiLang) -> bool {
    if matches!(query, "-s" | "-g" | "-w" | "-p") {
        return scope(key) == query;
    }
    if key.contains(query) {
        return true;
    }
    let group = match scope(key) {
        "-s" => lang.tr("server", "сервер"),
        "-w" => lang.tr("window", "окно"),
        "-p" => lang.tr("pane", "панель"),
        _ => lang.tr("session", "сеанс"),
    };
    if group.contains(query) {
        return true;
    }
    let alias = match key {
        "mouse" => lang.tr("mouse", "мышь"),
        "prefix" => lang.tr("leader", "клавиша входа"),
        "allow-passthrough" => lang.tr("pass through", "сквозная передача"),
        "history-limit" => lang.tr("scrollback", "история"),
        "set-clipboard" => lang.tr("clipboard", "буфер обмена"),
        "repeat-time" => lang.tr("repeat window", "окно для повтора"),
        "window-size" => lang.tr("window size", "размер окна"),
        _ => "",
    };
    alias.contains(query)
}

#[test]
fn unique_canonical_options_cover_all_scopes() {
    use std::collections::BTreeSet;
    assert!(!matches("window-size", "-s", UiLang::En));
    assert!(matches("window-size", "-w", UiLang::Ru));
    let names: BTreeSet<_> = entries()
        .map(|(name, _)| name.split('[').next().unwrap())
        .collect();
    assert_eq!(names.len(), entries().count());
    assert!(names.len() >= 92, "{}", names.len());
    assert_eq!(
        names.iter().map(|k| scope(k)).collect::<BTreeSet<_>>(),
        BTreeSet::from(["-s", "-g", "-w", "-p"])
    );
}
