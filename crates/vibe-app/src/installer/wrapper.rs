//! Execution of declarative `kind = "wrapper"` prepare steps
//! (`StepKind::Wrapper`, `PROP-059#launcher-runtime`).
//!
//! Stages either a patched native `vibe-exe-runner` binary (`LauncherMode::Binary`)
//! or a lossless managed script (`LauncherMode::Script`) inside `$VIBE_OUT` with
//! `$exe_dir`-relative paths so the wrapper survives staging, placement, and
//! `vibe storage move` with zero rewrites.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use specmark::spec;
use vibe_core::manifest::{IconDecl, InstallerOptionDecl, WrapperStepDecl, launcher_command};
use vibe_exe_runner_kit::{
    LauncherMode, LauncherScope, RunnerSpec, build_runner_binary, embedded_host_stub, resolve_icon,
    write_executable_atomic,
};

use crate::error::AppError;
use crate::error_runners::RunnerError;
use crate::runners::StagedWrapper;
use crate::steps::StepContext;

/// Execute a `StepKind::Wrapper` step from the step engine and record its
/// staged receipt on `cx.wrappers`.
pub(crate) fn run_step(
    cx: &StepContext<'_>,
    step: &vibe_core::manifest::StepDecl,
    decl: &WrapperStepDecl,
    option: Option<&InstallerOptionDecl>,
    out: &Path,
) -> Result<(), AppError> {
    let Some(wrappers) = cx.wrappers else {
        return Err(RunnerError::Emit {
            step: step.id.clone(),
            reason: "wrapper steps can only run during installation prepare".into(),
        }
        .into());
    };
    let staged = stage(&WrapperRequest {
        step_id: &step.id,
        decl,
        out,
        package_root: cx.package_root,
        vibe_home: cx.vars.vibe_home,
        package_key: cx.package_key,
        mode: cx.launcher_mode,
        option,
        app_icon: cx.app_icon,
    })?;
    wrappers.borrow_mut().push(staged);
    Ok(())
}

/// Inputs needed to stage one `kind = "wrapper"` step inside `$VIBE_OUT`.
pub(crate) struct WrapperRequest<'a> {
    pub step_id: &'a str,
    pub decl: &'a WrapperStepDecl,
    pub out: &'a Path,
    pub package_root: &'a Path,
    pub vibe_home: &'a Path,
    pub package_key: &'a str,
    pub mode: LauncherMode,
    pub option: Option<&'a InstallerOptionDecl>,
    pub app_icon: Option<&'a IconDecl>,
}

