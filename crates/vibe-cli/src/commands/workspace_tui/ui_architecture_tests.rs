#![deny(unsafe_code)]
//! Source boundary, not a type checker: inspect paths, lexical imports and macro
//! arguments without expanding macros or compiling just the host's cfg branches.

use std::{collections::BTreeMap, fs, path::Path};
use syn::{
    Attribute, Item, UseTree,
    buffer::{Cursor, TokenBuffer},
    visit::{self, Visit},
};

type Counts = BTreeMap<&'static str, usize>;

fn owned(path: &str, rule: &str) -> bool {
    if rule == "MC_KEYBAR" {
        return path == "src/commands/tree/tui/ui/system/hint_bar.rs"
            || path.starts_with("src/commands/tree/tui/ui/markdown_editor/")
            || path
                .strip_prefix("src/commands/workspace_tui/")
                .is_some_and(|p| {
                    [
                        "file_manager/",
                        "worktrees/",
                        "source_editor",
                        "markdown_editor/",
                    ]
                    .iter()
                    .any(|prefix| p.starts_with(prefix))
                });
    }
    if path.starts_with("src/commands/tree/tui/theme/") {
        return matches!(rule, "RAW_COLOR" | "RAW_ACCENT");
    }
    // Buffer snapshot codec: serialize existing RGB and DIM, never style UI.
    if path == "src/commands/tree/tui/snapshot.rs" {
        return matches!(rule, "RAW_COLOR" | "RAW_DIM");
    }
    let Some(ui) = path.strip_prefix("src/commands/tree/tui/ui/") else {
        return false;
    };
    match rule {
        "RAW_CLEAR" => ui == "window.rs",
        "RAW_BLOCK" | "RAW_WINDOW" => {
            ui.starts_with("system/")
                || matches!(ui, "window.rs" | "modal_frame.rs" | "danger_modal.rs")
        }
        // Blend existing cells or sample decoded image pixels, not chrome.
        "RAW_COLOR" => matches!(ui, "scrim.rs" | "image_view.rs"),
        "RAW_DIM" => ui == "scrim.rs", // strip DIM from underlying cells
        "RAW_ACCENT" => {
            ui.starts_with("system/")
                || matches!(
                    ui,
                    "primitives.rs" | "keybar.rs" | "modal_frame.rs" | "window.rs" | "mod.rs"
                )
        }
        "RAW_KEYBAR" => ui.starts_with("system/") || ui == "keybar.rs",
        _ => false,
    }
}

fn test_only(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|a| {
        a.path().is_ident("test")
            || (a.path().is_ident("cfg")
                && a.parse_args::<syn::Path>()
                    .is_ok_and(|p| p.is_ident("test")))
    })
}

fn skip(item: &Item) -> bool {
    macro_rules! attrs {
        ($($variant:ident),*) => { match item {
            $(Item::$variant(i) => test_only(&i.attrs),)*
            _ => false,
        }};
    }
    attrs!(
        Const,
        Enum,
        ExternCrate,
        Fn,
        ForeignMod,
        Impl,
        Macro,
        Mod,
        Static,
        Struct,
        Trait,
        TraitAlias,
        Type,
        Union,
        Use
    )
}

type Imports = BTreeMap<String, String>;

fn collect(tree: &UseTree, prefix: &str, imports: &mut Imports) {
    match tree {
        UseTree::Group(g) => {
            for t in &g.items {
                collect(t, prefix, imports);
            }
        }
        UseTree::Path(p) => collect(&p.tree, &format!("{prefix}{}::", p.ident), imports),
        _ => {
            let (name, alias) = match tree {
                UseTree::Name(n) => (n.ident.to_string(), None),
                UseTree::Rename(r) => (r.ident.to_string(), Some(r.rename.to_string())),
                UseTree::Glob(_) => ("*".to_owned(), None),
                _ => unreachable!(),
            };
            let full = if name == "self" {
                prefix.trim_end_matches("::").to_owned()
            } else {
                format!("{prefix}{name}")
            };
            let local = alias.unwrap_or_else(|| full.rsplit("::").next().unwrap().to_owned());
            imports.insert(local, full);
        }
    }
}

