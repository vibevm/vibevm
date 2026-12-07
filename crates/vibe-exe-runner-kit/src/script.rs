//! Lossless managed POSIX `/bin/sh` and Windows `.cmd` launcher script emission and parsing.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

use crate::error::KitError;
use crate::spec::RunnerSpec;

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

const MANAGED_MARKER: &str = "vibe-managed-launcher:";
const SPEC_B64_MARKER: &str = "vibe-spec-b64:";
const SUPPORTED_VERSION: &str = "1";

/// Render a lossless managed POSIX `/bin/sh` launcher script carrying
/// `# vibe-managed-launcher: 1` and `# vibe-spec-b64: ...` headers.
///
/// ```
/// use vibe_exe_runner_kit::{RunnerSpec, parse_managed_script, render_posix_script};
///
/// let mut spec = RunnerSpec::new("/usr/bin/env");
/// spec.args = vec!["--help".to_owned()];
/// let script = render_posix_script(&spec);
/// assert!(script.starts_with("#!/bin/sh\n# vibe-managed-launcher: 1\n"));
/// assert_eq!(parse_managed_script(&script)?, Some(spec));
/// # Ok::<(), vibe_exe_runner_kit::KitError>(())
/// ```
pub fn render_posix_script(spec: &RunnerSpec) -> String {
    let encoded_spec = encode_spec_b64(spec);
    let mut out = String::new();
    out.push_str("#!/bin/sh\n");
    out.push_str("# vibe-managed-launcher: 1\n");
    out.push_str(&format!("# vibe-spec-b64: {encoded_spec}\n"));
    out.push_str("set -eu\n");
    out.push_str("VIBE_EXE_DIR=$(CDPATH= cd -- \"$(dirname -- \"$0\")\" && pwd)\n");

    for name in &spec.env_unset {
        if is_valid_posix_ident(name) {
            out.push_str(&format!("unset {name}\n"));
        }
    }
    for (key, value) in &spec.env_set {
        if is_valid_posix_ident(key) {
            let quoted = posix_quote_with_exe_dir(value);
            out.push_str(&format!("export {key}={quoted}\n"));
        }
    }
    if !spec.path_prepend.is_empty() {
        let mut parts = Vec::with_capacity(spec.path_prepend.len() + 1);
        for entry in &spec.path_prepend {
            parts.push(posix_quote_with_exe_dir(entry));
        }
        parts.push("\"${PATH:-}\"".to_owned());
        out.push_str(&format!("export PATH={}\n", parts.join(":")));
    }
    if let Some(cwd) = &spec.working_directory {
        let resolved_cwd = resolve_relative_for_posix(cwd, spec.cwd_relative);
        let quoted = posix_quote_with_exe_dir(&resolved_cwd);
        out.push_str(&format!("cd -- {quoted}\n"));
    }

    let resolved_target = resolve_relative_for_posix(&spec.target, spec.target_relative);
    let mut argv = Vec::with_capacity(spec.args.len() + 1);
    argv.push(posix_quote_with_exe_dir(&resolved_target));
    for arg in &spec.args {
        argv.push(posix_quote_with_exe_dir(arg));
    }
    out.push_str(&format!("exec {} \"$@\"\n", argv.join(" ")));
    out
}

