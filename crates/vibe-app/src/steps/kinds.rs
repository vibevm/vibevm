//! One step of each kind, run by reusing the installer modules
//! (`PROP-065#kinds`). Every child streams its output live.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-065#kinds");

use specmark::spec;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use std::cell::RefCell;

use vibe_core::manifest::{
    ArchiveFormatDecl, NativeFormatDecl, StepDecl, StepKind, StepOrigin, StepPhase,
};
use vibe_core::progress::transfer::Purpose;
use vibe_core::remap::{Artifact, ArtifactKind, Locator};

use crate::error::{AppError, InstallerError, StepError};
use crate::index::AuthoredCommands;
use crate::installer::archive::{self, ArchiveFormat};
use crate::installer::native::{self, NativeKind};
use crate::installer::source_build::{self, digest_of};
use crate::installer::{self, ChildIo, FetchWatch, ServedBy, TransferFacts, io, run_child, shell};

use super::template::{self, Vars};

/// What a migration step sees beside the ordinary step inputs
/// (PROP-075 `#MIGRATION-DECLARATION`): the entry it belongs to, the shared
/// work directory the export writes into and the import reads from, and
/// both installations' roots and versions. Its presence is also what makes
/// a step a *migration* step: no `VIBE_OUT`, no `VIBE_SOURCES`, no
/// `$out` — a migration produces no payload.
pub(crate) struct MigrationEnv<'a> {
    pub id: &'a str,
    pub work: &'a Path,
    pub from_app_root: &'a Path,
    pub from_version: &'a str,
    pub to_app_root: &'a Path,
    pub to_version: &'a str,
}

/// What an ecosystem-adapter verb sees beside the ordinary step inputs
/// (PROP-075 `#ECOSYSTEM-ADAPTER`): the adapter it belongs to, the items
/// it was handed, and the file a `list` verb writes its answer into. Its
/// presence is also what makes a step an *adapter* step: the items are
/// appended to a `recipe`'s argv as separate elements, and there is no
/// `VIBE_OUT` and no `VIBE_SOURCES`, because an adapter produces no
/// payload.
pub(crate) struct EcosystemEnv<'a> {
    pub id: &'a str,
    /// The items, verbatim and opaque; empty for a verb that takes none.
    pub items: &'a [String],
    /// `VIBE_ECOSYSTEM_LIST` — where a `list` verb writes one item per
    /// line. Set for every verb, so one script can serve two of them.
    pub list: &'a Path,
}

/// What a step sees: its directories, variables and the operation flags.
pub(crate) struct StepContext<'a> {
    pub http_client: Option<&'a vibe_package_source::OperationHttpClient>,
    /// This invocation's extra request headers (`PROP-075#DOWNLOAD-HEADERS`).
    pub download_headers: Option<&'a vibe_core::download_headers::DownloadHeaders>,
    pub work: &'a Path,
    pub package_root: &'a Path,
    pub cache_root: &'a Path,
    pub vars: Vars<'a>,
    pub platform: &'a str,
    pub arch: &'a str,
    /// The placed or registered root for `finish` steps, the intended one
    /// for `prepare` shell steps (`VIBE_APP_ROOT`).
    pub app_root: &'a Path,
    pub phase: StepPhase,
    pub offline: bool,
    pub force: bool,
    pub update_in_place: bool,
    /// The step's run log, progress task, relay and interrupt.
    pub io: ChildIo<'a>,
    /// `VIBE_FEATURE_<ID>` and `VIBE_PARAM_<ID>` (`PROP-065#templates`).
    pub env: &'a [(String, String)],
    /// The invocation's remap resolution point (`PROP-066#locator`): every
    /// input of this step asks it where the bytes may come from.
    pub remap: &'a Locator,
    /// The package key (`<group>/<name>@<version>`) a `scope` row matches
    /// and a `package` row is keyed on.
    pub package_key: &'a str,
    /// Where each input records the candidate that served it
    /// (`PROP-066#provenance`). The runner reads it after the step and
    /// puts it in `steps.json` and the run record.
    pub served: &'a RefCell<Vec<ServedBy>>,
    /// What this step's downloads tell the journal (`PROP-068#transfer`).
    pub transfer: &'a TransferFacts,
    /// Present only for a migration entry's `export` or `import`
    /// (`PROP-075#MIGRATION-DECLARATION`).
    pub migration: Option<&'a MigrationEnv<'a>>,
    /// Present only for an ecosystem adapter's verb
    /// (`PROP-075#ECOSYSTEM-ADAPTER`). It may be set **beside**
    /// `migration`, which is exactly what a synthesised
    /// `ecosystem:<id>` entry is: a migration side that is an adapter verb.
    pub ecosystem: Option<&'a EcosystemEnv<'a>>,
}

