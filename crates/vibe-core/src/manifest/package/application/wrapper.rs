//! Declarative `kind = "wrapper"` install step (`StepKind::Wrapper`).
//!
//! A wrapper step runs in the `prepare` phase and writes a portable launcher
//! wrapper into `$VIBE_OUT` before placement.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-065#kinds");

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use specmark::spec;

use crate::manifest::{FieldError, FieldPath, declarant_path};

use super::launcher::{LAUNCHER_COMMAND_PREFIX, is_launcher_command_name, launcher_command};
use super::validation::Site;

/// The fields of a `kind = "wrapper"` prepare step.
///
/// ```
/// use vibe_core::manifest::{StepDecl, StepKind, WrapperStepDecl};
///
/// let step: StepDecl = toml::from_str(
///     r#"
///     id = "wrap-tool"
///     title = "Generate tool wrapper"
///     kind = "wrapper"
///     output = "bin/tool"
///     target = "$app_root/libexec/tool"
///     args = ["--mode=vibe"]
///     gui = false
///
///     [env]
///     TOOL_HOME = "$app_root"
///     "#,
/// )
/// .unwrap();
/// assert_eq!(step.kind.name(), "wrapper");
/// assert!(step.kind.writes_out());
/// match step.kind {
///     StepKind::Wrapper(WrapperStepDecl { output, target, .. }) => {
///         assert_eq!(output, "bin/tool");
///         assert_eq!(target, "$app_root/libexec/tool");
///     }
///     _ => panic!("expected wrapper step"),
/// }
/// ```
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-065#kinds")]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WrapperStepDecl {
    /// Relative path under `$VIBE_OUT` where the wrapper is written
    /// (no `..`, no leading `/`, no drive prefix).
    pub output: String,
    /// Executable the wrapper invokes: `$app_root`, `$app_bin`, `$vibe_home`,
    /// `$exe_dir`, a relative path, or `command:NAME`.
    pub target: String,
    /// Fixed arguments prepended before forwarded user arguments.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// Environment variable names removed before executing `target`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env_unset: Vec<String>,
    /// Directories prepended to `PATH` before executing `target`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub path_prepend: Vec<String>,
    /// Optional working directory template for `target`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub working_directory: Option<String>,
    /// Whether to build a graphical (non-console) wrapper on platforms that
    /// distinguish subsystems.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gui: bool,
    /// Optional icon path embedded into the wrapper binary where supported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Environment variables set before executing `target`.
    /// Kept last so TOML serialization emits scalar fields before tables.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
}

impl WrapperStepDecl {
    /// Validate every field of a `kind = "wrapper"` step against static syntax
    /// and path-containment rules.
    pub(super) fn validate(&self, site: &Site<'_>) -> Result<(), FieldError> {
        let table = site.prose;
        validate_output(&self.output, site)?;
        validate_target(&self.target, site)?;

        for (index, arg) in self.args.iter().enumerate() {
            let at = site.leaf(|path| path.table("args").index(index));
            validate_wrapper_template(table, arg, "args", false, &at)?;
        }

        for (key, value) in &self.env {
            let at = site.leaf(|path| path.table("env").field(key));
            validate_env_key(table, key, "env", &at)?;
            validate_wrapper_template(table, value, "env", false, &at)?;
        }

        for (index, name) in self.env_unset.iter().enumerate() {
            let at = site.leaf(|path| path.table("env_unset").index(index));
            validate_env_key(table, name, "env_unset", &at)?;
            if self.env.contains_key(name) {
                return Err(FieldError::new(
                    at,
                    format!("{table} both sets and unsets environment variable `{name}`"),
                ));
            }
        }

        for (index, entry) in self.path_prepend.iter().enumerate() {
            let at = site.leaf(|path| path.table("path_prepend").index(index));
            validate_wrapper_template(table, entry, "path_prepend", true, &at)?;
        }

        if let Some(dir) = &self.working_directory {
            let at = site.field("working_directory");
            validate_wrapper_template(table, dir, "working_directory", true, &at)?;
        }

        if let Some(icon) = &self.icon {
            let at = site.field("icon");
            validate_wrapper_template(table, icon, "icon", true, &at)?;
        }

        Ok(())
    }
}

fn validate_output(output: &str, site: &Site<'_>) -> Result<(), FieldError> {
    let table = site.prose;
    declarant_path(Path::new(output)).map_err(|fault| {
        site.refuse(
            "output",
            format!(
                "{table}.output `{output}` must be a relative path under $VIBE_OUT: {}",
                fault.reason()
            ),
        )
    })?;
    Ok(())
}