/// Stage a wrapper binary or managed script under `$VIBE_OUT` and return its
/// relative receipt record (`PROP-059#launcher-runtime`).
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub(crate) fn stage(req: &WrapperRequest<'_>) -> Result<StagedWrapper, AppError> {
    let raw_output = effective_output(&req.decl.output, req.mode);
    let output_parts = normalize_rel_parts(&raw_output, req.step_id, "output")?;
    if output_parts.is_empty() {
        return Err(RunnerError::UnsafePath {
            step: req.step_id.into(),
            reason: "wrapper output path must not be empty".into(),
        }
        .into());
    }
    let path_rel = output_parts.join("/");
    let wrapper_dir_parts = &output_parts[..output_parts.len() - 1];
    let dest = join_parts(req.out, &output_parts);
    ensure_contained_destination(req.out, &dest, req.step_id)?;

    let (target, concrete_target) = rewrite_path_field(
        &req.decl.target,
        wrapper_dir_parts,
        req.out,
        req.vibe_home,
        req.step_id,
        true,
    )?;

    let args = req
        .decl
        .args
        .iter()
        .map(|arg| expand_value(arg, wrapper_dir_parts, req.out, req.vibe_home, req.step_id))
        .collect::<Result<Vec<_>, _>>()?;

    let mut env_set = BTreeMap::new();
    for (key, value) in &req.decl.env {
        let expanded = expand_value(
            value,
            wrapper_dir_parts,
            req.out,
            req.vibe_home,
            req.step_id,
        )?;
        env_set.insert(key.clone(), expanded);
    }

    let mut path_prepend = Vec::with_capacity(req.decl.path_prepend.len());
    for entry in &req.decl.path_prepend {
        let (rewritten, _) = rewrite_path_field(
            entry,
            wrapper_dir_parts,
            req.out,
            req.vibe_home,
            req.step_id,
            false,
        )?;
        path_prepend.push(rewritten);
    }

    let working_directory = match &req.decl.working_directory {
        Some(dir) => {
            let (rewritten, _) = rewrite_path_field(
                dir,
                wrapper_dir_parts,
                req.out,
                req.vibe_home,
                req.step_id,
                false,
            )?;
            Some(rewritten)
        }
        None => None,
    };

    let explicit_icon = resolve_explicit_icon(req, wrapper_dir_parts, &path_rel)?;
    let target_for_icon = concrete_target.filter(|path| path.exists());
    let resolved_icon = resolve_icon(explicit_icon.as_deref(), target_for_icon.as_deref())
        .map_err(|err| RunnerError::Emit {
            step: req.step_id.into(),
            reason: err.to_string(),
        })?;

    let launcher_key = format!("{}#{}", req.package_key, req.step_id);
    let spec = RunnerSpec {
        target,
        args,
        env_set,
        env_unset: req.decl.env_unset.clone(),
        path_prepend,
        working_directory,
        target_relative: false,
        cwd_relative: false,
        gui: req.decl.gui,
        icon_hint: req.decl.icon.clone(),
        launcher_key: Some(launcher_key.clone()),
        vibe_home: Some(req.vibe_home.to_string_lossy().into_owned()),
        scope: LauncherScope::User,
    };
    spec.validate().map_err(|err| RunnerError::Emit {
        step: req.step_id.into(),
        reason: err.to_string(),
    })?;

    let sha256 = match req.mode {
        LauncherMode::Binary => {
            let stub = embedded_host_stub().map_err(|err| RunnerError::Emit {
                step: req.step_id.into(),
                reason: err.to_string(),
            })?;
            let bytes = build_runner_binary(&stub, &spec, &resolved_icon, &launcher_key).map_err(
                |err| RunnerError::Emit {
                    step: req.step_id.into(),
                    reason: err.to_string(),
                },
            )?;
            write_executable_atomic(&dest, &bytes).map_err(|err| RunnerError::Emit {
                step: req.step_id.into(),
                reason: err.to_string(),
            })?
        }
        LauncherMode::Script => {
            #[cfg(windows)]
            let rendered = vibe_exe_runner_kit::render_windows_cmd(&spec);
            #[cfg(not(windows))]
            let rendered = vibe_exe_runner_kit::render_posix_script(&spec);
            write_executable_atomic(&dest, rendered.as_bytes()).map_err(|err| {
                RunnerError::Emit {
                    step: req.step_id.into(),
                    reason: err.to_string(),
                }
            })?
        }
    };

    Ok(StagedWrapper {
        step_id: req.step_id.to_owned(),
        path_rel,
        mode: req.mode,
        sha256,
        spec,
    })
}

fn effective_output(output: &str, mode: LauncherMode) -> String {
    #[cfg(windows)]
    {
        if Path::new(output).extension().is_none() {
            return match mode {
                LauncherMode::Binary => format!("{output}.exe"),
                LauncherMode::Script => format!("{output}.cmd"),
            };
        }
    }
    let _ = mode;
    output.to_owned()
}

fn normalize_rel_parts(raw: &str, step: &str, field: &str) -> Result<Vec<String>, RunnerError> {
    let normalized = raw.replace('\\', "/");
    let path = Path::new(&normalized);
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::Normal(seg) => {
                let text = seg.to_string_lossy();
                if !text.is_empty() {
                    parts.push(text.into_owned());
                }
            }
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(RunnerError::UnsafePath {
                    step: step.into(),
                    reason: format!("{field} `{raw}` must stay relative inside $VIBE_OUT"),
                });
            }
        }
    }
    Ok(parts)
}

