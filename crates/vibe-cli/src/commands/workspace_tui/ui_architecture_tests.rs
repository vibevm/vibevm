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
    if rule == "RAW_DIFF" {
        return path.starts_with("src/commands/tree/tui/ui/diff/");
    }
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
        Static
    ) || attrs!(Struct, Trait, TraitAlias, Type, Union, Use)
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
    signs: [bool; 2],
    styles: [bool; 2],
}

impl Guard {
    fn method(&mut self, id: &syn::Ident) {
        if id == "accent" {
            self.hit("RAW_ACCENT");
        }
        self.styles[0] |= id == "success";
        self.styles[1] |= id == "danger";
    }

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
            ("DiffLineKind", _) | (_, "DiffLineKind" | "preview_lines") => "RAW_DIFF",
            ("DiffViewer", _) => "RAW_DIFF",
            (_, "DiffViewer") if constructor => "RAW_DIFF",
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
    fn diff_literal(&mut self, text: &str) {
        self.signs[0] |= text == "+" || text.starts_with("+ ");
        self.signs[1] |= text == "-" || text.starts_with("- ");
        if ["@@ -", "diff --git ", "--unified="]
            .iter()
            .any(|prefix| text.starts_with(prefix))
            || text == "--patch"
        {
            self.hit("RAW_DIFF");
        }
    }
    fn tokens(&mut self, mut cursor: Cursor<'_>) {
        while !cursor.eof() {
            if let Some((inner, _, _, rest)) = cursor.any_group() {
                self.tokens(inner);
                cursor = rest;
            } else if let Some((lit, rest)) = cursor.literal() {
                match syn::parse_str::<syn::Lit>(&lit.to_string()) {
                    Ok(syn::Lit::Str(s)) => self.visit_lit_str(&s),
                    Ok(syn::Lit::Char(c)) => self.visit_lit_char(&c),
                    _ => {}
                }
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
                    && next.any_group().is_some()
                {
                    self.method(&id);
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
        match item {
            Item::Struct(t) if t.ident == "DiffViewer" || t.ident == "DiffLineKind" => {
                self.hit("RAW_DIFF")
            }
            Item::Enum(t) if t.ident == "DiffViewer" || t.ident == "DiffLineKind" => {
                self.hit("RAW_DIFF")
            }
            _ => {}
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

    // Pair signs and styles within a statement, not across unrelated UI rows.
    fn visit_stmt(&mut self, stmt: &'ast syn::Stmt) {
        let saved = (self.signs, self.styles);
        self.styles = [false; 2];
        visit::visit_stmt(self, stmt);
        if (self.signs[0] && self.styles[0]) || (self.signs[1] && self.styles[1]) {
            self.hit("RAW_DIFF");
        }
        (self.signs, self.styles) = saved;
    }

    // A single icon/style tuple can be a status badge. Paired +/- tuples
    // in the same match are a diff palette; sign patterns still count directly.
    fn visit_expr_match(&mut self, expr: &'ast syn::ExprMatch) {
        self.visit_expr(&expr.expr);
        let saved = (self.signs, self.styles);
        let mut palette = [false; 2];
        for arm in &expr.arms {
            (self.signs, self.styles) = saved;
            self.visit_arm(arm);
            for (i, paired) in palette.iter_mut().enumerate() {
                if self.signs[i] && self.styles[i] {
                    *paired = true;
                    if !matches!(*arm.body, syn::Expr::Tuple(_)) {
                        self.hit("RAW_DIFF");
                    }
                }
            }
        }
        if palette == [true; 2] {
            self.hit("RAW_DIFF");
        }
        (self.signs, self.styles) = saved;
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        self.tokens(TokenBuffer::new2(mac.tokens.clone()).begin());
    }

    fn visit_ident(&mut self, id: &syn::Ident) {
        if id == "preview_lines" {
            self.hit("RAW_DIFF");
        }
    }
    fn visit_lit_char(&mut self, c: &syn::LitChar) {
        self.signs[0] |= c.value() == '+';
        self.signs[1] |= c.value() == '-';
    }
    fn visit_lit_str(&mut self, s: &syn::LitStr) {
        self.diff_literal(&s.value());
    }
    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        self.method(&call.method);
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

fn check_ui(path: &str, counts: &Counts) -> Result<(), String> {
    if let Some((rule, count)) = counts.first_key_value() {
        return Err(format!(
            "{path}: {rule} ({count} occurrences); use shared UI primitives"
        ));
    }
    Ok(())
}

#[test]
fn no_raw_ui() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let debt = root.join("src/commands/workspace_tui/ui_architecture_debt.toml");
    assert!(
        matches!(fs::symlink_metadata(&debt), Err(e) if e.kind() == std::io::ErrorKind::NotFound),
        "{} must not exist",
        debt.display()
    );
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
        check_ui(&path, &counts).unwrap_or_else(|error| panic!("{error}"));
    }
}

#[test]
fn rejects_raw_ui_outside_owned_paths() {
    let path = "src/commands/workspace_tui/log/render.rs";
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
        ("McKeyBar::paint();", "MC_KEYBAR", 1),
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
        let counts = scan(path, &format!("fn draw() {{ {body} }}"));
        assert_eq!(counts, Counts::from([(rule, n)]), "{body}");
        let error = check_ui(path, &counts).unwrap_err();
        assert!(error.contains(path) && error.contains(rule), "{error}");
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

#[test]
fn raw_diff_has_only_one_owner() {
    assert!(owned("src/commands/tree/tui/ui/diff/render.rs", "RAW_DIFF"));
    for path in [
        "src/commands/workspace_tui/log/worker.rs",
        "src/commands/workspace_tui/commit/shelf_view.rs",
        "src/commands/workspace_tui/file_manager/viewer_diff.rs",
        "src/commands/workspace_tui/changes/render.rs",
    ] {
        assert!(!owned(path, "RAW_DIFF"), "{path}");
    }
    let badge =
        r#"fn draw(){ match k { Ok => ("+",theme.success()), Err => ("!",theme.danger()) } }"#;
    assert!(scan("screen.rs", badge).is_empty());
    let unrelated = r#"fn sign(){text("+");} fn status(){theme.success();}"#;
    assert!(scan("screen.rs", unrelated).is_empty());
}

#[test]
fn no_raw_diff_outside_component() {
    for code in [
        "struct DiffViewer;",
        "fn draw(){ DiffViewer::new(); }",
        "fn draw(){ DiffViewer::open(); }",
        "use ui::DiffViewer as V; fn draw(){ V::open(); }",
        r#"fn draw(){ Span::styled("+", theme.success()); }"#,
        "fn draw(){ if s.starts_with('-') { theme.danger(); } }",
        "fn draw(){ match s { '-' => theme.danger(), _ => normal }  }",
        r#"fn draw(){ vec![Span::styled("-", theme.danger())]; }"#,
        r#"fn draw(){ match k { Add => ("+",theme.success()), Del => ("-",theme.danger()) } }"#,
        "fn draw(){ DiffLineKind::Added; }",
        "enum DiffLineKind { Add }",
        "fn preview_lines(){}",
        r#"fn draw(){s.starts_with("@@ -");}"#,
        r#"fn draw(){s.strip_prefix("diff --git ");}"#,
        r#"fn git(){cmd.arg("--patch");}"#,
        r#"fn git(){format!("--unified={n}");}"#,
    ] {
        for p in ["workspace_tui/new.rs", "tree/tui/ui/diff_fake/mod.rs"] {
            let path = format!("src/commands/{p}");
            assert!(check_ui(&path, &scan(&path, code)).is_err(), "{code}");
        }
        assert!(scan("src/commands/tree/tui/ui/diff/model.rs", code).is_empty());
    }
}