fn validate_target(target: &str, site: &Site<'_>) -> Result<(), FieldError> {
    let table = site.prose;
    let at = site.field("target");
    if target.trim().is_empty() {
        return Err(FieldError::new(
            at,
            format!("{table}.target must be nonempty"),
        ));
    }
    if let Some(name) = launcher_command(target) {
        if !is_launcher_command_name(name) {
            return Err(FieldError::new(
                at,
                format!(
                    "{table}.target `{target}` must name a bare command after `{LAUNCHER_COMMAND_PREFIX}`, \
                     with no directory separator, template variable or whitespace"
                ),
            ));
        }
        return Ok(());
    }
    validate_wrapper_template(table, target, "target", true, &at)
}

fn validate_env_key(table: &str, key: &str, field: &str, at: &FieldPath) -> Result<(), FieldError> {
    if key.is_empty()
        || key.contains('=')
        || key.contains('\0')
        || key.chars().any(char::is_control)
    {
        return Err(FieldError::new(
            at.clone(),
            format!(
                "{table}.{field} key `{key}` must be a nonempty environment variable name without `=` or control characters"
            ),
        ));
    }
    Ok(())
}

fn validate_wrapper_template(
    table: &str,
    value: &str,
    field: &str,
    path: bool,
    at: &FieldPath,
) -> Result<(), FieldError> {
    let refuse = |message: String| FieldError::new(at.clone(), message);
    if value.chars().any(char::is_control) {
        return Err(refuse(format!(
            "{table}.{field} must not contain control characters"
        )));
    }
    if path && value.trim().is_empty() {
        return Err(refuse(format!("{table}.{field} must be nonempty")));
    }
    if path && value == "." {
        return Ok(());
    }
    let mut rendered = String::new();
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '$' {
            rendered.push(ch);
            continue;
        }
        if chars.peek() == Some(&'$') {
            chars.next();
            rendered.push('$');
            continue;
        }
        let braced = chars.peek() == Some(&'{');
        if braced {
            chars.next();
        }
        let mut name = String::new();
        while chars
            .peek()
            .is_some_and(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
        {
            if let Some(next) = chars.next() {
                name.push(next);
            }
        }
        if braced && chars.next() != Some('}') {
            return Err(refuse(format!(
                "{table}.{field} has an unterminated variable"
            )));
        }
        if !matches!(
            name.as_str(),
            "app_root" | "app_bin" | "vibe_home" | "exe_dir"
        ) {
            return Err(refuse(format!(
                "{table}.{field} has unknown variable `${name}`; expected $app_root, $app_bin, $vibe_home or $exe_dir"
            )));
        }
        rendered.push_str("placeholder");
    }
    if path {
        let suffix = value
            .strip_prefix("$app_root")
            .or_else(|| value.strip_prefix("${app_root}"))
            .or_else(|| value.strip_prefix("$app_bin"))
            .or_else(|| value.strip_prefix("${app_bin}"))
            .or_else(|| value.strip_prefix("$vibe_home"))
            .or_else(|| value.strip_prefix("${vibe_home}"))
            .or_else(|| value.strip_prefix("$exe_dir"))
            .or_else(|| value.strip_prefix("${exe_dir}"));
        let check = match suffix {
            Some(rest) => rest.strip_prefix('/').unwrap_or(rest),
            None => rendered.as_str(),
        };
        if check.is_empty() && suffix.is_some() {
            return Ok(());
        }
        declarant_path(Path::new(check))
            .map_err(|fault| refuse(format!("{table}.{field}: {}", fault.reason())))?;
        if suffix.is_none() && value.starts_with('/') {
            return Err(refuse(format!(
                "{table}.{field} must be relative or start with $app_root, $app_bin, $vibe_home or $exe_dir"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::manifest::{Manifest, StepDecl, StepKind, WrapperStepDecl};

    const BASE_PACKAGE: &str = r#"
[package]
group = "org.example"
name = "demo"
kind = "app"
version = "1.0.0"

[application]
id = "demo"
"#;

    fn manifest_with_step(step_toml: &str) -> Result<Manifest, Box<dyn std::error::Error>> {
        let doc = format!(
            r#"{BASE_PACKAGE}
[[installer_options]]
id = "linux-x64"
name = "Linux x64"
platform = "linux"
platform_name = "Linux"
arch = "x86_64"
result = "owned"

[[installer_options.steps]]
{step_toml}
"#
        );
        Ok(Manifest::parse_str(&doc)?)
    }

    #[test]
    fn wrapper_step_parses_validates_and_rejects_traversal_output()
    -> Result<(), Box<dyn std::error::Error>> {
        let valid = manifest_with_step(
            r#"
id = "wrap-demo"
title = "Create wrapper"
kind = "wrapper"
output = "bin/demo"
target = "$exe_dir/demo-real"
args = ["--flag", "$app_root/share"]
env_unset = ["OLD_VAR"]
path_prepend = ["$app_bin", "$vibe_home/opt/bin"]
working_directory = "$app_root"
gui = true
icon = "assets/demo.ico"

[installer_options.steps.env]
DEMO_HOME = "$app_root"
"#,
        )?;
        let option = &valid.installer_options[0];
        let step = &option.steps[0];
        assert_eq!(step.kind.name(), "wrapper");
        assert!(step.kind.writes_out());
        match &step.kind {
            StepKind::Wrapper(decl) => {
                assert_eq!(decl.output, "bin/demo");
                assert_eq!(decl.target, "$exe_dir/demo-real");
                assert_eq!(decl.args, vec!["--flag", "$app_root/share"]);
                assert_eq!(
                    decl.env.get("DEMO_HOME").map(String::as_str),
                    Some("$app_root")
                );
                assert_eq!(decl.env_unset, vec!["OLD_VAR"]);
                assert_eq!(decl.path_prepend, vec!["$app_bin", "$vibe_home/opt/bin"]);
                assert_eq!(decl.working_directory.as_deref(), Some("$app_root"));
                assert!(decl.gui);
                assert_eq!(decl.icon.as_deref(), Some("assets/demo.ico"));
            }
            other => return Err(format!("expected wrapper, got {other:?}").into()),
        }

        // Round-trip serialization preserves the wrapper step cleanly.
        let rendered = toml::to_string_pretty(step)?;
        let reparsed: StepDecl = toml::from_str(&rendered)?;
        assert_eq!(reparsed, *step);

        // `command:NAME` target is accepted.
        let cmd_manifest = manifest_with_step(
            r#"
id = "wrap-cmd"
title = "Wrap command"
kind = "wrapper"
output = "bin/pywrap"
target = "command:python3"
"#,
        )?;
        assert_eq!(cmd_manifest.installer_options[0].steps.len(), 1);

        // Reject traversal, absolute, and drive-prefixed outputs.
        for bad_output in [
            "../escape",
            "bin/../escape",
            "/usr/bin/demo",
            "C:bin/demo",
            "C:\\bin\\demo",
            "",
        ] {
            let err = manifest_with_step(&format!(
                "id = \"bad-out\"\ntitle = \"Bad\"\nkind = \"wrapper\"\noutput = {bad_output:?}\ntarget = \"$app_bin/demo\"\n"
            ));
            assert!(
                err.is_err(),
                "expected bad output `{bad_output}` to be rejected"
            );
        }

        // Reject unknown fields on flattened `StepKind::Wrapper`.
        let unknown_field = toml::from_str::<StepDecl>(
            r#"
id = "wrap"
title = "Wrap"
kind = "wrapper"
output = "bin/demo"
target = "$app_bin/demo"
bogus_key = true
"#,
        );
        assert!(unknown_field.is_err(), "unknown field must be rejected");

        // Reject invalid target, unknown template vars, bad env key, and env set+unset conflict.
        let bad_cases = [
            "output = \"bin/demo\"\ntarget = \"/abs/path\"\n",
            "output = \"bin/demo\"\ntarget = \"$project_root/demo\"\n",
            "output = \"bin/demo\"\ntarget = \"command:a/b\"\n",
            "output = \"bin/demo\"\ntarget = \"$app_bin/demo\"\nenv = { \"BAD=KEY\" = \"1\" }\n",
            "output = \"bin/demo\"\ntarget = \"$app_bin/demo\"\nenv_unset = [\"BAD=KEY\"]\n",
            "output = \"bin/demo\"\ntarget = \"$app_bin/demo\"\nenv = { DUP = \"1\" }\nenv_unset = [\"DUP\"]\n",
            "output = \"bin/demo\"\ntarget = \"$app_bin/demo\"\npath_prepend = [\"../escape\"]\n",
            "output = \"bin/demo\"\ntarget = \"$app_bin/demo\"\nworking_directory = \"/etc\"\n",
            "output = \"bin/demo\"\ntarget = \"$app_bin/demo\"\nicon = \"../evil.ico\"\n",
        ];
        for body in bad_cases {
            let err = manifest_with_step(&format!(
                "id = \"bad\"\ntitle = \"Bad\"\nkind = \"wrapper\"\n{body}"
            ));
            assert!(
                err.is_err(),
                "expected invalid wrapper case to fail:\n{body}"
            );
        }

        let _ = WrapperStepDecl::default();
        Ok(())
    }

    #[test]
    fn wrapper_step_is_refused_in_finish_phase() -> Result<(), Box<dyn std::error::Error>> {
        let doc = format!(
            r#"{BASE_PACKAGE}
[[installer_options]]
id = "linux-x64"
name = "Linux x64"
platform = "linux"
platform_name = "Linux"
arch = "x86_64"
result = {{ external = "$vibe_home/ext" }}

[[installer_options.steps]]
id = "wrap-late"
title = "Too late"
phase = "finish"
kind = "wrapper"
output = "bin/demo"
target = "$app_bin/demo"
"#
        );
        let err = match Manifest::parse_str(&doc) {
            Ok(_) => return Err("finish-phase wrapper step must be refused".into()),
            Err(err) => err,
        };
        let message = err.to_string();
        assert!(
            message.contains("wrapper") && message.contains("finish"),
            "unexpected error: {message}"
        );
        Ok(())
    }

    #[test]
    fn launcher_env_and_system_launcher_round_trip_and_omit_when_absent()
    -> Result<(), Box<dyn std::error::Error>> {
        // 1. Existing 1.0.15 manifest without `env` or `system_launcher` emits ZERO new keys.
        let legacy_toml = format!(
            r#"{BASE_PACKAGE}
[[installer_options]]
id = "linux-x64"
name = "Linux x64"
platform = "linux"
platform_name = "Linux"
arch = "x86_64"

[installer_options.installation]
type = "zip"
source = "https://example.invalid/demo.zip"
sha256 = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"

[[installer_options.launchers]]
id = "demo"
name = "Demo"
executable = "$app_bin/demo"
kind = "gui"
"#
        );
        let legacy = Manifest::parse_str(&legacy_toml)?;
        let rendered_legacy = toml::to_string_pretty(&legacy)?;
        assert!(
            !rendered_legacy.contains("system_launcher"),
            "absent system_launcher must be omitted:\n{rendered_legacy}"
        );
        assert!(
            !rendered_legacy.contains("env"),
            "absent launcher env must be omitted:\n{rendered_legacy}"
        );

        // 2. Populated `system_launcher` and `env` parse, validate, and round-trip cleanly.
        let populated_toml = r#"
[package]
group = "org.example"
name = "demo"
kind = "app"
version = "1.0.0"

[application]
id = "demo"
system_launcher = true

[[installer_options]]
id = "linux-x64"
name = "Linux x64"
platform = "linux"
platform_name = "Linux"
arch = "x86_64"

[installer_options.installation]
type = "zip"
source = "https://example.invalid/demo.zip"
sha256 = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"

[[installer_options.launchers]]
id = "demo"
name = "Demo"
executable = "$app_bin/demo"
kind = "gui"
system_launcher = false

[installer_options.launchers.env]
DEMO_ROOT = "$app_root"
DEMO_BIN = "$app_bin"
PROJECT = "$project_root"
HOME_DIR = "$vibe_home"
"#;
        let populated = Manifest::parse_str(populated_toml)?;
        assert_eq!(
            populated
                .application
                .as_ref()
                .and_then(|app| app.system_launcher),
            Some(true)
        );
        let launcher = &populated.installer_options[0].launchers[0];
        assert_eq!(launcher.system_launcher, Some(false));
        assert_eq!(
            launcher.env.get("DEMO_ROOT").map(String::as_str),
            Some("$app_root")
        );
        assert_eq!(
            launcher.env.get("PROJECT").map(String::as_str),
            Some("$project_root")
        );

        let rendered = toml::to_string_pretty(&populated)?;
        let reparsed = Manifest::parse_str(&rendered)?;
        assert_eq!(reparsed.application, populated.application);
        assert_eq!(reparsed.installer_options, populated.installer_options);

        // 3. Invalid launcher `env` keys and unknown template vars are rejected.
        for bad_env in [
            r#""" = "x""#,
            r#""A=B" = "x""#,
            r#"BAD = "$exe_dir""#,
            r#"BAD = "$unknown""#,
        ] {
            let bad = format!(
                r#"{BASE_PACKAGE}
[[installer_options]]
id = "linux-x64"
name = "Linux x64"
platform = "linux"
platform_name = "Linux"
arch = "x86_64"

[installer_options.installation]
type = "zip"
source = "https://example.invalid/demo.zip"
sha256 = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"

[[installer_options.launchers]]
id = "demo"
name = "Demo"
executable = "$app_bin/demo"
kind = "gui"

[installer_options.launchers.env]
{bad_env}
"#
            );
            assert!(
                Manifest::parse_str(&bad).is_err(),
                "expected invalid launcher env `{bad_env}` to fail"
            );
        }

        Ok(())
    }
}