fn ensure_contained_destination(out: &Path, dest: &Path, step: &str) -> Result<(), RunnerError> {
    let parent = dest.parent().unwrap_or(out);
    fs::create_dir_all(parent).map_err(|err| RunnerError::Emit {
        step: step.into(),
        reason: format!("creating wrapper parent `{}`: {err}", parent.display()),
    })?;
    let canon_out = fs::canonicalize(out).map_err(|err| RunnerError::Emit {
        step: step.into(),
        reason: format!("resolving $VIBE_OUT `{}`: {err}", out.display()),
    })?;
    let canon_parent = fs::canonicalize(parent).map_err(|err| RunnerError::Emit {
        step: step.into(),
        reason: format!("resolving `{}`: {err}", parent.display()),
    })?;
    if !canon_parent.starts_with(&canon_out) {
        return Err(RunnerError::UnsafePath {
            step: step.into(),
            reason: format!("wrapper destination `{}` escapes $VIBE_OUT", dest.display()),
        });
    }
    Ok(())
}

fn join_parts(base: &Path, parts: &[String]) -> PathBuf {
    let mut path = base.to_path_buf();
    for part in parts {
        path.push(part);
    }
    path
}

fn rel_from_wrapper(wrapper_dir_parts: &[String], target_parts: &[String]) -> String {
    let common = wrapper_dir_parts
        .iter()
        .zip(target_parts.iter())
        .take_while(|(a, b)| a == b)
        .count();
    let mut rel = Vec::new();
    for _ in 0..(wrapper_dir_parts.len() - common) {
        rel.push("..");
    }
    for part in &target_parts[common..] {
        rel.push(part.as_str());
    }
    if rel.is_empty() {
        "$exe_dir".to_owned()
    } else {
        format!("$exe_dir/{}", rel.join("/"))
    }
}

fn strip_var<'a>(input: &'a str, name: &str) -> Option<&'a str> {
    let braced = format!("${{{name}}}");
    if let Some(rest) = input.strip_prefix(&braced) {
        return Some(rest);
    }
    let plain = format!("${name}");
    if let Some(rest) = input.strip_prefix(&plain) {
        let next_is_ident = rest
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '_');
        if !next_is_ident {
            return Some(rest);
        }
    }
    None
}