/// Render a lossless managed Windows `.cmd` launcher script carrying
/// `@rem vibe-managed-launcher: 1` and `@rem vibe-spec-b64: ...` headers.
///
/// ```
/// use vibe_exe_runner_kit::{RunnerSpec, parse_managed_script, render_windows_cmd};
///
/// let spec = RunnerSpec::new("C:\\Tools\\demo.exe");
/// let script = render_windows_cmd(&spec);
/// assert!(script.starts_with("@echo off\r\n@rem vibe-managed-launcher: 1\r\n"));
/// assert_eq!(parse_managed_script(&script)?, Some(spec));
/// # Ok::<(), vibe_exe_runner_kit::KitError>(())
/// ```
pub fn render_windows_cmd(spec: &RunnerSpec) -> String {
    let encoded_spec = encode_spec_b64(spec);
    let mut out = String::new();
    out.push_str("@echo off\r\n");
    out.push_str("@rem vibe-managed-launcher: 1\r\n");
    out.push_str(&format!("@rem vibe-spec-b64: {encoded_spec}\r\n"));
    out.push_str("setlocal\r\n");
    out.push_str("set \"VIBE_EXE_DIR=%~dp0\"\r\n");
    out.push_str("if \"%VIBE_EXE_DIR:~-1%\"==\"\\\" set \"VIBE_EXE_DIR=%VIBE_EXE_DIR:~0,-1%\"\r\n");

    for name in &spec.env_unset {
        let safe_name = cmd_escape_value(name);
        out.push_str(&format!("set \"{safe_name}=\"\r\n"));
    }
    for (key, value) in &spec.env_set {
        let safe_key = cmd_escape_value(key);
        let safe_val = cmd_expand_exe_dir(value);
        out.push_str(&format!("set \"{safe_key}={safe_val}\"\r\n"));
    }
    if !spec.path_prepend.is_empty() {
        let joined: Vec<String> = spec
            .path_prepend
            .iter()
            .map(|entry| cmd_expand_exe_dir(entry))
            .collect();
        out.push_str(&format!("set \"PATH={};%PATH%\"\r\n", joined.join(";")));
    }
    if let Some(cwd) = &spec.working_directory {
        let resolved = resolve_relative_for_cmd(cwd, spec.cwd_relative);
        let expanded = cmd_expand_exe_dir(&resolved);
        out.push_str(&format!("cd /d \"{expanded}\" || exit /b 1\r\n"));
    }

    let resolved_target = resolve_relative_for_cmd(&spec.target, spec.target_relative);
    let target_exp = cmd_expand_exe_dir(&resolved_target);
    let mut arg_tokens = Vec::with_capacity(spec.args.len());
    for arg in &spec.args {
        arg_tokens.push(format!("\"{}\"", cmd_expand_exe_dir(arg)));
    }
    let arg_tail = if arg_tokens.is_empty() {
        String::new()
    } else {
        format!(" {}", arg_tokens.join(" "))
    };

    if spec.gui {
        out.push_str(&format!("start \"\" \"{target_exp}\"{arg_tail} %*\r\n"));
    } else {
        out.push_str(&format!("\"{target_exp}\"{arg_tail} %*\r\n"));
        out.push_str("exit /b %ERRORLEVEL%\r\n");
    }
    out
}

/// Parse a managed POSIX or Windows `.cmd` launcher script back into its
/// lossless [`RunnerSpec`].
///
/// Returns `Ok(None)` for foreign/unmanaged scripts without a
/// `vibe-managed-launcher:` marker, and `Err(KitError::ScriptInvalid)` if a
/// managed script header or payload is corrupted.
///
/// ```
/// use vibe_exe_runner_kit::parse_managed_script;
///
/// assert_eq!(parse_managed_script("#!/bin/sh\necho hi\n")?, None);
/// assert!(parse_managed_script("#!/bin/sh\n# vibe-managed-launcher: 1\n").is_err());
/// # Ok::<(), vibe_exe_runner_kit::KitError>(())
/// ```
pub fn parse_managed_script(text: &str) -> Result<Option<RunnerSpec>, KitError> {
    let mut found_version: Option<String> = None;
    let mut found_b64: Option<String> = None;

    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches('\r').trim();
        let comment_body = extract_comment_body(line);
        let Some(body) = comment_body else {
            continue;
        };
        if let Some(rest) = body.strip_prefix(MANAGED_MARKER) {
            found_version = Some(rest.trim().to_owned());
        } else if let Some(rest) = body.strip_prefix(SPEC_B64_MARKER) {
            found_b64 = Some(rest.trim().to_owned());
        }
    }

    let Some(version) = found_version else {
        return Ok(None);
    };
    if version != SUPPORTED_VERSION {
        return Err(KitError::ScriptInvalid {
            detail: format!("unsupported managed script version '{version}'"),
        });
    }

    let b64 = found_b64.ok_or_else(|| KitError::ScriptInvalid {
        detail: "managed script is missing vibe-spec-b64 header".to_owned(),
    })?;
    if b64.is_empty() {
        return Err(KitError::ScriptInvalid {
            detail: "managed script vibe-spec-b64 header is empty".to_owned(),
        });
    }

    let decoded = STANDARD
        .decode(b64.as_bytes())
        .map_err(|err| KitError::ScriptInvalid {
            detail: format!("invalid base64 in vibe-spec-b64: {err}"),
        })?;
    let spec: RunnerSpec =
        serde_json::from_slice(&decoded).map_err(|err| KitError::ScriptInvalid {
            detail: format!("invalid JSON in vibe-spec-b64: {err}"),
        })?;
    spec.validate().map_err(|err| KitError::ScriptInvalid {
        detail: err.to_string(),
    })?;

    Ok(Some(spec))
}