impl StepContext<'_> {
    /// The artifact identity one input of `step` is asked about.
    fn artifact(&self, step: String) -> Artifact {
        Artifact::new(ArtifactKind::AppInput)
            .with_package(self.package_key)
            .with_step(step)
    }

    fn watch(&self, size: Option<u64>, purpose: Purpose) -> FetchWatch<'_> {
        FetchWatch {
            http_client: self.http_client,
            download_headers: self.download_headers,
            size,
            task: self.io.task,
            interrupt: self.io.interrupt,
            facts: Some(self.transfer),
            purpose: Some(purpose),
            remapped_from: None,
        }
    }
}

/// The kept verified input of an `archive` or `native` step.
pub(crate) fn input_file(work: &Path, step: &StepDecl) -> PathBuf {
    let extension = match &step.kind {
        StepKind::Native {
            format: NativeFormatDecl::Exe,
            ..
        } => ".exe",
        StepKind::Native {
            format: NativeFormatDecl::Msi,
            ..
        } => ".msi",
        _ => "",
    };
    work.join("inputs").join(format!("{}{extension}", step.id))
}

/// Run one step; a shell or native step returns its uninstall data.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-065#kinds")]
pub(crate) fn run(cx: &StepContext<'_>, step: &StepDecl) -> Result<AuthoredCommands, AppError> {
    run_selected(cx, step, None)
}
pub(super) fn run_selected(
    cx: &StepContext<'_>,
    step: &StepDecl,
    option: Option<&vibe_core::manifest::InstallerOptionDecl>,
) -> Result<AuthoredCommands, AppError> {
    let what = match step.origin {
        StepOrigin::PreInstall => "pre_install".to_owned(),
        StepOrigin::PostInstall => "post_install".to_owned(),
        StepOrigin::Authored => format!("{} step `{}`", step.kind.name(), step.id),
    };
    let out = cx.work.join("out");
    match &step.kind {
        StepKind::Sources { sources } => {
            let fetched = sources
                .iter()
                .map(|source| {
                    let (fetched, served) = source_build::fetch(
                        cx.cache_root,
                        cx.package_root,
                        source,
                        cx.offline,
                        &cx.watch(None, Purpose::PackageSource),
                        cx.remap,
                        &cx.artifact(step.id.clone()),
                    )?;
                    if let Some(served) = served {
                        cx.served.borrow_mut().push(served);
                    }
                    Ok(fetched)
                })
                .collect::<Result<Vec<_>, AppError>>()?;
            let notes = source_build::lay_out(&cx.work.join("sources"), &fetched)?;
            report_notes(cx, &notes);
        }
        StepKind::Archive {
            format,
            source,
            sha256,
            size,
            payload_root,
        } => {
            let file = verified_input(cx, step, source, sha256, *size)?;
            if let Some(opt) = option
                && let Some(binding) = opt.npm_runtime.as_ref().filter(|b| b.step == step.id)
            {
                crate::verify_npm_runtime_archive_interruptible(
                    opt,
                    binding,
                    &file,
                    cx.io.interrupt,
                )
                .map_err(|reason| crate::error::InstallerError::Archive { reason })?;
                if binding.bundle {
                    let mut probe = Command::new("node");
                    probe
                        .arg("--version")
                        .env_remove("NODE_OPTIONS")
                        .env_remove("NODE_PATH");
                    if let Some((_, path)) = cx
                        .env
                        .iter()
                        .rev()
                        .find(|(k, _)| k.eq_ignore_ascii_case("PATH"))
                    {
                        probe.env("PATH", path);
                    }
                    let actual = probe
                        .output()
                        .ok()
                        .filter(|o| o.status.success())
                        .and_then(|o| {
                            semver::Version::parse(
                                String::from_utf8_lossy(&o.stdout)
                                    .trim()
                                    .trim_start_matches('v'),
                            )
                            .ok()
                        });
                    if !actual.is_some_and(|v| binding.accepts_node(&v) == Ok(true)) {
                        return Err(crate::error::InstallerError::Archive {
                            reason: format!(
                                "npm bundle needs Node {} on the selected PATH",
                                binding.node_range
                            ),
                        }
                        .into());
                    }
                }
            }
            let format = match format {
                ArchiveFormatDecl::Zip => ArchiveFormat::Zip,
                ArchiveFormatDecl::TarGz => ArchiveFormat::TarGz,
            };
            let notes = extract_into(
                cx.work,
                &step.id,
                &file,
                format,
                payload_root.as_deref(),
                &out,
            )?;
            report_notes(cx, &notes);
        }
        StepKind::Recipe {
            interpreter,
            script,
        } => {
            let mut command = source_build::script_command(*interpreter, cx.package_root, script)?;
            command.current_dir(cx.work);
            // The items of an `install` or `remove` verb reach the script
            // as **separate argv elements** appended to its own argv, and
            // are never interpolated into a command string: the script
            // reads them as `"$@"`. This is the whole of the injection
            // rule, and it is why those two verbs must be `recipe` steps
            // (`PROP-075#ECOSYSTEM-ADAPTER`).
            if let Some(ecosystem) = cx.ecosystem {
                command.args(ecosystem.items);
            }
            environment(cx, &mut command);
            run_child(&mut command, &what, &cx.io)?;
        }
        StepKind::Shell {
            command,
            interpreter,
            force_install,
            update,
            uninstall,
            force_uninstall,
        } => {
            let script = if cx.force {
                force_install.as_deref().unwrap_or(command)
            } else if cx.update_in_place {
                update.as_deref().unwrap_or(command)
            } else {
                command
            };
            let current_dir = match (cx.migration, cx.ecosystem, cx.phase) {
                // A migration step runs in the shared work directory, the
                // one place both sides of an entry agree on
                // (`PROP-075#MIGRATION-DECLARATION`).
                (Some(migration), _, _) => migration.work,
                // An adapter verb runs in the run's own work directory
                // (`PROP-075#ECOSYSTEM-ADAPTER`).
                (None, Some(_), _) => cx.work,
                (None, None, StepPhase::Prepare) => cx.package_root,
                (None, None, StepPhase::Finish) => cx.app_root,
            };
            let mut child = shell::command(*interpreter, script, current_dir, cx.app_root)?;
            environment(cx, &mut child);
            run_child(&mut child, &what, &cx.io)?;
            return Ok(AuthoredCommands {
                uninstall: uninstall.clone(),
                force_uninstall: force_uninstall.clone(),
                update: None,
                interpreter: *interpreter,
            });
        }
        StepKind::Native {
            format,
            source,
            sha256,
            arguments,
            force_arguments,
            uninstall,
            force_uninstall,
        } => {
            let kind = match format {
                NativeFormatDecl::Exe => NativeKind::Exe,
                NativeFormatDecl::Msi => NativeKind::Msi,
            };
            if !cfg!(windows) {
                return Err(InstallerError::WindowsOnly {
                    method: kind.as_str(),
                }
                .into());
            }
            let file = verified_input(cx, step, source, sha256, None)?;
            let arguments = match (cx.force, force_arguments) {
                (true, Some(forced)) => forced.as_slice(),
                _ => arguments.as_slice(),
            };
            native::run(kind, &file, arguments, cx.package_root, &cx.io)?;
            return Ok(AuthoredCommands {
                uninstall: uninstall.clone(),
                force_uninstall: force_uninstall.clone(),
                update: None,
                interpreter: None,
            });
        }
        StepKind::Copy { from, to } => {
            let base = match cx.phase {
                StepPhase::Prepare => out.as_path(),
                StepPhase::Finish => cx.app_root,
            };
            let to = template::expand(to, &cx.vars, &step.id, "to")?;
            copy(cx.package_root, from, base, &to, &step.id)?;
        }
        // The runner delivers agent steps itself (`super::agent`,
        // `PROP-064`): they need the plan, the hooks and the run record;
        // env steps (`super::env`) need the user environment and the key.
        StepKind::Agent { .. } | StepKind::Env { .. } => {}
        StepKind::Wrapper(_) => {
            return Err(io(
                "running wrapper step",
                &out,
                std::io::Error::new(
                    std::io::ErrorKind::Unsupported,
                    format!("{what} is not yet implemented"),
                ),
            )
            .into());
        }
    }
    Ok(AuthoredCommands::default())
}

