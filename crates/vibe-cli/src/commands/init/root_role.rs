//! Pure planning of the root identity, before any scaffold or settings write.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-024#INIT-ROOT-ROLE");

mod group;

use std::path::Path;

use anyhow::{Context, Result, bail};
use vibe_core::user_config::UserConfig;
use vibe_core::{
    PackageKind,
    manifest::{Manifest, ProjectSection},
};

use super::{
    prompts::{self, ProjectFields},
    validate_group,
};
use crate::{
    cli::{InitArgs, InitType},
    output,
};

pub(super) struct RootPlan {
    pub role: InitType,
    pub fields: ProjectFields,
    pub manifest: Manifest,
    pub app: Option<super::app::Scaffold>,
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-086#INIT-GROUP-PRECEDENCE"
)]
pub(super) fn plan(
    ctx: &output::Context,
    args: &InitArgs,
    root: &Path,
    user_config: &UserConfig,
    interactive: bool,
) -> Result<RootPlan> {
    if args.translates.is_some() {
        bail!("`--translates` requires the nested `vibe init package <group>/<name>` form");
    }
    // A root declaration writes no boot snippet, so a link it was given
    // would be silently dropped; refuse it while nothing exists yet.
    if args.link.is_some() {
        bail!(
            "link_on_root: --link sets the boot snippet of a nested package, and a root declaration writes \
             none (violates spec://org.vibevm.core/vibevm/common/PROP-024#INIT-ROOT-ROLE; \
             fix: `vibe init package <group>/<name> --link static|dynamic`)"
        );
    }
    let manifest_path = root.join(Manifest::FILENAME);
    if manifest_path.exists() {
        return existing(args, Manifest::read(&manifest_path)?);
    }
    let default_name = if args.init_type == Some(InitType::Package) {
        super::helpers::resolve_name(args, root)?
    } else {
        group::project_name(root)
    };
    let initial_group = group::initial_group(args, root)?;
    let fields = prompts::project_fields_from_args(args, &default_name, user_config);
    let (role, fields, group, kind) = if interactive {
        ctx.suspend_progress(|| {
            let mut dialogue = TerminalIdentity { ctx };
            let (role, fields, group) = collect_identity(
                args,
                fields,
                initial_group.as_deref().unwrap_or_default(),
                &mut dialogue,
            )?;
            let fixed_identity = InitArgs {
                name: Some(fields.name.clone()),
                ..args.clone()
            };
            let fields =
                prompts::prompt_fields(&fixed_identity, fields, role == InitType::Package)?;
            let kind = if role == InitType::Package {
                prompts::prompt_kind(args)?
            } else {
                super::package::requested_kind(args)?
            };
            Ok::<_, anyhow::Error>((role, fields, Some(group), kind))
        })?
    } else {
        let role = args.init_type.unwrap_or(InitType::Project);
        validate_metadata(args, role)?;
        let mut fields = fields;
        if role == InitType::Package && args.version.is_none() {
            fields.version = "0.1.0".to_string();
        }
        (
            role,
            fields,
            initial_group,
            super::package::requested_kind(args)?,
        )
    };
    validate_fields(&fields, true)?;
    if let Some(group) = &group {
        validate_group(group)?;
    }
    let app = super::app::prepare(
        &args.app,
        (role == InitType::Package).then_some(kind),
        &fields.name,
    )?;
    let manifest = new_manifest(args, role, group.as_deref(), kind, &fields, app.as_ref())?;
    Ok(RootPlan {
        role,
        fields,
        manifest,
        app,
    })
}

pub(super) fn validate_metadata(_args: &InitArgs, _role: InitType) -> Result<()> {
    Ok(())
}

/// The identity dialogue finishes before metadata and before any writes.
trait IdentityDialogue {
    fn introduction(&mut self);
    fn group(&mut self, default: &str) -> Result<String>;
    fn name(&mut self, default: &str) -> Result<String>;
    fn role(&mut self) -> Result<InitType>;
}

struct TerminalIdentity<'a> {
    ctx: &'a output::Context,
}

impl IdentityDialogue for TerminalIdentity<'_> {
    fn introduction(&mut self) {
        prompts::identity_introduction(self.ctx);
    }

    fn group(&mut self, default: &str) -> Result<String> {
        prompts::text_help(super::help::InitField::Group, false, default, false)
    }

    fn name(&mut self, default: &str) -> Result<String> {
        prompts::text_help(super::help::InitField::Name, false, default, false)
    }

    fn role(&mut self) -> Result<InitType> {
        let lang = super::help::ui_lang();
        let selected = crate::output::prompts::choose_opt_interruptible_with_help(
            super::help::label(super::help::InitField::Role, false, lang),
            &crate::output::prompts::named(&["project", "package"]),
            0,
            super::help::article(super::help::InitField::Role, lang),
        )?
        .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::Interrupted))?;
        Ok(if selected == 0 {
            InitType::Project
        } else {
            InitType::Package
        })
    }
}

