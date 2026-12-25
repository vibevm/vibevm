//! Mockup 23: check production dependencies without matching comments or literals.
use std::{collections::BTreeSet, fs, path::Path};
use syn::{
    Attribute, Item, Type, UseTree,
    visit::{self, Visit},
};
use walkdir::WalkDir;

#[derive(Clone, Copy)]
enum Layer {
    Term,
    Model,
    Wm,
    Compositor,
    Shell,
    Input,
    Services,
    Output,
    Other,
}

impl Layer {
    fn of(package: &str, module: &str) -> Self {
        match (package, module) {
            ("vibe-mux", "term") => Self::Term,
            ("vibe-mux", "protocol" | "model" | "bus" | "server") => Self::Model,
            ("vibe-mux", "wm") => Self::Wm,
            ("vibemux", "compositor") => Self::Compositor,
            ("vibemux", "shell") => Self::Shell,
            ("vibemux", "input") => Self::Input,
            ("vibemux", "services") => Self::Services,
            ("vibemux", "output") => Self::Output,
            _ => Self::Other,
        }
    }

    fn forbidden(self, path: &str) -> bool {
        let under = |root: &str| {
            path == root || path.strip_prefix(root).is_some_and(|s| s.starts_with("::"))
        };
        let ui = path.starts_with("ratatui") || under("vibe_tui_kit") || under("vibemux");
        let local =
            |name: &str| under(&format!("crate::{name}")) || under(&format!("vibemux::{name}"));
        let core =
            |name: &str| under(&format!("crate::{name}")) || under(&format!("vibe_mux::{name}"));
        match self {
            Self::Term => {
                ui || ["wm", "server", "protocol", "model", "bus"]
                    .into_iter()
                    .any(core)
            }
            Self::Model => {
                ui || path
                    .split("::")
                    .any(|s| matches!(s, "compositor" | "shell"))
            }
            Self::Wm => {
                ui || ["std::io", "std::fs", "std::net", "std::process"]
                    .into_iter()
                    .any(under)
                    || ["daemon", "ipc", "server", "term"].into_iter().any(core)
            }
            Self::Compositor => {
                ["shell", "output", "services"].into_iter().any(local)
                    || under("daemon::pty")
                    || under("crate::daemon::pty")
                    || (under("vibe_mux")
                        && !["vibe_mux::term", "vibe_mux::wm", "vibe_mux::protocol"]
                            .into_iter()
                            .any(under))
                    || (under("vibe_tui_kit")
                        && !["vibe_tui_kit::theme", "vibe_tui_kit::glyphs"]
                            .into_iter()
                            .any(under))
            }
            Self::Shell | Self::Input => {
                local("output")
                    || under("vibe_mux::server")
                    || under("vibe_mux::daemon")
                    || (matches!(self, Self::Shell) && under("vibe_mux::ipc"))
            }
            Self::Services => {
                ["shell", "compositor", "output"].into_iter().any(local)
                    || under("vibe_mux::daemon::pty")
            }
            // Output is the composition layer. Other modules have no specified edges.
            Self::Output | Self::Other => false,
        }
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

struct Guard {
    layer: Layer,
    module: Vec<String>,
    hits: BTreeSet<String>,
}

impl Guard {
    fn check(&mut self, path: &str) {
        let mut parts = path.split("::").peekable();
        let mut resolved = Vec::new();
        if matches!(parts.peek(), Some(&"self" | &"super")) {
            resolved.push("crate");
            resolved.extend(self.module.iter().map(String::as_str));
            while let Some(&segment) = parts.peek() {
                match segment {
                    "self" => (),
                    "super" => {
                        resolved.pop();
                    }
                    _ => break,
                }
                parts.next();
            }
        }
        resolved.extend(parts);
        if self.layer.forbidden(&resolved.join("::")) {
            self.hits.insert(path.to_owned());
        }
    }

    fn imports(&mut self, prefix: &str, tree: &UseTree) {
        match tree {
            UseTree::Group(g) => {
                for item in &g.items {
                    self.imports(prefix, item);
                }
            }
            UseTree::Path(p) => self.imports(&format!("{prefix}{}::", p.ident), &p.tree),
            UseTree::Name(n) => self.check(&format!("{prefix}{}", n.ident)),
            UseTree::Rename(r) => self.check(&format!("{prefix}{}", r.ident)),
            UseTree::Glob(_) => self.check(&format!("{prefix}*")),
        }
    }
}

impl<'ast> Visit<'ast> for Guard {
    fn visit_item(&mut self, item: &'ast Item) {
        let attrs = match item {
            Item::Mod(i) => &i.attrs,
            Item::Use(i) => &i.attrs,
            Item::Fn(i) => &i.attrs,
            Item::Impl(i) => &i.attrs,
            Item::Struct(i) => &i.attrs,
            Item::Enum(i) => &i.attrs,
            Item::Type(i) => &i.attrs,
            Item::Const(i) => &i.attrs,
            Item::Static(i) => &i.attrs,
            Item::Trait(i) => &i.attrs,
            Item::Macro(i) => &i.attrs,
            Item::ExternCrate(i) => &i.attrs,
            _ => return visit::visit_item(self, item),
        };
        if !test_only(attrs) {
            visit::visit_item(self, item);
        }
    }

    fn visit_item_mod(&mut self, item: &'ast syn::ItemMod) {
        self.module.push(item.ident.to_string());
        visit::visit_item_mod(self, item);
        self.module.pop();
    }

    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        self.imports("", &item.tree);
    }

    fn visit_item_extern_crate(&mut self, item: &'ast syn::ItemExternCrate) {
        self.check(&item.ident.to_string());
    }

    fn visit_path(&mut self, path: &'ast syn::Path) {
        let segments: Vec<_> = path.segments.iter().map(|s| s.ident.to_string()).collect();
        if segments.len() > 1 {
            self.check(&segments.join("::"));
        }
        visit::visit_path(self, path);
    }

    fn visit_type_reference(&mut self, ty: &'ast syn::TypeReference) {
        if ty.mutability.is_some()
            && let Type::Path(p) = ty.elem.as_ref()
            && let Some(last) = p.path.segments.last()
        {
            let name = last.ident.to_string();
            if matches!(
                (self.layer, name.as_str()),
                (Layer::Shell | Layer::Compositor, "Server") | (Layer::Shell, "MuxState")
            ) {
                self.hits.insert(format!("&mut {name}"));
            }
        }
        visit::visit_type_reference(self, ty);
    }
}

fn sources(package: &str, mut check: impl FnMut(&Path, &str)) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(package)
        .join("src");
    for entry in WalkDir::new(&root).sort_by_file_name() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "rs") {
            let source =
                fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            check(path.strip_prefix(&root).unwrap(), &source);
        }
    }
}