/// `VIBE_WORK`, `VIBE_SOURCES`, `VIBE_OUT`, `VIBE_PACKAGE`, `VIBE_PLATFORM`,
/// `VIBE_ARCH`, `VIBE_FEATURE_<ID>`, `VIBE_PARAM_<ID>`, and `VIBE_APP_ROOT`
/// for a finish step.
///
/// A **migration** step instead sees `VIBE_MIGRATION_ID`,
/// `VIBE_MIGRATION_WORK`, `VIBE_FROM_APP_ROOT`, `VIBE_FROM_VERSION`,
/// `VIBE_TO_APP_ROOT` and `VIBE_TO_VERSION` beside `VIBE_WORK`,
/// `VIBE_PACKAGE`, `VIBE_PLATFORM` and `VIBE_ARCH` — and no `VIBE_OUT` or
/// `VIBE_SOURCES` at all, because a migration produces no payload
/// (PROP-075 `#MIGRATION-DECLARATION`).
///
/// An **ecosystem adapter's** verb sees `VIBE_ECOSYSTEM_ID`,
/// `VIBE_ECOSYSTEM_ITEMS` (one item per line), `VIBE_ECOSYSTEM_ITEM_COUNT`
/// and `VIBE_ECOSYSTEM_LIST` (the file a `list` verb writes), also without
/// `VIBE_OUT` and `VIBE_SOURCES`, because an adapter produces no payload
/// either (PROP-075 `#ECOSYSTEM-ADAPTER`). The item strings are passed
/// verbatim: nothing is quoted, escaped, split or reordered.
fn environment(cx: &StepContext<'_>, command: &mut Command) {
    command
        .env("VIBE_PACKAGE", cx.package_root)
        .env("VIBE_PLATFORM", cx.platform)
        .env("VIBE_ARCH", cx.arch)
        .envs(cx.env.iter().map(|(name, value)| (name, value)));
    if let Some(ecosystem) = cx.ecosystem {
        let mut items = ecosystem.items.join("\n");
        if !items.is_empty() {
            items.push('\n');
        }
        command
            .env("VIBE_ECOSYSTEM_ID", ecosystem.id)
            .env("VIBE_ECOSYSTEM_ITEMS", items)
            .env(
                "VIBE_ECOSYSTEM_ITEM_COUNT",
                ecosystem.items.len().to_string(),
            )
            .env("VIBE_ECOSYSTEM_LIST", ecosystem.list);
    }
    if let Some(migration) = cx.migration {
        command
            .env("VIBE_WORK", migration.work)
            .env("VIBE_MIGRATION_ID", migration.id)
            .env("VIBE_MIGRATION_WORK", migration.work)
            .env("VIBE_FROM_APP_ROOT", migration.from_app_root)
            .env("VIBE_FROM_VERSION", migration.from_version)
            .env("VIBE_TO_APP_ROOT", migration.to_app_root)
            .env("VIBE_TO_VERSION", migration.to_version)
            .env_remove("VIBE_OUT")
            .env_remove("VIBE_SOURCES")
            .env_remove("VIBE_APP_ROOT");
        return;
    }
    if cx.ecosystem.is_some() {
        // The installation the verb configures, and no payload variables:
        // `VIBE_PACKAGE` is that version's package tree and
        // `VIBE_APP_ROOT` its application root.
        command
            .env("VIBE_WORK", cx.work)
            .env("VIBE_APP_ROOT", cx.app_root)
            .env_remove("VIBE_OUT")
            .env_remove("VIBE_SOURCES");
        return;
    }
    command
        .env("VIBE_WORK", cx.work)
        .env("VIBE_SOURCES", cx.work.join("sources"))
        .env("VIBE_OUT", cx.work.join("out"));
    if cx.phase == StepPhase::Finish {
        command.env("VIBE_APP_ROOT", cx.app_root);
    }
}