#[derive(Default)]
struct Guard {
    imports: Imports,
    hits: Counts,
}

impl Guard {
    fn hit(&mut self, rule: &'static str) {
        *self.hits.entry(rule).or_default() += 1;
    }

    fn scope<'a>(&mut self, items: impl Iterator<Item = &'a Item>, f: impl FnOnce(&mut Self)) {
        let saved = self.imports.clone();
        let mut uses = Vec::new();
        for item in items.filter(|i| !skip(i)) {
            if let Item::Use(u) = item {
                let mut names = Imports::new();
                collect(&u.tree, "", &mut names);
                uses.extend(names.values().cloned());
                self.imports.extend(names);
            }
        }
        // Imports are in scope even before their textual declaration.
        for name in uses {
            self.check(&name, false);
        }
        f(self);
        self.imports = saved;
    }

    fn check(&mut self, name: &str, constructor: bool) {
        let mut full = name.to_owned();
        for _ in 0..self.imports.len() {
            let root = full.split("::").next().unwrap();
            let Some(replacement) = self.imports.get(root) else {
                break;
            };
            if replacement.split("::").next() == Some(root) {
                break;
            }
            full = format!("{replacement}{}", &full[root.len()..]);
        }
        let mut parts = full.rsplit("::");
        let leaf = parts.next().unwrap();
        let parent = parts.next().unwrap_or_default();
        let rule = match (parent, leaf) {
            _ if matches!(
                full.as_str(),
                "ratatui_widgets::clear::Clear"
                    | "ratatui::widgets::Clear"
                    | "ratatui_widgets::clear::*"
                    | "ratatui::widgets::*"
            ) =>
            {
                "RAW_CLEAR"
            }
            ("Block", "bordered" | "new" | "default") | ("Borders", "ALL") => "RAW_BLOCK",
            ("Window", "centered" | "centered_with") => "RAW_WINDOW",
            ("Role", "Accent" | "*") => "RAW_ACCENT",
            (
                "Color",
                "Rgb" | "Indexed" | "Red" | "Yellow" | "Green" | "Magenta" | "Cyan" | "Blue" | "*",
            ) => "RAW_COLOR",
            ("Modifier", "DIM") => "RAW_DIM",
            ("McKeyBar", _) | (_, "McKeyBar") => "MC_KEYBAR",
            ("KeyBar" | "KeyCap", "new" | "default") => "RAW_KEYBAR",
            (_, "KeyBar" | "KeyCap") if constructor => "RAW_KEYBAR",
            _ => return,
        };
        self.hit(rule);
    }

    // syn leaves macro arguments opaque. Follow nested token groups, treating
    // literal tokens (including strings containing Rust snippets) as atomic.
    fn tokens(&mut self, mut cursor: Cursor<'_>) {
        while !cursor.eof() {
            if let Some((inner, _, _, rest)) = cursor.any_group() {
                self.tokens(inner);
                cursor = rest;
            } else if let Some((id, rest)) = cursor.ident() {
                let mut path = id.to_string();
                cursor = rest;
                while let Some((a, next)) = cursor.punct()
                    && a.as_char() == ':'
                    && let Some((b, next)) = next.punct()
                    && b.as_char() == ':'
                    && let Some((segment, next)) = next.ident()
                {
                    path.push_str("::");
                    path.push_str(&segment.to_string());
                    cursor = next;
                }
                self.check(&path, cursor.any_group().is_some());
            } else {
                if let Some((p, next)) = cursor.punct()
                    && p.as_char() == '.'
                    && let Some((id, next)) = next.ident()
                    && id == "accent"
                    && next.any_group().is_some()
                {
                    self.hit("RAW_ACCENT");
                }
                cursor = cursor.token_tree().unwrap().1;
            }
        }
    }
}

impl<'ast> Visit<'ast> for Guard {
    fn visit_file(&mut self, file: &'ast syn::File) {
        if !test_only(&file.attrs) {
            self.scope(file.items.iter(), |s| visit::visit_file(s, file));
        }
    }

