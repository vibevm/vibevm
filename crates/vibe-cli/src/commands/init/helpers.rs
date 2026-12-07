//! Path helpers, display utils, report rendering, file-ensurance, and
//! templates for `vibe init`.

use crate::cli::InitArgs;
use crate::output;
use crate::output::language::{Role, hint, paint};
use anyhow::{Context, Result};
use serde::Serialize;
use std::fs;
use std::path::Path;
use vibe_core::manifest::{Lockfile, SpecFormat};

pub(super) struct ProjectCreation {
    pub role: &'static str,
    pub name: String,
    pub path: String,
    pub outcomes: Vec<Outcome>,
}

impl ProjectCreation {
    pub fn report(&self, ctx: &output::Context) -> Result<()> {
        report(ctx, self.role, &self.name, &self.path, &self.outcomes)
    }
}

pub(super) fn resolve_name(args: &InitArgs, path: &Path) -> Result<String> {
    if let Some(n) = &args.name {
        return Ok(n.clone());
    }
    let basename = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("project");
    Ok(basename.to_string())
}

pub(super) fn relative_to_root(root: &Path, full: &Path) -> String {
    let stripped = full.strip_prefix(root).unwrap_or(full);
    display_pathbuf(stripped)
}

pub(super) fn display_pathbuf(p: &Path) -> String {
    // Display with forward slashes — consistent across macOS/Linux/Windows.
    let s = p.display().to_string();
    s.replace('\\', "/")
}

/// Canonicalize and strip Windows UNC (`\\?\`) prefix where present.
pub(super) fn canonical_no_unc(path: &Path) -> Result<std::path::PathBuf> {
    let canon = path
        .canonicalize()
        .with_context(|| format!("canonicalizing `{}`", path.display()))?;
    Ok(strip_unc(canon))
}

#[cfg(windows)]
pub(super) fn strip_unc(p: std::path::PathBuf) -> std::path::PathBuf {
    let s = p.as_os_str().to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        std::path::PathBuf::from(rest)
    } else {
        p
    }
}

#[cfg(not(windows))]
pub(super) fn strip_unc(p: std::path::PathBuf) -> std::path::PathBuf {
    p
}

/// Re-export for sibling command modules.
pub(crate) fn strip_unc_public(p: std::path::PathBuf) -> std::path::PathBuf {
    strip_unc(p)
}

/// Prefer the user-supplied display (e.g. `.`) if it still points at the
/// canonical path; otherwise fall back to the canonical (UNC-stripped) form.
pub(super) fn normalize_display(requested: &Path, canonical: &Path) -> String {
    let requested_matches = requested
        .canonicalize()
        .map(|c| strip_unc(c) == *canonical)
        .unwrap_or(false);
    if requested_matches {
        display_pathbuf(requested)
    } else {
        display_pathbuf(canonical)
    }
}

pub(crate) fn current_timestamp_utc() -> String {
    vibe_core::timestamp::now_utc()
}

/// `role` is the noun the trailer names the result by — `project` or
/// `package` — so a package scaffold is never reported as a project.
pub(super) fn report(
    ctx: &output::Context,
    role: &str,
    name: &str,
    display_root: &str,
    outcomes: &[Outcome],
) -> Result<()> {
    let human = human_counts(outcomes);
    let mut rows: Vec<Outcome> = Vec::new();
    for outcome in outcomes {
        if let Some(previous) = rows.iter_mut().find(|row| row.path == outcome.path) {
            if outcome.action == Action::Created {
                previous.action = Action::Created;
            }
        } else {
            rows.push(outcome.clone());
        }
    }
    let outcomes = rows.as_slice();
    let created = outcomes
        .iter()
        .filter(|o| o.action == Action::Created)
        .count();
    let kept = outcomes
        .iter()
        .filter(|o| o.action != Action::Created)
        .count();

    if ctx.is_json() {
        use vibe_wire::generated::init_report::{
            InitReport, Outcome as WireOutcome, OutcomeAction,
        };
        let payload = InitReport {
            ok: true,
            command: "init".to_string(),
            project: name.to_string(),
            path: display_root.to_string(),
            created: u32::try_from(created).unwrap_or(u32::MAX),
            kept: u32::try_from(kept).unwrap_or(u32::MAX),
            outcomes: outcomes
                .iter()
                .map(|o| WireOutcome {
                    path: o.path.clone(),
                    action: match o.action {
                        Action::Created => OutcomeAction::Created,
                        Action::Kept | Action::Regenerated => OutcomeAction::Kept,
                    },
                    reason: o.reason.to_string(),
                })
                .collect(),
        };
        ctx.emit_json(&payload)?;
        return Ok(());
    }

    if ctx.is_quiet() {
        ctx.summary(&format!(
            "vibe init: {created} created, {kept} kept in `{display_root}`"
        ));
        return Ok(());
    }

    let (created, regenerated, kept) = human;
    ctx.block(&next_steps(role, outcomes));
    let mut what = format!(
        "initialized {role} {name} · {created} file{} created",
        if created == 1 { "" } else { "s" }
    );
    if regenerated > 0 {
        what.push_str(&format!(" · {regenerated} regenerated"));
    }
    if kept > 0 {
        what.push_str(&format!(" · {kept} kept"));
    }
    let record = canonical_no_unc(Path::new(display_root))
        .map(|p| display_pathbuf(&p))
        .unwrap_or_else(|_| display_root.to_owned());
    ctx.trailer_at(&what, &record);
    Ok(())
}

