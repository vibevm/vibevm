#![deny(unsafe_code)]
use super::UiLang;
pub(super) use vibe_mux::model::options::scope;
pub(super) type Entry = (&'static str, &'static str);
pub(super) fn entries() -> impl Iterator<Item = Entry> {
    vibe_mux::model::options::catalog().map(|(k, v)| {
        (
            if k == "status-format[]" {
                "status-format[0]"
            } else {
                k
            },
            v,
        )
    })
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