    fn visit_item(&mut self, item: &'ast Item) {
        if skip(item) {
            return;
        }
        if let Item::Mod(m) = item
            && let Some((_, items)) = &m.content
        {
            self.scope(items.iter(), |s| visit::visit_item(s, item));
        } else {
            visit::visit_item(self, item);
        }
    }

    fn visit_impl_item(&mut self, item: &'ast syn::ImplItem) {
        use syn::ImplItem::*;
        let attrs = match item {
            Fn(i) => &i.attrs,
            Const(i) => &i.attrs,
            Type(i) => &i.attrs,
            Macro(i) => &i.attrs,
            _ => return,
        };
        if !test_only(attrs) {
            visit::visit_impl_item(self, item);
        }
    }

    fn visit_block(&mut self, block: &'ast syn::Block) {
        let items = block.stmts.iter().filter_map(|stmt| match stmt {
            syn::Stmt::Item(i) => Some(i),
            _ => None,
        });
        self.scope(items, |s| visit::visit_block(s, block));
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        self.tokens(TokenBuffer::new2(mac.tokens.clone()).begin());
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        if call.method == "accent" {
            self.hit("RAW_ACCENT");
        }
        visit::visit_expr_method_call(self, call);
    }

    fn visit_expr_struct(&mut self, expr: &'ast syn::ExprStruct) {
        self.check(&path_name(&expr.path), true);
        // Visit fields normally; the struct path was already counted.
        for field in &expr.fields {
            self.visit_field_value(field);
        }
        if let Some(rest) = &expr.rest {
            self.visit_expr(rest);
        }
    }

    fn visit_path(&mut self, path: &'ast syn::Path) {
        self.check(&path_name(path), false);
        visit::visit_path(self, path);
    }
}

fn path_name(path: &syn::Path) -> String {
    path.segments
        .iter()
        .map(|p| p.ident.to_string())
        .collect::<Vec<_>>()
        .join("::")
}

fn scan(path: &str, source: &str) -> Counts {
    scan_file(path, &syn::parse_file(source).unwrap())
}

// A test module can have an ordinary filename, including via #[path].
// Keep an independently referenced production module in scope even if a
// second declaration also includes it for tests.
fn module_paths(path: &str, file: &syn::File, modules: &mut BTreeMap<String, bool>) {
    let parent = Path::new(path);
    let dir = parent.parent().unwrap();
    let base = if parent.ends_with("mod.rs") {
        dir.to_owned()
    } else {
        parent.with_extension("")
    };
    for item in &file.items {
        let Item::Mod(m) = item else { continue };
        if m.content.is_some() {
            continue;
        }
        let explicit = m.attrs.iter().find_map(|attr| {
            if attr.path().is_ident("path")
                && let syn::Meta::NameValue(n) = &attr.meta
                && let syn::Expr::Lit(l) = &n.value
                && let syn::Lit::Str(s) = &l.lit
            {
                Some(dir.join(s.value()))
            } else {
                None
            }
        });
        let paths = match explicit {
            Some(p) => vec![p],
            None => vec![
                base.join(format!("{}.rs", m.ident)),
                base.join(format!("{}/mod.rs", m.ident)),
            ],
        };
        for p in paths {
            let key = p.to_str().unwrap().replace('\\', "/");
            *modules.entry(key).or_insert(true) &= test_only(&m.attrs);
        }
    }
}

