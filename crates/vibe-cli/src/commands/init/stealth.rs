//! Out-of-tree / stealth project initialization and interactive storage prompts for `vibe init`.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-OVERRIDE-BINDING");

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use vibe_core::{manifest::Manifest, user_config::UserConfig};
use vibe_workspace::user_project::{self, stealth as ws_stealth};

use super::help::{InitField, article, intro_banner, label, ui_lang};
use crate::{
    cli::{InitArgs, InitType},
    commands::user_override::external,
    output::{self, prompts},
};

pub(super) fn has_stealth_flags(args: &InitArgs) -> bool {
    args.stealth
        || args.vibe_dir.is_some()
        || args.source_dir.is_some()
        || args.stealth_alias.is_some()
}

/// Interactive choice for whether materialized `vibedeps/` are committed to Git
/// or excluded via `.gitignore` (`[install] gitignore_deps = true`).
pub(super) fn resolve_no_commit_deps(
    ctx: &output::Context,
    args: &InitArgs,
    project_path: &Path,
    interactive: bool,
) -> Result<bool> {
    if args.no_commit_deps || !interactive || project_path.join(Manifest::FILENAME).exists() {
        return Ok(args.no_commit_deps);
    }
    let lang = ui_lang();
    ctx.suspend_progress(|| {
        let choices = prompts::named(&[
            lang.tr(
                "Yes — commit vibedeps/ in Git (recommended: works even without VibeVM installed)",
                "Да — хранить vibedeps/ в Git (рекомендуется: работает даже без установленного VibeVM)",
            ),
            lang.tr(
                "No — ignore /vibevm/vibedeps/ in .gitignore (requires `vibe install` after clone)",
                "Нет — добавить /vibevm/vibedeps/ в .gitignore (потребуется `vibe install` после клонирования)",
            ),
        ]);
        let idx = prompts::choose_with_help(
            label(InitField::CommitDeps, false, lang),
            &choices,
            0,
            article(InitField::CommitDeps, lang),
        )?;
        Ok(idx == 1)
    })
}

/// Dispatch `InitMode::Project` between normal (in-repo) and stealth (out-of-tree).
pub(super) fn dispatch_project(
    ctx: &output::Context,
    args: &InitArgs,
    project_path: &Path,
    user_config: &mut UserConfig,
    interactive: bool,
) -> Result<()> {
    let want_stealth = if has_stealth_flags(args) {
        true
    } else if interactive
        && args.init_type != Some(InitType::Package)
        && !project_path.join(Manifest::FILENAME).exists()
    {
        ask_normal_or_stealth(ctx)?
    } else {
        false
    };

    if !want_stealth {
        let normal_args = super::process_plan::choose(
            ctx,
            args,
            None,
            interactive && !project_path.join(Manifest::FILENAME).exists(),
        )?;
        return super::process_plan::create(
            ctx,
            &normal_args,
            project_path,
            None,
            false,
            user_config,
            interactive,
        );
    }

    run_stealth(ctx, args, project_path, user_config, interactive)
}

fn ask_normal_or_stealth(ctx: &output::Context) -> Result<bool> {
    let lang = ui_lang();
    ctx.suspend_progress(|| {
        ctx.hint(intro_banner(lang));
        let choices = prompts::named(&[
            lang.tr(
                "Normal (in-repo: write vibe.toml and vibevm/ here)",
                "Обычный (in-repo: создать vibe.toml и vibevm/ в этой папке)",
            ),
            lang.tr(
                "Stealth (out-of-tree: keep source repo 100% clean of VibeVM files)",
                "Stealth (out-of-tree: не класть файлы VibeVM в репозиторий с исходниками)",
            ),
        ]);
        let idx = prompts::choose_with_help(
            label(InitField::Location, false, lang),
            &choices,
            0,
            article(InitField::Location, lang),
        )?;
        Ok(idx == 1)
    })
}

struct StealthParams {
    source_dir: PathBuf,
    vibe_dir: Option<PathBuf>,
    alias: Option<String>,
}