fn encode_spec_b64(spec: &RunnerSpec) -> String {
    let json = match serde_json::to_vec(spec) {
        Ok(bytes) => bytes,
        Err(_) => Vec::new(),
    };
    STANDARD.encode(json)
}

fn extract_comment_body(trimmed_line: &str) -> Option<&str> {
    if let Some(rest) = trimmed_line.strip_prefix('#') {
        return Some(rest.trim());
    }
    let lower = trimmed_line.to_ascii_lowercase();
    if lower.starts_with("@rem ") || lower.starts_with("@rem\t") {
        return Some(trimmed_line[4..].trim());
    }
    if lower.starts_with("rem ") || lower.starts_with("rem\t") {
        return Some(trimmed_line[3..].trim());
    }
    None
}

fn is_valid_posix_ident(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(ch) if ch.is_ascii_alphabetic() || ch == '_' => {}
        _ => return false,
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn resolve_relative_for_posix(path: &str, relative_flag: bool) -> String {
    if relative_flag && !path.starts_with('/') && !path.starts_with("$exe_dir") {
        format!("$exe_dir/{path}")
    } else {
        path.to_owned()
    }
}

fn posix_quote_with_exe_dir(input: &str) -> String {
    if input.is_empty() {
        return "''".to_owned();
    }
    let mut parts = Vec::new();
    for (idx, chunk) in input.split("$exe_dir").enumerate() {
        if idx > 0 {
            parts.push("\"$VIBE_EXE_DIR\"".to_owned());
        }
        if !chunk.is_empty() {
            let escaped = chunk.replace('\'', "'\\''");
            parts.push(format!("'{escaped}'"));
        }
    }
    parts.concat()
}

fn resolve_relative_for_cmd(path: &str, relative_flag: bool) -> String {
    let is_abs = path.starts_with('\\')
        || path.starts_with('/')
        || path.starts_with("$exe_dir")
        || (path.len() >= 2 && path.as_bytes()[1] == b':');
    if relative_flag && !is_abs {
        format!("$exe_dir\\{path}")
    } else {
        path.to_owned()
    }
}

fn cmd_expand_exe_dir(input: &str) -> String {
    let mut parts = Vec::new();
    for (idx, chunk) in input.split("$exe_dir").enumerate() {
        if idx > 0 {
            parts.push("%VIBE_EXE_DIR%".to_owned());
        }
        if !chunk.is_empty() {
            parts.push(cmd_escape_value(chunk));
        }
    }
    parts.concat()
}

fn cmd_escape_value(input: &str) -> String {
    input
        .replace('%', "%%")
        .replace('"', "\"\"")
        .replace('\r', "")
        .replace('\n', "")
}
