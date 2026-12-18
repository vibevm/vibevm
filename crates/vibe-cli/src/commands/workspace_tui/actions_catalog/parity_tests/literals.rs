#![deny(unsafe_code)]

use super::*;

// The exact route table checks modifiers and destinations. Independently catch
// new literal codes in the legacy routers, including grouped Rust patterns.
fn literals(src: &str) -> Vec<K> {
    let mut keys = Vec::new();
    let code = src.split("#[test]").next().unwrap();
    for line in code.lines().map(|l| l.split("//").next().unwrap()) {
        for prefix in ["K::", "KeyCode::"] {
            for pat in line.split(prefix).skip(1) {
                if let Some(chars) = pat.strip_prefix("Char(") {
                    let chars = chars.split(')').next().unwrap();
                    for c in chars.split('\'').skip(1).step_by(2) {
                        if let Some(c) = c.chars().next().filter(char::is_ascii) {
                            keys.push(K::Char(c));
                        }
                    }
                } else if let Some(numbers) = pat.strip_prefix("F(") {
                    for n in numbers.split(')').next().unwrap().split('|') {
                        if let Ok(n) = n.trim().parse() {
                            keys.push(K::F(n));
                        } else if let Some((lo, hi)) = n.split_once("..=") {
                            keys.extend((lo.parse().unwrap()..=hi.parse().unwrap()).map(K::F));
                        }
                    }
                } else {
                    let name = pat
                        .split(|c: char| !c.is_ascii_alphanumeric())
                        .next()
                        .unwrap();
                    if name.len() > 1
                        && let Ok(key) = Key::parse(name)
                    {
                        keys.push(event(&key).code);
                    }
                }
            }
        }
    }
    keys
}

#[test]
fn primary_router_literals_have_a_catalog_home() {
    let b = WorkspaceActionBundle::build();
    let mut missing = Vec::new();
    for (scope, src) in [
        ("everywhere", include_str!("../../shell.rs")),
        ("files", include_str!("../../file_manager/input.rs")),
        ("files", include_str!("../../file_manager/slot_view.rs")),
        ("files.viewer", include_str!("../../file_manager/viewer.rs")),
        (
            "files.diff",
            include_str!("../../file_manager/viewer_diff.rs"),
        ),
        (
            "files.archive",
            include_str!("../../file_manager/viewer_archive.rs"),
        ),
        (
            "files.find",
            include_str!("../../file_manager/viewer_find.rs"),
        ),
        ("commit", include_str!("../../commit/input.rs")),
        ("commit.shelf", include_str!("../../commit/shelf_view.rs")),
        (
            "commit.resolver",
            include_str!("../../commit/conflict_resolver.rs"),
        ),
        ("log", include_str!("../../log/input.rs")),
        ("log.rebase", include_str!("../../log/rebase_modal.rs")),
        ("branches", include_str!("../../branches/input.rs")),
        ("worktrees", include_str!("../../worktrees/input.rs")),
        ("worktrees", include_str!("../../worktrees/slot_bridge.rs")),
        ("repos", include_str!("../../repos/input.rs")),
        ("network", include_str!("../../tg/input.rs")),
        ("contributions", include_str!("../../contrib/input.rs")),
        (
            "editor.markdown",
            include_str!("../../../tree/tui/ui/markdown_editor.rs"),
        ),
    ] {
        let mut codes = Vec::new();
        for addr in &b.order {
            let id = b.registry.get(addr).unwrap().scope().id;
            if id == scope || id.strip_prefix(scope).is_some_and(|s| s.starts_with('.')) {
                for binding in b.keymap.bindings_for(addr) {
                    for k in binding.chord.iter().filter(|k| k.code != Code::DoubleShift) {
                        codes.push(event(k).code);
                    }
                }
            }
        }
        for k in literals(src) {
            // Prompt editing, shell interception and alternate terminal encodings.
            if matches!(k, K::Backspace | K::Esc | K::Null)
                || matches!(
                    (scope, k),
                    // Shell suppresses repeated Enter; viewer prompts use modal confirm.
                    ("everywhere" | "files.viewer", K::Enter)
                        | ("files", K::F(1))
                        | ("network", K::Char('?'))
                        | (
                            "editor.markdown",
                            K::Up
                                | K::Down
                                | K::Home
                                | K::End
                                | K::PageUp
                                | K::PageDown
                                | K::Enter
                                | K::Tab
                                | K::Delete
                        )
                )
            {
                continue;
            }
            if !codes.iter().any(|&code| match (code, k) {
                (K::Char(a), K::Char(b)) => a.eq_ignore_ascii_case(&b),
                _ => code == k,
            }) {
                missing.push((scope, k));
            }
        }
    }
    assert!(missing.is_empty(), "unregistered router keys: {missing:?}");
}