fn collect_stealth_params(
    ctx: &output::Context,
    args: &InitArgs,
    project_path: &Path,
    interactive: bool,
) -> Result<StealthParams> {
    let invoked_dir = std::path::absolute(project_path)?;
    if !interactive {
        return Ok(StealthParams {
            source_dir: args
                .source_dir
                .as_deref()
                .map(|p| expand_tilde(&p.to_string_lossy()))
                .unwrap_or(invoked_dir),
            vibe_dir: args
                .vibe_dir
                .as_deref()
                .map(|p| expand_tilde(&p.to_string_lossy())),
            alias: args.stealth_alias.clone(),
        });
    }

    let lang = ui_lang();
    let in_git = ws_stealth::Repository::discover(&invoked_dir).is_ok();
    let invoked_str = invoked_dir.to_string_lossy().to_string();

    ctx.suspend_progress(|| {
        // 1. If neither path was explicitly pre-specified on CLI, ask what CWD represents
        //    so defaults match both "run from source repo" (most common) and "run from anywhere".
        let cwd_role = if args.source_dir.is_none() && args.vibe_dir.is_none() {
            let role_choices = prompts::named(&[
                lang.tr(
                    "Source repository (my code is here)",
                    "Папка с исходниками (мой код лежит здесь)",
                ),
                lang.tr(
                    "Vibe project directory (store vibe.toml here)",
                    "Папка Vibe-проекта (хранить vibe.toml здесь)",
                ),
                lang.tr(
                    "Neither — specify both directories manually",
                    "Ни то, ни другое — укажу обе папки вручную",
                ),
            ]);
            prompts::choose_with_help(
                label(InitField::StealthCwdRole, false, lang),
                &role_choices,
                usize::from(!in_git),
                article(InitField::StealthCwdRole, lang),
            )?
        } else if args.vibe_dir.is_some() {
            0
        } else {
            2
        };

        // 2. Confirm or override source repository directory.
        let source_dir = match &args.source_dir {
            Some(p) => expand_tilde(&p.to_string_lossy()),
            None => {
                let default_src = if cwd_role == 0 {
                    invoked_str.as_str()
                } else {
                    ""
                };
                let raw = prompts::text_with_help(
                    label(InitField::SourceDir, false, lang),
                    default_src,
                    false,
                    article(InitField::SourceDir, lang),
                )?;
                expand_tilde(raw.trim())
            }
        };

        // 3. Choose or override Vibe project directory (managed slot vs custom external dir).
        let vibe_dir = match &args.vibe_dir {
            Some(p) => Some(expand_tilde(&p.to_string_lossy())),
            None if cwd_role == 1 => {
                let raw = prompts::text_with_help(
                    label(InitField::VibeDir, false, lang),
                    &invoked_str,
                    false,
                    article(InitField::VibeDir, lang),
                )?;
                Some(expand_tilde(raw.trim()))
            }
            None => {
                let store_choices = prompts::named(&[
                    lang.tr(
                        "Managed slot (~/.vibe/project-overrides/<id>/)",
                        "Стандартный слот (~/.vibe/project-overrides/<id>/)",
                    ),
                    lang.tr(
                        "Custom directory anywhere on disk (linked via location.toml)",
                        "Своя папка на диске (связь через location.toml)",
                    ),
                ]);
                let pick = prompts::choose_with_help(
                    label(InitField::VibeDirChoice, false, lang),
                    &store_choices,
                    0,
                    article(InitField::VibeDirChoice, lang),
                )?;
                if pick == 1 {
                    let raw = prompts::text_with_help(
                        label(InitField::VibeDir, false, lang),
                        "",
                        false,
                        article(InitField::VibeDir, lang),
                    )?;
                    Some(expand_tilde(raw.trim()))
                } else {
                    None
                }
            }
        };

        // 4. Optional human alias for ~/.vibe/override-bindings.toml.
        let alias = match &args.stealth_alias {
            Some(a) => Some(a.clone()),
            None => {
                let suggested = suggested_alias(&source_dir);
                let raw = prompts::text_with_help(
                    label(InitField::StealthAlias, false, lang),
                    suggested.as_deref().unwrap_or(""),
                    true,
                    article(InitField::StealthAlias, lang),
                )?;
                let trimmed = raw.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_owned())
            }
        };

        Ok(StealthParams {
            source_dir,
            vibe_dir,
            alias,
        })
    })
}

fn suggested_alias(source_dir: &Path) -> Option<String> {
    let name = source_dir.file_name()?.to_str()?;
    let sanitized: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = sanitized.trim_matches('-');
    (!trimmed.is_empty() && trimmed.len() <= 80).then(|| trimmed.to_owned())
}

fn expand_tilde(raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/")
        && let Some(home) = vibe_core::settings::home_dir()
    {
        return home.join(rest);
    }
    PathBuf::from(raw)
}