fn human_counts(outcomes: &[Outcome]) -> (usize, usize, usize) {
    let mut paths = std::collections::BTreeMap::new();
    for outcome in outcomes {
        let action = paths.entry(&outcome.path).or_insert(Action::Kept);
        if outcome.action == Action::Regenerated
            || (*action != Action::Regenerated && outcome.action == Action::Created)
        {
            *action = outcome.action;
        }
    }
    paths
        .values()
        .fold((0, 0, 0), |(c, r, k), action| match action {
            Action::Created => (c + 1, r, k),
            Action::Regenerated => (c, r + 1, k),
            Action::Kept => (c, r, k + 1),
        })
}

fn next_steps(role: &str, outcomes: &[Outcome]) -> String {
    if role == "package"
        && let Some(manifest) = outcomes.iter().find(|o| o.reason == "package manifest")
    {
        return format!(
            "  {}\n  {}\n  {}\n  {}",
            hint("edit the package manifest next"),
            manifest.path,
            hint("install a package, for example"),
            paint(Role::Accent, "vibe install org.vibevm.world/wal"),
        );
    }
    format!(
        "  {}\n  {}\n  {}\n  {}\n  {}",
        hint("edit these as your project takes shape"),
        vibe_core::machine_json_path(&vibe_core::layout::current_boot_dir().join("00-core.md")),
        vibe_core::machine_json_path(&vibe_core::layout::current_specs_root().join("common")),
        hint("install a package, for example"),
        paint(Role::Accent, "vibe install org.vibevm.world/wal"),
    )
}

#[cfg(test)]
#[test]
fn human_counts_created_then_regenerated() {
    let outcomes = [Action::Created, Action::Regenerated].map(|action| Outcome {
        path: "CLAUDE.md".into(),
        action,
        reason: "boot artifact",
    });
    assert_eq!(human_counts(&outcomes), (0, 1, 0));
}

#[cfg(test)]
#[test]
fn ensure_vibedeps_gitignored_appends_once_and_preserves_existing_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let gitignore = dir.path().join(".gitignore");
    fs::write(&gitignore, "# custom\nbuild/").unwrap();

    let first = ensure_vibedeps_gitignored(dir.path()).unwrap();
    assert!(first.is_some());
    let expected = format!(
        "/{}/",
        vibe_core::machine_json_path(&vibe_core::layout::current_vibedeps_root())
    );
    let content = fs::read_to_string(&gitignore).unwrap();
    assert_eq!(content, format!("# custom\nbuild/\n{expected}\n"));

    let second = ensure_vibedeps_gitignored(dir.path()).unwrap();
    assert!(second.is_none(), "second call must be idempotent");
    assert_eq!(fs::read_to_string(&gitignore).unwrap(), content);
}

// ==== Templates ============================================================
//
// The project-facing content `vibe init` writes lives as data under
// `crates/vibe-cli/templates/` and is pulled in with `include_str!`: code
// renders, data carries the prose. `.gitattributes` pins the tree to LF, so
// the bytes `include_str!` embeds are the bytes the e2e tests expect.

pub(super) const BOOT_90_USER_TEMPLATE: &str = include_str!("../../../templates/boot-90-user.md");

