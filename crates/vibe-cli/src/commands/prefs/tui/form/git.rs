#![deny(unsafe_code)]
use super::super::settings::git::{KEYS, label};
use super::*;
use crate::commands::tg_i18n::UiLang;
use lifecycle::ApplyError;
use vibe_settings::{
    loader::load_layer,
    persist::write_layer,
    resolver::ResolvedPrefs,
    schema::{KeyType, Schema, Scope},
};
use vibe_wt::config::git_settings::*;

#[derive(Debug, Clone)]
pub(super) struct GitForm {
    // Preserve the host snapshot for unrelated settings.
    pub(super) prefs: ResolvedPrefs,
    common: Option<PathBuf>,
    pub(super) repository: bool,
    pub(super) override_active: bool,
    pub(super) error: Option<String>,
}

pub(crate) fn body(decl: &PageDecl, ctx: &BodyCtx<'_>) -> PageBody {
    let mut form = Form {
        description: decl.description.clone(),
        fields: vec![],
        focus: 0,
        write_layer: Layer::L1,
        provenance_open: false,
        paths: LayerPaths::from_env(),
        git: Some(GitForm {
            prefs: ctx.prefs.clone(),
            common: None,
            repository: false,
            override_active: false,
            error: None,
        }),
    };
    form.fields = fields(None, &toml::Table::new());
    PageBody { form }
}
fn fields(settings: Option<&GitWorkflowSettings>, workflow: &toml::Table) -> Vec<FormField> {
    let defaults = [
        toml::Value::from("staging"),
        false.into(),
        "edit: {path}".into(),
        true.into(),
        true.into(),
    ];
    let values = settings.map(|s| {
        [
            toml::Value::from(if s.commit_mode == CommitMode::Staging {
                "staging"
            } else {
                "changelists"
            }),
            s.accept_commits_immediately.into(),
            s.accept_message_template.clone().into(),
            s.accept_run_hooks.into(),
            s.delete_empty_inactive_on_commit.into(),
        ]
    });
    let choices = |i| -> &[&str] {
        match i {
            5 => &["git-username", "none"],
            10 => &["normal", "minimal", "off"],
            14 => &["list", "tree"],
            15 => &["changes-first", "staged-first"],
            _ => &[],
        }
    };
    let extra = (defaults.len()..KEYS.len()).map(|i| {
        choices(i)
            .first()
            .map_or_else(|| toml::Value::from(matches!(i, 8 | 9)), |v| (*v).into())
    });
    defaults
        .into_iter()
        .chain(extra)
        .enumerate()
        .map(|(i, default)| {
            let ty = if default.is_bool() {
                KeyType::Bool
            } else {
                KeyType::String
            };
            let baseline = values
                .as_ref()
                .and_then(|v| v.get(i))
                .or_else(|| workflow.get(KEYS[i].strip_prefix("agents.git.")?))
                .cloned()
                .unwrap_or_else(|| default.clone());
            let meta = KeyMeta::new(KEYS[i], ty, Scope::Machine, label(i, UiLang::En))
                .unwrap()
                .with_default(default);
            let control = if i == 0 {
                FieldControl::Selection(control::Selection::new(
                    "",
                    vec!["staging".into(), "changelists".into()],
                    usize::from(baseline.as_str() == Some("changelists")),
                ))
            } else if i == 5 && baseline.as_str() == Some("custom-prefix") {
                FieldControl::Selection(
                    control::Selection::new(
                        "",
                        vec!["git-username".into(), "none".into(), "custom-prefix".into()],
                        2,
                    )
                    .with_derived_last(),
                )
            } else if !choices(i).is_empty() {
                let options = choices(i);
                FieldControl::Selection(control::Selection::new(
                    "",
                    options.iter().map(|v| v.to_string()).collect(),
                    options
                        .iter()
                        .position(|v| Some(*v) == baseline.as_str())
                        .unwrap_or_default(),
                ))
            } else {
                build_control(&meta, Some(&baseline))
            };
            FormField {
                key: KEYS[i].into(),
                meta,
                control,
                baseline,
            }
        })
        .collect()
}
fn shared(key: &str) -> bool {
    use vibe_settings::schema::register::{Access, descriptor};
    descriptor(key).is_some_and(|row| row.access == Access::Shared)
}
fn workflow(paths: &LayerPaths) -> anyhow::Result<toml::Table> {
    let mut result = toml::Table::new();
    for layer in [Layer::L1, Layer::L2, Layer::L3] {
        let table = match load_layer(paths.path(layer)) {
            Ok(t) => t,
            Err(e) if layer == Layer::L1 => return Err(e.into()),
            Err(_) => continue,
        };
        if let Some(git) = table
            .get("agents")
            .and_then(|a| a.get("git"))
            .and_then(toml::Value::as_table)
        {
            for (name, value) in git {
                if layer == Layer::L1 || shared(&format!("agents.git.{name}")) {
                    result.insert(name.clone(), value.clone());
                }
            }
        }
    }
    Ok(result)
}
impl GitForm {
    pub(super) fn repo_name(&self) -> Option<String> {
        let dir = self.common.as_deref()?;
        let root = if dir.ends_with(".git") {
            dir.parent()?
        } else {
            dir
        };
        Some(root.file_name()?.to_string_lossy().into_owned())
    }
    fn resolve(&self, user: &Path) -> anyhow::Result<GitWorkflowSettings> {
        if let Some(common) = &self.common {
            return Ok(resolve_git_settings(common, user)?);
        }
        // No checkout: an isolated empty common directory keeps the shared resolver
        // authoritative without probing an arbitrary vwt/ relative to the cwd.
        let empty = tempfile::tempdir()?;
        Ok(resolve_git_settings(empty.path(), user)?)
    }
}
impl Form {
    pub(in crate::commands::prefs::tui) fn bind_git(&mut self) {
        if let Some(g) = self.git.as_mut() {
            g.common = self
                .paths
                .l3
                .parent()
                .and_then(Path::parent)
                .and_then(|root| vibe_wt::RepoContext::discover(root).ok())
                .map(|r| r.git_common_dir);
            self.refresh_git();
        }
    }
    pub(in crate::commands::prefs::tui) fn git_repo_name(&self) -> Option<String> {
        self.git
            .as_ref()?
            .repo_name()
            .map(|name| name.replace(char::is_control, " "))
    }
    pub(crate) fn saved_git_mode(&self) -> Option<&str> {
        self.git.as_ref()?;
        self.fields.first()?.baseline.as_str()
    }
    pub(super) fn refresh_git(&mut self) {
        let g = self.git.as_mut().unwrap();
        match g
            .resolve(&self.paths.l1)
            .and_then(|s| Ok((s, workflow(&self.paths)?)))
        {
            Ok((s, user)) => {
                g.error = None;
                g.override_active = s.origin == SettingsOrigin::RepoOverride;
                g.repository = g.override_active;
                self.fields = fields(Some(&s), &user);
            }
            Err(e) => {
                g.error = Some(e.to_string());
                self.fields.clear();
                self.focus = 0;
            }
        }
    }
    pub(super) fn cycle_git(&mut self) {
        let g = self.git.as_mut().unwrap();
        if self.focus == 0 && g.common.is_some() && !g.override_active {
            g.repository = !g.repository;
        }
    }
    pub(super) fn clear_git(&mut self) -> Result<(), ApplyError> {
        let g = self.git.as_ref().unwrap();
        if self.focus == 0
            && g.override_active
            && let Some(common) = &g.common
        {
            clear_git_settings(common).map_err(write_error)?;
            self.refresh_git();
        }
        Ok(())
    }
    pub(super) fn apply_git(&mut self) -> Result<(), ApplyError> {
        let g = self.git.as_ref().unwrap();
        if let Some(message) = &g.error {
            return Err(ApplyError::Load {
                layer: "Git".into(),
                message: message.clone(),
            });
        }
        let mode = self.fields[0].value();
        let repo = g.repository && (!g.override_active || mode != self.fields[0].baseline);
        let changed: Vec<_> = self
            .fields
            .iter()
            .filter(|f| !(g.repository && f.key == KEYS[0]) && f.value() != f.baseline)
            .collect();
        if !repo && changed.is_empty() {
            return Ok(());
        }
        g.resolve(&self.paths.l1).map_err(|e| ApplyError::Load {
            layer: "Git".into(),
            message: e.to_string(),
        })?;
        let (workflow, changed): (Vec<_>, Vec<_>) = changed
            .into_iter()
            .partition(|f| f.key.starts_with("agents.git."));
        if !changed.is_empty() {
            let mut table = load_layer(&self.paths.l1).map_err(|e| ApplyError::Load {
                layer: "L1".into(),
                message: e.to_string(),
            })?;
            let mut schema = Schema::new();
            for field in changed {
                schema.register(field.meta.clone()).unwrap();
                vibe_settings::cli::set_in_layer(
                    &schema,
                    &mut table,
                    &field.key,
                    field.value(),
                    Layer::L1,
                )?;
            }
            write_layer(&self.paths.l1, &table, Layer::L1).map_err(write_error)?;
        }
        for field in workflow {
            use vibe_settings::agents::{Writer, save_setting};
            let layer = if shared(&field.key)
                && (g.common.is_some() || self.paths.l2.is_file() || self.paths.l3.is_file())
            {
                Layer::L3
            } else {
                Layer::L1
            };
            save_setting(
                self.paths.path(layer),
                layer,
                Writer::InteractiveTui,
                &field.key,
                field.value(),
            )
            .map_err(write_error)?;
        }
        if repo && let Some(common) = &g.common {
            let mode = if mode.as_str() == Some("staging") {
                CommitMode::Staging
            } else {
                CommitMode::Changelists
            };
            save_git_settings(common, Some(mode)).map_err(write_error)?;
        }
        self.refresh_git();
        Ok(())
    }
}
fn write_error(e: impl ToString) -> ApplyError {
    ApplyError::Write {
        layer: "Git".into(),
        message: e.to_string(),
    }
}