fn rewrite_path_field(
    raw: &str,
    wrapper_dir_parts: &[String],
    out: &Path,
    vibe_home: &Path,
    step: &str,
    is_target: bool,
) -> Result<(String, Option<PathBuf>), RunnerError> {
    if is_target && let Some(cmd) = launcher_command(raw) {
        return Ok((cmd.to_owned(), None));
    }

    if let Some(rest) = strip_var(raw, "app_root") {
        let rest = rest.trim_start_matches(['/', '\\']);
        let target_parts = normalize_rel_parts(rest, step, "path")?;
        let rewritten = rel_from_wrapper(wrapper_dir_parts, &target_parts);
        let concrete = join_parts(out, &target_parts);
        return Ok((rewritten, Some(concrete)));
    }

    if let Some(rest) = strip_var(raw, "app_bin") {
        let rest = rest.trim_start_matches(['/', '\\']);
        let mut target_parts = vec!["bin".to_owned()];
        target_parts.extend(normalize_rel_parts(rest, step, "path")?);
        let rewritten = rel_from_wrapper(wrapper_dir_parts, &target_parts);
        let concrete = join_parts(out, &target_parts);
        return Ok((rewritten, Some(concrete)));
    }

    if let Some(rest) = strip_var(raw, "exe_dir") {
        let rest = rest.trim_start_matches(['/', '\\']);
        if rest.is_empty() {
            return Ok((
                "$exe_dir".to_owned(),
                Some(join_parts(out, wrapper_dir_parts)),
            ));
        }
        let sub_parts = normalize_rel_parts(rest, step, "path")?;
        let mut concrete_parts = wrapper_dir_parts.to_vec();
        concrete_parts.extend(sub_parts.iter().cloned());
        return Ok((
            format!("$exe_dir/{}", sub_parts.join("/")),
            Some(join_parts(out, &concrete_parts)),
        ));
    }

    if let Some(rest) = strip_var(raw, "vibe_home") {
        let rest = rest.trim_start_matches(['/', '\\']);
        let concrete = if rest.is_empty() {
            vibe_home.to_path_buf()
        } else {
            let parts = normalize_rel_parts(rest, step, "path")?;
            join_parts(vibe_home, &parts)
        };
        return Ok((concrete.to_string_lossy().into_owned(), Some(concrete)));
    }

    let as_path = Path::new(raw);
    if as_path.is_absolute() {
        if let Ok(rel) = as_path.strip_prefix(out) {
            let rel_str = rel.to_string_lossy();
            let target_parts = normalize_rel_parts(&rel_str, step, "path")?;
            return Ok((
                rel_from_wrapper(wrapper_dir_parts, &target_parts),
                Some(join_parts(out, &target_parts)),
            ));
        }
        return Ok((raw.to_owned(), Some(as_path.to_path_buf())));
    }

    let target_parts = normalize_rel_parts(raw, step, "path")?;
    let rewritten = rel_from_wrapper(wrapper_dir_parts, &target_parts);
    let concrete = join_parts(out, &target_parts);
    Ok((rewritten, Some(concrete)))
}

fn expand_value(
    raw: &str,
    wrapper_dir_parts: &[String],
    out: &Path,
    vibe_home: &Path,
    step: &str,
) -> Result<String, RunnerError> {
    if let Ok(rel) = Path::new(raw).strip_prefix(out) {
        let rel_str = rel.to_string_lossy();
        let target_parts = normalize_rel_parts(&rel_str, step, "env")?;
        return Ok(rel_from_wrapper(wrapper_dir_parts, &target_parts));
    }

    let app_root_rel = rel_from_wrapper(wrapper_dir_parts, &[]);
    let app_bin_rel = rel_from_wrapper(wrapper_dir_parts, &["bin".to_owned()]);
    let vibe_home_str = vibe_home.to_string_lossy();

    let mut out_str = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '$' {
            out_str.push(ch);
            continue;
        }
        if chars.peek() == Some(&'$') {
            chars.next();
            out_str.push('$');
            continue;
        }
        let braced = chars.peek() == Some(&'{');
        if braced {
            chars.next();
        }
        let mut name = String::new();
        while chars
            .peek()
            .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_')
        {
            if let Some(next) = chars.next() {
                name.push(next);
            }
        }
        if braced && chars.next() != Some('}') {
            return Err(RunnerError::Emit {
                step: step.into(),
                reason: format!("unterminated template variable in `{raw}`"),
            });
        }
        match name.as_str() {
            "app_root" => out_str.push_str(&app_root_rel),
            "app_bin" => out_str.push_str(&app_bin_rel),
            "exe_dir" => out_str.push_str("$exe_dir"),
            "vibe_home" => out_str.push_str(&vibe_home_str),
            other => {
                return Err(RunnerError::Emit {
                    step: step.into(),
                    reason: format!("unknown template variable `${other}` in `{raw}`"),
                });
            }
        }
    }
    Ok(out_str)
}

