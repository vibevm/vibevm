//! `cargo xtask fs-guard` — ratcheted no-follow `std::fs` CI guard.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};
use syn::{Attribute, Block, Expr, ExprPath, Item, Macro, Meta, Pat, Stmt, Token, UseTree};
use walkdir::WalkDir;

pub(crate) const DEFAULT_BASELINE: &str = "safefs-baseline.json";
pub(crate) const BASELINE_SCHEMA: u32 = 1;
const GUARDED: &str = "vibe-secrets vibe-install vibe-package-source vibe-settings \
    vibe-mcp vibe-agent-projection vibe-publish vibe-lifecycle vibe-registry";
const EXEMPT: &str = "symlink_metadata Metadata Permissions FileType DirEntry ReadDir";
const TYPES: &str = "File OpenOptions DirBuilder";
const FNS: &str = "read read_to_string write copy rename create_dir create_dir_all \
    remove_file remove_dir remove_dir_all read_dir metadata canonicalize set_permissions \
    hard_link soft_link exists read_link";

pub(crate) type FindingKey = (String, String, String);
pub(crate) type Delta = (FindingKey, usize, usize);
pub(crate) type CheckOutcome = (Vec<Delta>, Vec<Delta>, usize, usize);
type Scope = BTreeMap<String, String>;
type Scan = (bool, [Vec<PathBuf>; 2], BTreeMap<String, usize>);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct BaselineEntry {
    #[serde(rename = "crate")]
    pub(crate) krate: String,
    pub(crate) file: String,
    pub(crate) op: String,
    pub(crate) count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Baseline {
    pub(crate) schema: u32,
    pub(crate) entries: Vec<BaselineEntry>,
}

fn has_word(list: &str, w: &str) -> bool {
    list.split_whitespace().any(|x| x == w)
}

pub(crate) fn is_strict_zero(k: &str) -> bool {
    matches!(k, "vibe-secrets" | "vibe-install")
}

pub(crate) fn run_fs_guard_check(root: &Path, base_rel: &str, diff: Option<&str>) -> Result<()> {
    let baseline = load_baseline(&root.join(base_rel))?;
    let changed = diff.map(|b| git_changed_files(root, b)).transpose()?;
    let (violations, stale, calls, entries) =
        evaluate_ratchet(&scan_workspace(root)?, &baseline, changed.as_ref())?;
    if !stale.is_empty() {
        let n = stale.len();
        eprintln!("fs-guard advisory: {n} entries shrank (`fs-guard freeze` tightens):");
        for ((k, f, op), ln, bn) in stale.iter().take(10) {
            eprintln!("  shrunk: {k} | {f} | {op}: {bn} -> {ln}");
        }
    }
    if !violations.is_empty() {
        let n = violations.len();
        eprintln!("fs-guard: FAILED ({n} violation(s)):");
        for ((k, f, op), ln, bn) in &violations {
            let tag = ["", " [STRICT ZERO]"][usize::from(is_strict_zero(k))];
            eprintln!("  NEW{tag}: {k} | {f} | {op}: {ln} > {bn} (+{})", ln - bn);
        }
        bail!("fs-guard failed: {n} violation(s) exceed {base_rel}");
    }
    let scope = diff.map_or_else(String::new, |b| format!(" (diff {b}...HEAD)"));
    let s = stale.len();
    println!("fs-guard: ok{scope} ({calls} calls across {entries} entries; {s} stale)");
    Ok(())
}

pub(crate) fn run_fs_guard_freeze(root: &Path, base_rel: &str) -> Result<()> {
    let baseline = build_baseline(&scan_workspace(root)?)?;
    write_baseline(&root.join(base_rel), &baseline)?;
    let mut per = BTreeMap::<&str, (usize, usize)>::new();
    for e in &baseline.entries {
        let s = per.entry(e.krate.as_str()).or_default();
        (s.0, s.1) = (s.0 + 1, s.1 + e.count);
    }
    let n = baseline.entries.len();
    println!("fs-guard: froze {n} entries into {base_rel}");
    for k in GUARDED.split_whitespace() {
        let (ne, nc) = per.get(k).copied().unwrap_or_default();
        println!("  {k}: {ne} entries ({nc} calls)");
    }
    Ok(())
}

pub(crate) fn scan_workspace(root: &Path) -> Result<BTreeMap<FindingKey, usize>> {
    let mut totals = BTreeMap::new();
    for krate in GUARDED.split_whitespace() {
        let src = root.join("crates").join(krate).join("src");
        if !src.is_dir() {
            bail!("guarded crate `{krate}` missing {}", src.display());
        }
        totals.extend(scan_crate_src(root, krate, &src)?);
    }
    Ok(totals)
}

pub(crate) fn scan_crate_src(
    root: &Path,
    krate: &str,
    src: &Path,
) -> Result<BTreeMap<FindingKey, usize>> {
    let src = normalize_path(src);
    let mut files = BTreeSet::new();
    for entry in WalkDir::new(&src).sort_by_file_name() {
        let e = entry.with_context(|| format!("walk {}", src.display()))?;
        if e.file_type().is_file() && e.path().extension() == Some("rs".as_ref()) {
            files.insert(normalize_path(e.path()));
        }
    }
    let (mut scans, mut incoming) = (BTreeMap::<PathBuf, Scan>::new(), BTreeSet::new());
    for p in &files {
        let txt = fs::read_to_string(p).with_context(|| format!("read {}", p.display()))?;
        let ast = syn::parse_file(&txt).with_context(|| format!("parse {}", p.display()))?;
        let scan = FileVisitor::scan(&src, p, &files, &ast);
        incoming.extend(scan.1[0].iter().chain(&scan.1[1]).cloned());
        scans.insert(p.clone(), scan);
    }
    let bin_dir = src.join("bin");
    let (mut q, mut prod) = (VecDeque::new(), BTreeSet::new());
    for (p, s) in &scans {
        let n = p.file_name().and_then(|x| x.to_str());
        let top = p.parent() == Some(src.as_path()) && matches!(n, Some("lib.rs" | "main.rs"));
        let entry = top || p.parent() == Some(bin_dir.as_path()) || !incoming.contains(p);
        if entry && !s.0 && prod.insert(p.clone()) {
            q.push_back(p.clone());
        }
    }
    while let Some(cur) = q.pop_front() {
        for c in scans.get(&cur).into_iter().flat_map(|s| &s.1[0]) {
            if scans.get(c).is_some_and(|s| !s.0) && prod.insert(c.clone()) {
                q.push_back(c.clone());
            }
        }
    }
    let norm_root = normalize_path(root);
    let mut out = BTreeMap::new();
    for p in prod {
        if let Some(s) = scans.get(&p).filter(|s| !s.2.is_empty()) {
            let rel = p
                .strip_prefix(&norm_root)?
                .to_string_lossy()
                .replace('\\', "/");
            for (op, &n) in &s.2 {
                out.insert((krate.into(), rel.clone(), op.clone()), n);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) fn scan_source_str(source: &str) -> Result<BTreeMap<String, usize>> {
    let ast = syn::parse_file(source).context("parse source")?;
    Ok(FileVisitor::scan(Path::new("."), Path::new("lib.rs"), &BTreeSet::new(), &ast).2)
}

pub(crate) fn build_baseline(live: &BTreeMap<FindingKey, usize>) -> Result<Baseline> {
    let mut entries = Vec::new();
    for ((k, f, op), &count) in live.iter().filter(|(_, n)| **n > 0) {
        if is_strict_zero(k) {
            bail!("cannot freeze strict-zero crate entry: {k} | {f} | {op} ({count})");
        }
        let (krate, file, op) = (k.clone(), f.clone(), op.clone());
        entries.push(BaselineEntry {
            krate,
            file,
            op,
            count,
        });
    }
    entries.sort();
    Ok(Baseline {
        schema: BASELINE_SCHEMA,
        entries,
    })
}

fn validate_baseline(base: &Baseline) -> Result<()> {
    let s = base.schema;
    if s != BASELINE_SCHEMA {
        bail!("unsupported schema {s} (expected {BASELINE_SCHEMA})");
    }
    let mut seen = BTreeSet::new();
    for e in &base.entries {
        let (k, f, op) = (&e.krate, &e.file, &e.op);
        if is_strict_zero(k) {
            bail!("strict-zero baseline entry: {k} | {f} | {op}");
        }
        if !seen.insert((k, f, op)) {
            bail!("duplicate baseline entry: {k} | {f} | {op}");
        }
    }
    Ok(())
}

pub(crate) fn load_baseline(path: &Path) -> Result<Baseline> {
    let raw = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let base: Baseline = serde_json::from_str(&raw).context("parse baseline")?;
    validate_baseline(&base)?;
    Ok(base)
}

pub(crate) fn write_baseline(path: &Path, baseline: &Baseline) -> Result<()> {
    let json = serde_json::to_string_pretty(baseline).context("serialize")? + "\n";
    fs::write(path, json).with_context(|| format!("write {}", path.display()))
}

pub(crate) fn evaluate_ratchet(
    live: &BTreeMap<FindingKey, usize>,
    baseline: &Baseline,
    changed: Option<&BTreeSet<String>>,
) -> Result<CheckOutcome> {
    validate_baseline(baseline)?;
    let mut base = BTreeMap::new();
    for e in &baseline.entries {
        base.insert((e.krate.clone(), e.file.clone(), e.op.clone()), e.count);
    }
    let keys: BTreeSet<_> = live.keys().chain(base.keys()).collect();
    let (mut violations, mut stale, mut calls, mut entries) = (Vec::new(), Vec::new(), 0, 0);
    for k in keys {
        if !changed.is_none_or(|s| s.contains(&k.1)) {
            continue;
        }
        let ln = live.get(k).copied().unwrap_or(0);
        let bn = base.get(k).copied().unwrap_or(0);
        if ln > 0 {
            (calls, entries) = (calls + ln, entries + 1);
        }
        let allowed = if is_strict_zero(&k.0) { 0 } else { bn };
        if ln > allowed {
            violations.push((k.clone(), ln, allowed));
        } else if ln < bn {
            stale.push((k.clone(), ln, bn));
        }
    }
    Ok((violations, stale, calls, entries))
}

fn git_changed_files(root: &Path, base: &str) -> Result<BTreeSet<String>> {
    let r = format!("{base}...HEAD");
    let out = Command::new("git")
        .args(["diff", "--name-only", &r])
        .current_dir(root)
        .output()?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("git diff {r} failed: {}", err.trim());
    }
    let s = String::from_utf8_lossy(&out.stdout);
    Ok(s.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| l.replace('\\', "/"))
        .collect())
}

struct FileVisitor<'a> {
    file_dir: PathBuf,
    imp_dir: PathBuf,
    exp_dir: PathBuf,
    known: &'a BTreeSet<PathBuf>,
    in_test: bool,
    scope: Scope,
    out: Scan,
}

impl<'a> FileVisitor<'a> {
    fn scan(src: &Path, path: &Path, known: &'a BTreeSet<PathBuf>, ast: &syn::File) -> Scan {
        let file_dir = path.parent().unwrap_or(src).to_path_buf();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let root_m = matches!(name, "mod.rs" | "lib.rs" | "main.rs") || file_dir == src.join("bin");
        let imp_dir = if root_m {
            file_dir.clone()
        } else {
            normalize_path(&file_dir.join(stem))
        };
        let is_test = has_test_cfg(&ast.attrs);
        let mut v = Self {
            exp_dir: file_dir.clone(),
            file_dir,
            imp_dir,
            known,
            in_test: is_test,
            scope: Scope::new(),
            out: (is_test, [Vec::new(), Vec::new()], BTreeMap::new()),
        };
        v.visit_items(&ast.items, false);
        v.out
    }

    fn with_cfg(&mut self, attrs: &[Attribute], f: impl FnOnce(&mut Self)) {
        let prev = self.in_test;
        self.in_test |= has_test_cfg(attrs);
        f(self);
        self.in_test = prev;
    }

    fn visit_items(&mut self, items: &[Item], can_inherit: bool) {
        let mut local = Scope::new();
        if !self.in_test {
            for item in items {
                if let Item::Use(u) = item
                    && !has_test_cfg(&u.attrs)
                {
                    collect_use_tree(&mut Vec::new(), &u.tree, &mut local);
                }
            }
        }
        let mut next = if can_inherit && local.remove("@super").is_some() {
            self.scope.clone()
        } else {
            Scope::new()
        };
        next.extend(local);
        let prev = std::mem::replace(&mut self.scope, next);
        items.iter().for_each(|i| self.visit_item(i));
        self.scope = prev;
    }

    fn visit_mod(&mut self, m: &syn::ItemMod) {
        let (attr, name) = (extract_path_attr(&m.attrs), m.ident.to_string());
        let Some((_, items)) = &m.content else {
            let [a, b] = match attr.as_deref() {
                Some(r) => [self.exp_dir.join(r), self.file_dir.join(r)],
                None => [
                    self.imp_dir.join(format!("{name}.rs")),
                    self.imp_dir.join(&name).join("mod.rs"),
                ],
            };
            for c in [normalize_path(&a), normalize_path(&b)] {
                if self.known.contains(&c) {
                    self.out.1[usize::from(self.in_test)].push(c);
                    break;
                }
            }
            return;
        };
        let next = normalize_path(
            &attr.map_or_else(|| self.imp_dir.join(&name), |r| self.exp_dir.join(r)),
        );
        let pi = std::mem::replace(&mut self.imp_dir, next.clone());
        let pe = std::mem::replace(&mut self.exp_dir, next);
        self.visit_items(items, true);
        (self.imp_dir, self.exp_dir) = (pi, pe);
    }
}

macro_rules! guard_visit {
    ($($m:ident : $t:ty),+ $(,)?) => {
        $(fn $m(&mut self, n: &'ast $t) { self.with_cfg(&n.attrs, |v| visit::$m(v, n)); })+
    };
}

impl<'ast> Visit<'ast> for FileVisitor<'_> {
    fn visit_item(&mut self, item: &'ast Item) {
        self.with_cfg(item_attrs(item), |t| match item {
            Item::Mod(m) => t.visit_mod(m),
            _ => visit::visit_item(t, item),
        });
    }

    guard_visit!(
        visit_impl_item_fn: syn::ImplItemFn,
        visit_impl_item_const: syn::ImplItemConst,
        visit_trait_item_fn: syn::TraitItemFn,
        visit_local: syn::Local,
        visit_stmt_macro: syn::StmtMacro,
        visit_expr_block: syn::ExprBlock,
        visit_expr_if: syn::ExprIf,
        visit_expr_call: syn::ExprCall,
        visit_expr_macro: syn::ExprMacro,
        visit_arm: syn::Arm,
    );

    fn visit_pat(&mut self, p: &'ast Pat) {
        if !matches!(p, Pat::Path(_)) {
            visit::visit_pat(self, p);
        }
    }

    fn visit_block(&mut self, block: &'ast Block) {
        let prev = self.scope.clone();
        if !self.in_test {
            for s in &block.stmts {
                if let Stmt::Item(Item::Use(u)) = s
                    && !has_test_cfg(&u.attrs)
                {
                    collect_use_tree(&mut Vec::new(), &u.tree, &mut self.scope);
                }
            }
        }
        visit::visit_block(self, block);
        self.scope = prev;
    }

    fn visit_expr_path(&mut self, ep: &'ast ExprPath) {
        if !self.in_test
            && ep.qself.is_none()
            && let Some(op) = classify_fs_path(&ep.path, &self.scope)
        {
            *self.out.2.entry(op).or_insert(0) += 1;
        }
        visit::visit_expr_path(self, ep);
    }

    fn visit_macro(&mut self, mac: &'ast Macro) {
        let last = mac.path.segments.last();
        if last.is_some_and(|s| s.ident == "include")
            && let Ok(lit) = mac.parse_body::<syn::LitStr>()
        {
            let p = normalize_path(&self.file_dir.join(lit.value()));
            if self.known.contains(&p) {
                self.out.1[usize::from(self.in_test)].push(p);
            }
        }
    }
}

fn collect_use_tree(pre: &mut Vec<String>, tree: &UseTree, scope: &mut Scope) {
    let mut add = |orig: String, alias: Option<String>| {
        if (orig == "self" && *pre == ["std", "fs"]) || (orig == "fs" && *pre == ["std"]) {
            scope.insert(alias.unwrap_or_else(|| "fs".into()), "@fs".into());
        } else if *pre == ["std", "fs"] && (has_word(TYPES, &orig) || has_word(FNS, &orig)) {
            scope.insert(alias.unwrap_or_else(|| orig.clone()), orig);
        }
    };
    match tree {
        UseTree::Path(p) => {
            pre.push(p.ident.to_string());
            collect_use_tree(pre, &p.tree, scope);
            pre.pop();
        }
        UseTree::Group(g) => g.items.iter().for_each(|i| collect_use_tree(pre, i, scope)),
        UseTree::Name(n) => add(n.ident.to_string(), None),
        UseTree::Rename(r) => add(r.ident.to_string(), Some(r.rename.to_string())),
        UseTree::Glob(_) if *pre == ["super"] => {
            scope.insert("@super".into(), "@super".into());
        }
        UseTree::Glob(_) if *pre == ["std", "fs"] => {
            for s in TYPES.split_whitespace().chain(FNS.split_whitespace()) {
                scope.insert(s.into(), s.into());
            }
        }
        UseTree::Glob(_) => {}
    }
}

fn classify_fs_path(path: &syn::Path, scope: &Scope) -> Option<String> {
    let owned: Vec<String> = path.segments.iter().map(|s| s.ident.to_string()).collect();
    let s: Vec<&str> = owned.iter().map(String::as_str).collect();
    let res = s.first().and_then(|a| scope.get(*a)).map(String::as_str);
    match s.as_slice() {
        ["std", "os", _, "fs", ..] => None,
        ["std", "fs", op, ..] => (!has_word(EXEMPT, op)).then(|| s[2..].join("::")),
        _ if path.leading_colon.is_some() => None,
        ["fs", op, ..] => (!has_word(EXEMPT, op)).then(|| s[1..].join("::")),
        [_, op, ..] if res == Some("@fs") => (!has_word(EXEMPT, op)).then(|| s[1..].join("::")),
        [_] => res.filter(|c| has_word(FNS, c)).map(Into::into),
        [_, rest @ ..] if !rest.is_empty() => {
            if let Some(c) = res.filter(|c| has_word(TYPES, c)) {
                return Some(format!("{c}::{}", rest.join("::")));
            }
            let ctor = matches!(
                s.as_slice(),
                ["File", "open" | "create" | "create_new" | "options"]
                    | ["OpenOptions" | "DirBuilder", "new"]
            );
            ctor.then(|| s.join("::"))
        }
        _ => None,
    }
}

fn has_test_cfg(attrs: &[Attribute]) -> bool {
    attrs
        .iter()
        .any(|a| a.path().is_ident("cfg") && a.parse_args::<Meta>().is_ok_and(|m| is_pos_test(&m)))
}

fn is_pos_test(meta: &Meta) -> bool {
    match meta {
        Meta::Path(p) => p.is_ident("test"),
        Meta::List(l) if l.path.is_ident("all") || l.path.is_ident("any") => l
            .parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
            .is_ok_and(|xs| xs.iter().any(is_pos_test)),
        _ => false,
    }
}

fn extract_path_attr(attrs: &[Attribute]) -> Option<String> {
    for a in attrs {
        if a.path().is_ident("path")
            && let Meta::NameValue(nv) = &a.meta
            && let Expr::Lit(e) = &nv.value
            && let syn::Lit::Str(s) = &e.lit
        {
            return Some(s.value());
        }
    }
    None
}

fn item_attrs(i: &Item) -> &[Attribute] {
    match i {
        Item::Const(x) => &x.attrs,
        Item::Enum(x) => &x.attrs,
        Item::Fn(x) => &x.attrs,
        Item::Impl(x) => &x.attrs,
        Item::Macro(x) => &x.attrs,
        Item::Mod(x) => &x.attrs,
        Item::Static(x) => &x.attrs,
        Item::Struct(x) => &x.attrs,
        Item::Trait(x) => &x.attrs,
        Item::Use(x) => &x.attrs,
        _ => &[],
    }
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        if c == Component::ParentDir {
            out.pop();
        } else if c != Component::CurDir {
            out.push(c.as_os_str());
        }
    }
    out
}

#[cfg(test)]
#[path = "fs_guard_tests.rs"]
mod tests;