/// The step's input under `<work>/inputs/`, fetched only when no verified
/// copy is already in place (`PROP-065#resume`).
fn verified_input(
    cx: &StepContext<'_>,
    step: &StepDecl,
    source: &str,
    sha256: &str,
    size: Option<u64>,
) -> Result<PathBuf, AppError> {
    let file = input_file(cx.work, step);
    let digest = sha256.to_ascii_lowercase();
    let purpose = match step.kind {
        StepKind::Native { .. } => Purpose::NativeInput,
        _ => Purpose::Archive,
    };
    if digest_of(&file).ok().as_deref() == Some(digest.as_str()) {
        // A resume never re-fetches a verified input (`PROP-066#locator`).
        return Ok(file);
    }
    let filename = file
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("input")
        .to_owned();
    // The cross-run cache `sources` inputs have always had, now shared by
    // `archive` and `native` ones (`PROP-066#locator`): the bytes live at
    // `<cache>/<sha256>/<filename>`, so a second install of the same
    // package — after `app work --clean` wiped the work directory, or in
    // another home — makes no server hit at all. The lookup comes before
    // any candidate is tried, which is what makes that true.
    let cached = cx.cache_root.join(&digest).join(&filename);
    if digest_of(&cached).ok().as_deref() != Some(digest.as_str()) {
        let artifact = cx
            .artifact(step.id.clone())
            .with_digest(sha256)
            .with_url(source);
        // The cache directory is created by whichever candidate actually
        // writes into it, so a `deny` row leaves nothing behind: "refused
        // before any connection" is also "refused before any file".
        let partial = cx
            .cache_root
            .join(&digest)
            .join(format!(".{filename}.{}.part", std::process::id()));
        let served = installer::fetch_located(
            &installer::Located {
                locator: cx.remap,
                artifact: &artifact,
                declared: source,
                sha256,
                filename: Some(&filename),
            },
            cx.package_root,
            &partial,
            cx.offline,
            &cx.watch(size, purpose),
        )?;
        fs::rename(&partial, &cached).map_err(|error| {
            let _ = fs::remove_file(&partial);
            io("caching", &cached, error)
        })?;
        cx.served.borrow_mut().push(served);
    }
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).map_err(|error| io("creating", parent, error))?;
    }
    fs::copy(&cached, &file).map_err(|error| io("copying", &file, error))?;
    Ok(file)
}