fn scan_file(path: &str, file: &syn::File) -> Counts {
    let mut guard = Guard::default();
    guard.visit_file(file);
    guard.hits.retain(|rule, _| !owned(path, rule));
    guard.hits
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    debt: Vec<Debt>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Debt {
    path: String,
    rule: String,
    count: usize,
    target_wave: u8,
}

#[test]
fn no_raw_ui() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut paths = Vec::new();
    for dir in ["workspace_tui", "tree/tui", "prefs/tui"] {
        for entry in walkdir::WalkDir::new(root.join("src/commands").join(dir)) {
            let entry = entry.unwrap();
            let name = entry.file_name().to_str().unwrap();
            let relative = entry
                .path()
                .strip_prefix(root)
                .unwrap()
                .to_str()
                .unwrap()
                .replace('\\', "/");
            if name.ends_with(".rs")
                && !name.ends_with("_tests.rs")
                && !name.starts_with("tests_")
                && name != "tests.rs"
                && !relative.contains("/tests/")
            {
                paths.push(relative);
            }
        }
    }
    paths.sort();
    let manifest: Manifest = toml::from_str(include_str!("ui_architecture_debt.toml")).unwrap();
    let mut expected = BTreeMap::new();
    for d in manifest.debt {
        assert!(d.count > 0 && (1..=4).contains(&d.target_wave));
        if d.rule == "RAW_DIM" {
            assert_eq!(d.target_wave, 1);
        }
        assert!(
            expected.insert((d.path, d.rule), d.count).is_none(),
            "duplicate debt"
        );
    }
    let mut errors = Vec::new();
    let mut modules = BTreeMap::new();
    let mut observed = BTreeMap::new();
    for path in paths {
        let source = fs::read_to_string(root.join(&path)).unwrap();
        let file = syn::parse_file(&source).unwrap_or_else(|e| panic!("{path}: {e}"));
        module_paths(&path, &file, &mut modules);
        observed.insert(path.clone(), scan_file(&path, &file));
    }
    for (path, counts) in observed {
        if modules.get(&path) == Some(&true) {
            continue;
        }
        for (rule, count) in counts {
            let allowed = expected
                .remove(&(path.clone(), rule.to_owned()))
                .unwrap_or(0);
            if count != allowed {
                errors.push(format!("{path} {rule}: found {count}, expected {allowed}"));
            }
        }
    }
    for ((path, rule), allowed) in expected {
        errors.push(format!("{path} {rule}: stale debt ({allowed} → 0)"));
    }
    assert!(
        errors.is_empty(),
        "UI debt changed; migrate new uses and shrink stale entries:\n{}",
        errors.join("\n")
    );
}

#[test]
fn catches_raw_ui() {
    for (body, rule, n) in [
        (
            "use ratatui_widgets::clear::Clear as C; C.render(area, buf);",
            "RAW_CLEAR",
            2,
        ),
        ("ratatui::style::Color::Rgb(1,2,3);", "RAW_COLOR", 1),
        ("Block::bordered();", "RAW_BLOCK", 1),
        ("theme.accent(); Role::Accent;", "RAW_ACCENT", 2),
        ("Modifier::DIM;", "RAW_DIM", 1),
        (
            "use ui::{Window as W, KeyCap as K}; W::centered_with();",
            "RAW_WINDOW",
            1,
        ),
        ("KeyBar { items: &[KeyCap { key }] };", "RAW_KEYBAR", 2),
        (
            "use ratatui::style::{Color as C}; vec![f(C::Red), C::Indexed(3)];",
            "RAW_COLOR",
            2,
        ),
    ] {
        assert_eq!(
            scan("screen.rs", &format!("fn draw() {{ {body} }}")),
            Counts::from([(rule, n)]),
            "{body}"
        );
    }
}

#[test]
fn ignores_domain_names_literals_and_tests() {
    let source = r#"
        fn draw() {
            PendingAction::Clear; vec.clear(); // Block::bordered()
            println!("Block::bordered Modifier::DIM");
        }
        #[cfg(test)] mod tests { use ratatui::widgets::Clear; fn draw() { theme.accent(); } }
        #[cfg(test)] fn helper() { Block::default(); }
    "#;
    assert!(scan("screen.rs", source).is_empty());
}

#[test]
fn rejects_mc_bar_outside_parity_screens() {
    let source = "use ui::McKeyBar as Bar; fn draw(){Bar::paint();}";
    assert!(scan("src/commands/workspace_tui/log/render.rs", source).contains_key("MC_KEYBAR"));
    assert!(scan("src/commands/workspace_tui/worktrees/render.rs", source).is_empty());
}