pub(super) fn boot_00_core_template(project_name: &str) -> String {
    include_str!("../../../templates/boot-00-core.md").replace("{project_name}", project_name)
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-085#INIT-GITIGNORE-ROOT")]
pub(super) const ROOT_GITIGNORE_TEMPLATE: &str = include_str!("../../../templates/root-gitignore");

/// The whole `.vibe/.gitignore` of a new project: everything below `.vibe/`
/// stays out of git except `skills/`, which holds another coding agent's
/// skills, authored project content (PROP-085 `#SKILLS-DIRECTORY-IS-FOREIGN`).
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-085#INIT-GITIGNORE-INNER")]
pub(super) const VIBE_DIR_GITIGNORE: &str = "*\n!skills/\n!skills/**\n";
pub(super) fn generate_boot_artifacts(ctx: &output::Context, path: &Path) -> Result<Vec<Outcome>> {
    // Include the publication owner's coordination file and optional static
    // lane: JSON reports the complete written footprint, not just boot text.
    let mut artifacts = vec![
        vibe_core::layout::current_boot_index(),
        vibe_core::layout::current_boot_dir().join(vibe_core::layout::BOOT_ARTIFACTS_LOCK),
        std::path::PathBuf::from("CLAUDE.md"),
        std::path::PathBuf::from("AGENTS.md"),
        std::path::PathBuf::from("GEMINI.md"),
    ];
    let workspace = vibe_workspace::Workspace::load(path)
        .with_context(|| "loading the new project to generate its boot artifacts")?;
    // Package creation can regenerate an existing host. Keep its declared
    // dialect; an unspecified target retains the mixed/Markdown lane.
    let spec_format = workspace
        .root_manifest
        .consumer_node()
        .and_then(|node| node.spec_format)
        .unwrap_or(SpecFormat::Mixed);
    artifacts.push(
        vibe_core::layout::current_boot_dir()
            .join(vibe_workspace::boot_artifacts::static_file(spec_format)),
    );
    let preexisting: Vec<bool> = artifacts.iter().map(|f| path.join(f).exists()).collect();
    vibe_workspace::install::regenerate_boot_with_spec_format(&workspace, spec_format)
        .with_context(|| "generating the boot artifacts")?;

    let mut outcomes = Vec::with_capacity(artifacts.len());
    for (artifact, &existed) in artifacts.iter().zip(&preexisting) {
        if !path.join(artifact).is_file() {
            continue;
        }
        let coordination = artifact
            .file_name()
            .is_some_and(|name| name == vibe_core::layout::BOOT_ARTIFACTS_LOCK);
        let rel = display_pathbuf(artifact);
        let action = if !existed {
            ctx.created(&rel);
            Action::Created
        } else if coordination {
            ctx.skipped(&rel, "retained");
            Action::Kept
        } else {
            ctx.updated(&rel, "regenerated");
            Action::Regenerated
        };
        outcomes.push(Outcome {
            path: rel,
            action,
            reason: if coordination {
                "boot coordination file"
            } else {
                "boot artifact"
            },
        });
    }
    Ok(outcomes)
}

#[derive(Debug, Clone, Serialize)]
pub(super) struct Outcome {
    pub(super) path: String,
    pub(super) action: Action,
    pub(super) reason: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Action {
    Created,
    Kept,
    Regenerated,
}

pub(super) fn ensure_file(
    ctx: &output::Context,
    root: &Path,
    path: &Path,
    content: &str,
    reason: &'static str,
) -> Result<Outcome> {
    if let Some(parent) = path.parent() {
        ensure_dir(parent)?;
    }
    let rel = relative_to_root(root, path);
    if path.exists() {
        ctx.skipped(&rel, "already exists");
        return Ok(Outcome {
            path: rel,
            action: Action::Kept,
            reason,
        });
    }
    fs::write(path, content).with_context(|| format!("writing `{}`", path.display()))?;
    ctx.created(&rel);
    Ok(Outcome {
        path: rel,
        action: Action::Created,
        reason,
    })
}

pub(super) fn ensure_dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path).with_context(|| format!("creating `{}`", path.display()))
}

/// Ensure the project-root `.gitignore` protects the L3 personal-settings file
/// (PROP-040 §9 `#gitignore-autogen`): `/.vibe/settings.local.toml` must never
/// be accidentally committed. Idempotent — if the file already ignores the local
/// settings basename (any line naming `settings.local.toml`), this is a no-op;
/// otherwise it appends a small section, preserving all existing content.
/// Returns `Some(Outcome)` only when it appended, `None` when already covered or
/// no root `.gitignore` is present (the step-5 `ensure_file` owns creation).
pub(super) fn ensure_local_settings_gitignored(root: &Path) -> Result<Option<Outcome>> {
    let path = root.join(".gitignore");
    let existing = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(_) => return Ok(None),
    };
    // Marker: any line that ignores the local settings file. Match the
    // distinctive basename so an operator's own spelling still counts.
    if existing
        .lines()
        .any(|line| line.contains("settings.local.toml"))
    {
        return Ok(None);
    }
    let mut content = existing;
    if !content.ends_with('\n') {
        content.push('\n');
    }
    content.push_str(
        "\n# vibevm personal settings (L3 — never committed; PROP-040 §9 #gitignore-autogen)\n\
         /.vibe/settings.local.toml\n\
         /.vibe/*.local.toml\n",
    );
    fs::write(&path, &content)
        .with_context(|| format!("appending L3 settings entry to `{}`", path.display()))?;
    Ok(Some(Outcome {
        path: relative_to_root(root, &path),
        action: Action::Created,
        reason: "gitignore: L3 personal settings",
    }))
}