/// Initialize or adopt a stealth `[project]` (either in the reserved slot or in
/// an external `--vibe-dir` linked via `location.toml`) and bind the source repo.
fn run_stealth(
    ctx: &output::Context,
    args: &InitArgs,
    project_path: &Path,
    user_config: &mut UserConfig,
    interactive: bool,
) -> Result<()> {
    if args.init_type == Some(InitType::Package) {
        bail!("stealth override roots must be `[project]`, not `--type package`");
    }
    let params = collect_stealth_params(ctx, args, project_path, interactive)?;
    let repo = ws_stealth::Repository::discover(&params.source_dir)?;
    let source = repo.selected_dir();
    let existing = params
        .vibe_dir
        .as_ref()
        .is_some_and(|p| p.join(Manifest::FILENAME).exists());
    let mut stealth_args =
        super::process_plan::choose(ctx, args, Some(source), interactive && !existing)?;
    stealth_args.init_type = Some(InitType::Project);
    if !existing && stealth_args.name.is_none() {
        stealth_args.name = source
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| vibe_core::PackageName::parse(n).is_ok())
            .map(str::to_owned);
    }
    if args.plan_only {
        let preview_root = match params.vibe_dir.as_deref() {
            Some(path) => std::path::absolute(path)?,
            None => crate::commands::user_override::settings()?.join("project-overrides/new-slot"),
        };
        return super::process_plan::create(
            ctx,
            &stealth_args,
            &preview_root,
            Some(source),
            params.vibe_dir.is_some(),
            user_config,
            interactive,
        );
    }
    let reserved = external::reserve_stealth_for_init(
        &params.source_dir,
        params.vibe_dir.as_deref(),
        params.alias.as_deref(),
    )?;

    let adopted = reserved.external && reserved.project_root.join(Manifest::FILENAME).exists();
    if adopted {
        match user_project::status(&reserved.project_root) {
            user_project::Observation::Initialized { .. } => {}
            _ => bail!(
                "existing directory `{}` is not a valid initialized `[project]`",
                reserved.project_root.display()
            ),
        }
    }
    let scaffold = !adopted || args.process_mode.is_some() || args.dialect.is_some();
    if scaffold {
        super::process_plan::create(
            ctx,
            &stealth_args,
            &reserved.project_root,
            Some(source),
            reserved.external,
            user_config,
            interactive,
        )?;
    }

    external::publish_stealth_binding(&reserved)?;

    let materialized = if interactive && reserved.repo.top.is_some() {
        ask_materialize_local(ctx)?
    } else {
        false
    };
    if materialized {
        ws_stealth::materialize(&reserved.repo, &reserved.project_root, false)?;
    }

    if ctx.is_json() && !scaffold {
        ctx.emit_json(&serde_json::json!({
            "ok": true,
            "command": "init:stealth",
            "adopted": true,
            "alias": reserved.alias,
            "source_dir": reserved.repo.selected_dir(),
            "vibe_dir": reserved.project_root,
            "slot_dir": reserved.slot_root,
            "external": reserved.external,
        }))?;
    } else if !ctx.is_json() {
        let mode = if reserved.external {
            format!(
                "stealth project bound via location.toml (slot: {})",
                reserved.slot_root.display()
            )
        } else {
            "stealth project bound".to_owned()
        };
        ctx.trailer_at(&mode, &reserved.project_root.display().to_string());
        if materialized {
            ctx.hint(&format!(
                "Source repository: {} (alias: {}). Local git-excluded redirects installed.",
                reserved.repo.selected_dir().display(),
                reserved.alias
            ));
        } else {
            ctx.hint(&format!(
                "Source repository: {} (alias: {}). Launch via `vibe agent <launcher>` or run `vibe user override materialize-local` for standalone redirects.",
                reserved.repo.selected_dir().display(),
                reserved.alias
            ));
        }
    }
    Ok(())
}

fn ask_materialize_local(ctx: &output::Context) -> Result<bool> {
    let lang = ui_lang();
    ctx.suspend_progress(|| {
        let choices = prompts::named(&[
            lang.tr(
                "No — launch via `vibe agent` / `vibe wt agent` (leave working tree untouched)",
                "Нет — запускать через `vibe agent` / `vibe wt agent` (не трогать рабочее дерево)",
            ),
            lang.tr(
                "Yes — install git-excluded local redirects now (`materialize-local`)",
                "Да — создать локальные git-excluded редиректы сейчас (`materialize-local`)",
            ),
        ]);
        let idx = prompts::choose_with_help(
            label(InitField::StealthMaterialize, false, lang),
            &choices,
            0,
            article(InitField::StealthMaterialize, lang),
        )?;
        Ok(idx == 1)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggested_alias_sanitizes_repo_basename() {
        assert_eq!(
            suggested_alias(Path::new("/data/git/my.service app")).as_deref(),
            Some("my-service-app")
        );
        assert_eq!(
            suggested_alias(Path::new("/data/git/billing_api")).as_deref(),
            Some("billing_api")
        );
    }
}