fn collect_identity(
    args: &InitArgs,
    mut fields: ProjectFields,
    default_group: &str,
    dialogue: &mut impl IdentityDialogue,
) -> Result<(InitType, ProjectFields, String)> {
    dialogue.introduction();
    let group = match &args.group {
        Some(group) => group.clone(),
        None => dialogue.group(default_group)?.trim().to_string(),
    };
    validate_group(&group)?;
    if args.name.is_none() {
        fields.name = dialogue.name(&fields.name)?;
    }
    vibe_core::PackageName::parse(&fields.name).context("invalid initialization name")?;
    let role = match args.init_type {
        Some(role) => role,
        None => dialogue.role()?,
    };
    validate_metadata(args, role)?;
    if role == InitType::Package && args.version.is_none() {
        fields.version = "0.1.0".to_string();
    }
    Ok((role, fields, group))
}

pub(super) fn parse_spec_format(
    raw: Option<&str>,
) -> Result<Option<vibe_core::manifest::SpecFormat>> {
    match raw {
        None => Ok(None),
        Some("mixed") => Ok(Some(vibe_core::manifest::SpecFormat::Mixed)),
        Some("markdown") => Ok(Some(vibe_core::manifest::SpecFormat::Markdown)),
        Some("xml") => Ok(Some(vibe_core::manifest::SpecFormat::Xml)),
        Some(other) => {
            bail!("invalid initialization spec_format `{other}`; expected mixed, markdown or xml")
        }
    }
}

pub(super) fn parse_materialization(
    raw: Option<&str>,
) -> Result<vibe_core::manifest::Materialization> {
    match raw {
        None | Some("copy") => Ok(vibe_core::manifest::Materialization::Copy),
        Some("hardlink") => Ok(vibe_core::manifest::Materialization::Hardlink),
        Some("in-place") => Ok(vibe_core::manifest::Materialization::InPlace),
        Some(other) => bail!(
            "invalid initialization materialization `{other}`; expected copy, hardlink or in-place"
        ),
    }
}

pub(super) fn validate_fields(fields: &ProjectFields, qualified_name: bool) -> Result<()> {
    if qualified_name {
        vibe_core::PackageName::parse(&fields.name).context("invalid initialization name")?;
    } else if fields.name.trim().is_empty() {
        bail!("project name must not be empty");
    }
    semver::Version::parse(&fields.version).context("invalid initialization version")?;
    if !matches!(fields.format.as_str(), "normal" | "simple") {
        bail!(
            "invalid initialization format `{}`; expected normal or simple",
            fields.format
        );
    }
    parse_spec_format(fields.spec_format.as_deref())?;
    parse_materialization(fields.materialization.as_deref())?;
    Ok(())
}

fn new_manifest(
    args: &InitArgs,
    role: InitType,
    group: Option<&str>,
    kind: PackageKind,
    fields: &ProjectFields,
    app: Option<&super::app::Scaffold>,
) -> Result<Manifest> {
    let mut manifest = Manifest {
        active: args
            .stack
            .as_ref()
            .map(|stack| vibe_core::manifest::ActiveSection {
                stack: Some(stack.clone()),
            }),
        registries: super::resolve_registry_sections(args),
        ..Default::default()
    };
    match role {
        InitType::Project => {
            let format = match fields.format.as_str() {
                "simple" => Some(vibe_core::manifest::PackageFormat::Simple),
                _ => Some(vibe_core::manifest::PackageFormat::Normal),
            };
            manifest.project = Some(ProjectSection {
                name: fields.name.clone(),
                group: group.map(vibe_core::Group::parse).transpose()?,
                kind: args.kind.is_some().then_some(kind),
                version: fields.version.clone(),
                epoch: Some(1),
                process: None,
                process_mode: Some(super::process_plan::mode(args).into()),
                spec_format: parse_spec_format(fields.spec_format.as_deref())?,
                sources: None,
                authors: fields.authors.clone(),
                license: (!fields.license.is_empty()).then(|| fields.license.clone()),
                description: (!fields.description.is_empty()).then(|| fields.description.clone()),
                title: None,
                homepage: None,
                keywords: Vec::new(),
                format,
                materialization: parse_materialization(fields.materialization.as_deref())?,
            })
        }
        InitType::Package => {
            let group = group.context("a package root requires `--group <reverse-DNS>`")?;
            if kind == PackageKind::Doc {
                let doc = super::doc::root_manifest(group, &fields.name, fields)?;
                manifest.package = doc.package;
                manifest.documents = doc.documents;
                manifest.i18n = doc.i18n;
            } else {
                let mut table = toml::Table::new();
                for (key, value) in [
                    ("name", fields.name.as_str()),
                    ("group", group),
                    ("kind", kind.as_str()),
                    ("version", fields.version.as_str()),
                    ("license", fields.license.as_str()),
                    ("description", fields.description.as_str()),
                    ("format", fields.format.as_str()),
                ] {
                    table.insert(key.to_string(), toml::Value::String(value.to_string()));
                }
                table.insert("epoch".into(), toml::Value::Integer(1));
                if let Some(sf) = fields.spec_format.as_deref() {
                    table.insert("spec_format".into(), toml::Value::String(sf.to_string()));
                }
                if let Some(mat) = fields.materialization.as_deref().filter(|m| *m != "copy") {
                    table.insert(
                        "materialization".into(),
                        toml::Value::String(mat.to_string()),
                    );
                }
                table.insert(
                    "authors".into(),
                    toml::Value::Array(
                        fields
                            .authors
                            .iter()
                            .cloned()
                            .map(toml::Value::String)
                            .collect(),
                    ),
                );
                manifest.package = Some(toml::Value::Table(table).try_into()?);
                super::kinds::declare_in_root(&mut manifest, kind, group, &fields.name)?;
                if let Some(app) = app {
                    app.declare(&mut manifest);
                }
            }
        }
    }
    manifest.validate()?;
    Ok(manifest)
}