/// Keep the author's bytes intact. Look backwards so an exception after the
/// recursive rule (including one for a single boot file) takes precedence.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-085#INIT-NEVER-REWRITES-AN-EXISTING-GITIGNORE"
)]
pub(super) fn ensure_boot_lock_gitignored(root: &Path) -> Result<Option<Outcome>> {
    use std::io::Write;

    let path = root.join(".gitignore");
    let existing = fs::read(&path).with_context(|| format!("reading `{}`", path.display()))?;
    for line in existing.rsplit(|&b| b == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let end = line.iter().rposition(|&b| b != b' ').map_or(0, |i| i + 1);
        match &line[..end] {
            b"**/.vibe-boot-*" | b".vibe-boot-*" => return Ok(None),
            [b'!', pattern @ ..] => {
                let basename = pattern.rsplit(|&b| b == b'/').next().unwrap_or_default();
                if basename.starts_with(b".vibe-boot-") || matches!(basename, b"*" | b"**") {
                    break;
                }
            }
            _ => {}
        }
    }

    let suffix: &[u8] = if existing.is_empty() || existing.ends_with(b"\n") {
        b"**/.vibe-boot-*\n"
    } else {
        b"\n**/.vibe-boot-*\n"
    };
    fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .and_then(|mut file| file.write_all(suffix))
        .with_context(|| format!("appending boot-lock rule to `{}`", path.display()))?;
    Ok(Some(Outcome {
        path: relative_to_root(root, &path),
        action: Action::Created,
        reason: "gitignore: boot locks",
    }))
}

/// Idempotently append `/vibevm/vibedeps/` to the project root `.gitignore`
/// when `vibe init --no-commit-deps` opts out of committing materialized slots.
/// Preserves all existing bytes in `.gitignore`.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW"
)]
pub(super) fn ensure_vibedeps_gitignored(root: &Path) -> Result<Option<Outcome>> {
    use std::io::Write;

    let path = root.join(".gitignore");
    let existing = fs::read(&path).with_context(|| format!("reading `{}`", path.display()))?;
    let deps_rel = vibe_core::machine_json_path(&vibe_core::layout::current_vibedeps_root());
    let anchored = format!("/{deps_rel}/");
    let anchored_no_slash = format!("/{deps_rel}");
    let unanchored = format!("{deps_rel}/");

    for line in existing.rsplit(|&b| b == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let end = line.iter().rposition(|&b| b != b' ').map_or(0, |i| i + 1);
        let trimmed = &line[..end];
        if trimmed == anchored.as_bytes()
            || trimmed == anchored_no_slash.as_bytes()
            || trimmed == unanchored.as_bytes()
            || trimmed == deps_rel.as_bytes()
        {
            return Ok(None);
        }
        if let Some(negated) = trimmed.strip_prefix(b"!")
            && (negated == anchored.as_bytes()
                || negated == anchored_no_slash.as_bytes()
                || negated == unanchored.as_bytes()
                || negated == deps_rel.as_bytes())
        {
            break;
        }
    }

    let suffix = if existing.is_empty() || existing.ends_with(b"\n") {
        format!("{anchored}\n")
    } else {
        format!("\n{anchored}\n")
    };
    fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .and_then(|mut file| file.write_all(suffix.as_bytes()))
        .with_context(|| format!("appending vibedeps ignore rule to `{}`", path.display()))?;
    Ok(Some(Outcome {
        path: relative_to_root(root, &path),
        action: Action::Created,
        reason: "gitignore: vibedeps",
    }))
}

pub(super) fn ensure_empty_lockfile(ctx: &output::Context, root: &Path) -> Result<Outcome> {
    let path = root.join(Lockfile::FILENAME);
    let rel = relative_to_root(root, &path);
    if path.exists() {
        ctx.skipped(&rel, "already exists");
        return Ok(Outcome {
            path: rel,
            action: Action::Kept,
            reason: "lockfile",
        });
    }
    let lockfile = Lockfile::empty(
        format!("vibe {}", env!("CARGO_PKG_VERSION")),
        current_timestamp_utc(),
    );
    lockfile.write(&path)?;
    ctx.created(&rel);
    Ok(Outcome {
        path: rel,
        action: Action::Created,
        reason: "lockfile",
    })
}

// ==== Escaping =============================================================
//
// A scaffold pastes a display title into a Markdown README and an XML page.
// The title is derived from package names, which are kebab-case today, but
// the writers do not lean on that: each escapes for the format it writes.

/// Text for a Markdown line: no raw HTML can open (`<`, `>`, `&` become
/// entities, which CommonMark renders as the characters) and no code span
/// can start (a backtick is backslash-escaped).
pub(super) fn markdown_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '`' => out.push_str("\\`"),
            _ => out.push(c),
        }
    }
    out
}

/// Text for an XML element or a double-quoted attribute: the specials an
/// XML reader would take as markup, and the quote that would end the value.
pub(super) fn xml_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}