#[test]
fn downward_only_dependencies() {
    let mut violations = Vec::new();
    for package in ["vibe-mux", "vibemux"] {
        sources(package, |path, source| {
            let mut module: Vec<_> = path
                .with_extension("")
                .iter()
                .map(|s| s.to_str().unwrap().to_owned())
                .collect();
            if module.iter().any(|m| m == "tests" || m.ends_with("_tests")) {
                return;
            }
            if matches!(
                module.last().map(String::as_str),
                Some("mod" | "lib" | "main")
            ) {
                module.pop();
            }
            let file =
                syn::parse_file(source).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            if test_only(&file.attrs) {
                return;
            }
            let layer = Layer::of(package, module.first().map_or("", String::as_str));
            let mut guard = Guard {
                layer,
                module,
                hits: BTreeSet::new(),
            };
            guard.visit_file(&file);
            for hit in guard.hits {
                violations.push(format!("{package}/src/{}: {hit}", path.display()));
            }
        });
    }
    assert!(violations.is_empty(), "{}", violations.join("\n"));
}

#[test]
fn source_files_stay_below_600_lines() {
    for package in ["vibe-mux", "vibe-tui-kit", "vibemux"] {
        sources(package, |path, source| {
            let lines = source.lines().count();
            assert!(
                lines < 600,
                "{package}/src/{}: {lines} lines",
                path.display()
            );
        });
    }
}