fn resolve_explicit_icon(
    req: &WrapperRequest<'_>,
    wrapper_dir_parts: &[String],
    path_rel: &str,
) -> Result<Option<PathBuf>, RunnerError> {
    if let Some(template) = &req.decl.icon {
        let path = resolve_icon_template(
            template,
            wrapper_dir_parts,
            req.out,
            req.package_root,
            req.vibe_home,
            req.step_id,
        )?;
        if !path.is_file() {
            return Err(RunnerError::Emit {
                step: req.step_id.into(),
                reason: format!("declared wrapper icon `{}` does not exist", path.display()),
            });
        }
        return Ok(Some(path));
    }

    let launcher_icon = req.option.and_then(|opt| {
        opt.launchers.iter().find_map(|launcher| {
            let exec_rel = launcher_exec_rel(&launcher.executable)?;
            if exec_rel == path_rel || exec_rel == req.decl.output {
                launcher.icon.as_ref()
            } else {
                None
            }
        })
    });

    for candidate in [launcher_icon, req.app_icon].into_iter().flatten() {
        if let Some(template) = pick_raster_icon(candidate)
            && let Ok(path) = resolve_icon_template(
                template,
                wrapper_dir_parts,
                req.out,
                req.package_root,
                req.vibe_home,
                req.step_id,
            )
            && path.is_file()
        {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

fn launcher_exec_rel(executable: &str) -> Option<String> {
    if let Some(rest) = strip_var(executable, "app_root") {
        return Some(rest.trim_start_matches(['/', '\\']).replace('\\', "/"));
    }
    if let Some(rest) = strip_var(executable, "app_bin") {
        let tail = rest.trim_start_matches(['/', '\\']).replace('\\', "/");
        return Some(if tail.is_empty() {
            "bin".into()
        } else {
            format!("bin/{tail}")
        });
    }
    if !executable.starts_with('/') && !executable.contains(':') {
        return Some(executable.replace('\\', "/"));
    }
    None
}

fn pick_raster_icon(icon: &IconDecl) -> Option<&str> {
    match icon {
        IconDecl::Path(path) => Some(path.as_str()),
        IconDecl::Set(set) => {
            #[cfg(windows)]
            if let Some(ico) = set.ico.as_deref() {
                return Some(ico);
            }
            #[cfg(target_os = "macos")]
            if let Some(icns) = set.icns.as_deref() {
                return Some(icns);
            }
            set.png
                .iter()
                .max_by_key(|(size, _)| size.parse::<u32>().unwrap_or(0))
                .map(|(_, path)| path.as_str())
                .or(set.ico.as_deref())
                .or(set.icns.as_deref())
        }
    }
}

fn resolve_icon_template(
    template: &str,
    wrapper_dir_parts: &[String],
    out: &Path,
    package_root: &Path,
    vibe_home: &Path,
    step: &str,
) -> Result<PathBuf, RunnerError> {
    if let Some(rest) = strip_var(template, "app_root") {
        let parts = normalize_rel_parts(rest.trim_start_matches(['/', '\\']), step, "icon")?;
        return Ok(join_parts(out, &parts));
    }
    if let Some(rest) = strip_var(template, "app_bin") {
        let mut parts = vec!["bin".to_owned()];
        parts.extend(normalize_rel_parts(
            rest.trim_start_matches(['/', '\\']),
            step,
            "icon",
        )?);
        return Ok(join_parts(out, &parts));
    }
    if let Some(rest) = strip_var(template, "exe_dir") {
        let mut parts = wrapper_dir_parts.to_vec();
        parts.extend(normalize_rel_parts(
            rest.trim_start_matches(['/', '\\']),
            step,
            "icon",
        )?);
        return Ok(join_parts(out, &parts));
    }
    if let Some(rest) = strip_var(template, "vibe_home") {
        let parts = normalize_rel_parts(rest.trim_start_matches(['/', '\\']), step, "icon")?;
        return Ok(join_parts(vibe_home, &parts));
    }
    let parts = normalize_rel_parts(template, step, "icon")?;
    let in_out = join_parts(out, &parts);
    if in_out.is_file() {
        return Ok(in_out);
    }
    Ok(join_parts(package_root, &parts))
}

#[cfg(test)]
#[path = "wrapper/tests.rs"]
mod tests;