fn existing(args: &InitArgs, manifest: Manifest) -> Result<RootPlan> {
    let (role, name, group, version, authors, license, description, format) = if let Some(package) =
        &manifest.package
    {
        (
            InitType::Package,
            package.name.clone(),
            Some(package.group.as_str()),
            package.version.to_string(),
            package.authors.clone(),
            package.license.clone().unwrap_or_default(),
            package.description.clone().unwrap_or_default(),
            match package.format {
                vibe_core::manifest::PackageFormat::Normal => "normal",
                vibe_core::manifest::PackageFormat::Simple => "simple",
            }
            .to_string(),
        )
    } else if let Some(project) = &manifest.project {
        if let (Some(stored), Some(requested)) = (project.process_mode, args.process_mode) {
            anyhow::ensure!(
                stored == requested.into(),
                "requested process conflicts with existing project process_mode"
            );
        }
        (
            InitType::Project,
            project.name.clone(),
            project.group.as_ref().map(vibe_core::Group::as_str),
            project.version.clone(),
            project.authors.clone(),
            project.license.clone().unwrap_or_default(),
            project.description.clone().unwrap_or_default(),
            match project.format {
                Some(vibe_core::manifest::PackageFormat::Simple) => "simple",
                _ => "normal",
            }
            .to_string(),
        )
    } else {
        bail!(
            "existing root has no project or package identity; init does not convert workspace roles"
        );
    };
    if args.init_type.is_some_and(|requested| requested != role) {
        bail!("existing root declaration is {role:?}; init does not convert project/package roles");
    }
    validate_metadata(args, role)?;
    let requested_group = args
        .group
        .as_deref()
        .map(|group| {
            validate_group(group)?;
            Ok::<_, anyhow::Error>(vibe_core::Group::parse(group)?)
        })
        .transpose()?;
    if requested_group
        .as_ref()
        .is_some_and(|requested| Some(requested.as_str()) != group)
        || args
            .name
            .as_deref()
            .is_some_and(|requested| requested != name)
    {
        bail!(
            "requested group/name differs from the existing root identity; init preserves authored manifests"
        );
    }
    let requested = prompts::project_fields_from_args(args, &name, &UserConfig::default());
    validate_fields(&requested, role == InitType::Package)?;
    super::package::requested_kind(args)?;
    let app = super::app::existing(&args.app, &manifest, &name)?;
    manifest.validate()?;
    Ok(RootPlan {
        role,
        fields: ProjectFields {
            name,
            version,
            authors,
            license,
            description,
            format,
            spec_format: manifest
                .consumer_node()
                .and_then(|n| n.spec_format)
                .map(|sf| sf.as_str().to_string()),
            materialization: manifest.materialization().and_then(|m| match m {
                vibe_core::manifest::Materialization::Copy => None,
                vibe_core::manifest::Materialization::Hardlink => Some("hardlink".to_string()),
                vibe_core::manifest::Materialization::InPlace => Some("in-place".to_string()),
            }),
        },
        manifest,
        app,
    })
}

#[cfg(test)]
#[path = "root_role_tests.rs"]
mod tests;