/// Tell the step's log and progress what an extraction left out (an
/// archive link this platform does not materialise).
fn report_notes(cx: &StepContext<'_>, notes: &[String]) {
    for note in notes {
        if let Some(task) = cx.io.task {
            task.diagnostic(vibe_core::progress::ProgressDiagnosticLevel::Warning, note);
        }
        if let Some(log) = cx.io.log {
            use std::io::Write;
            if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(log) {
                let _ = writeln!(file, "note: {note}");
            }
        }
    }
}

/// The first archive becomes `$VIBE_OUT`; a later one merges into it and
/// may not overwrite an existing entry. Returns the extraction's notes.
fn extract_into(
    work: &Path,
    id: &str,
    file: &Path,
    format: ArchiveFormat,
    payload_root: Option<&Path>,
    out: &Path,
) -> Result<Vec<String>, InstallerError> {
    let empty = fs::read_dir(out).map_or(true, |mut entries| entries.next().is_none());
    if empty {
        if out.exists() {
            fs::remove_dir(out).map_err(|source| io("clearing", out, source))?;
        }
        return Ok(archive::extract(file, format, payload_root, out)?.notes);
    }
    let unpacked = work.join(format!("unpack-{id}"));
    if unpacked.exists() {
        fs::remove_dir_all(&unpacked).map_err(|source| io("clearing", &unpacked, source))?;
    }
    let notes = archive::extract(file, format, payload_root, &unpacked)?.notes;
    let entries = fs::read_dir(&unpacked).map_err(|source| io("reading", &unpacked, source))?;
    for entry in entries {
        let entry = entry.map_err(|source| io("reading", &unpacked, source))?;
        let target = out.join(entry.file_name());
        if fs::symlink_metadata(&target).is_ok() {
            return Err(InstallerError::Archive {
                reason: format!("`{}` already exists in $VIBE_OUT", target.display()),
            });
        }
        fs::rename(entry.path(), &target).map_err(|source| io("placing", &target, source))?;
    }
    fs::remove_dir_all(&unpacked).map_err(|source| io("clearing", &unpacked, source))?;
    Ok(notes)
}

/// Copy a package-relative file or directory to `<base>/<to>`, both
/// contained.
fn copy(
    package_root: &Path,
    from: &Path,
    base: &Path,
    to: &str,
    step: &str,
) -> Result<(), AppError> {
    let refuse = |reason: String| -> AppError {
        StepError::Copy {
            step: step.into(),
            reason,
        }
        .into()
    };
    let root = fs::canonicalize(package_root).map_err(|error| refuse(error.to_string()))?;
    let source = fs::canonicalize(root.join(from))
        .map_err(|error| refuse(format!("`{}`: {error}", from.display())))?;
    if !source.starts_with(&root) {
        return Err(refuse(format!(
            "`{}` escapes the package tree",
            from.display()
        )));
    }
    let to = Path::new(to);
    if to.components().any(|part| part == Component::ParentDir) {
        return Err(refuse("the destination traverses with `..`".into()));
    }
    let target = match to.strip_prefix(base) {
        Ok(relative) => base.join(relative),
        Err(_) if to.is_absolute() => {
            return Err(refuse(format!("`{}` is outside the payload", to.display())));
        }
        Err(_) => base.join(to),
    };
    crate::fs_util::copy_into(&source, &target)
        .map_err(|failure| io(failure.action, &failure.path, failure.source).into())
}
