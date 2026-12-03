//! In-process CLI dispatch; never changes the process-wide working directory.
use anyhow::{Result, bail, ensure};
use clap::Parser;
use std::path::Path;

pub(in crate::commands::workspace_tui) fn run(
    args: Vec<String>,
    root: &Path,
    offline: bool,
    ctx: &crate::output::Context,
) -> Result<()> {
    ensure!(
        ctx.is_json(),
        "background commands require structured output"
    );
    let mut cli = crate::cli::Cli::try_parse_from(
        ["vibe".to_owned(), "--json".to_owned()]
            .into_iter()
            .chain(args),
    )
    .map_err(|_| anyhow::anyhow!("invalid action parameters"))?;
    bind_paths(&mut cli.command, root);
    // The caller owns progress and the confirmation bridge. Installing a terminal
    // renderer or replacing the confirmation handler here would escape the TUI.
    let _attendance = crate::commands::tg_auth::scope(ctx, offline);
    let result = match cli.command {
        crate::cli::Command::Registry(args) => crate::commands::registry::run(ctx, args, offline)
            .and_then(|code| {
                ensure!(matches!(code, None | Some(0)), "registry command failed");
                Ok(())
            }),
        crate::cli::Command::Tg(args) => crate::commands::tg::run(ctx, args, offline),
        crate::cli::Command::Install(args) => {
            let progress = ctx.progress();
            let mut network =
                vibe_net::enter(progress.cancellation(), vibe_core::net::route().clone());
            let mut stop = crate::composition::cancellation::StopInput::none();
            let seed = crate::read_env_opt("VIBE_NO_DEFAULT_REGISTRY").is_none();
            let embedded = if seed && crate::read_env_opt("CI").is_none() {
                crate::commands::vvm::derive_self(std::env::current_exe().ok().as_deref())
                    .and_then(|location| crate::commands::vvm::embedded_root_at(location.root))
            } else {
                None
            };
            crate::commands::global_mcp_dispatch::run_install(
                ctx,
                *args,
                embedded,
                offline,
                seed,
                &mut stop,
                &mut network,
            )
        }
        _ => bail!("invalid background action command"),
    };
    // Command errors may embed URLs, private invite hashes, file contents or
    // credentials. Never forward their display chain into a result card.
    result.map_err(|_| {
        anyhow::anyhow!(
            "{}",
            crate::commands::tg_i18n::tr(
                "The operation failed. Check the fields, account and permissions.",
                "Операция не выполнена. Проверьте поля, учётную запись и права доступа."
            )
        )
    })
}

fn bind_paths(command: &mut crate::cli::Command, root: &Path) {
    use crate::cli::{
        Command, RegistrySubcommand as R, TgSpotPkgSubcommand as P, TgSpotSubcommand as S,
    };
    let bind = |p: &mut std::path::PathBuf| *p = root.join(&*p);
    let opt = |p: &mut Option<std::path::PathBuf>| {
        if let Some(p) = p {
            bind(p);
        }
    };
    if let Command::Install(args) = command {
        bind(&mut args.path);
        return;
    }
    let Command::Registry(args) = command else {
        return;
    };
    let Some(command) = &mut args.command else {
        return;
    };
    match command {
        R::Sync(args) => bind(&mut args.path),
        R::Add(args) => bind(&mut args.path),
        R::Remove(args) => match &mut args.target {
            crate::cli::RegistryRemoveTarget::Registry(args) => bind(&mut args.path),
            crate::cli::RegistryRemoveTarget::Mirror(args) => bind(&mut args.path),
        },
        R::Spot { spot, .. } => match &mut spot.command {
            S::Create { export_access, .. } => opt(export_access),
            S::Share {
                package_dir,
                image,
                message_file,
                ..
            } => {
                bind(package_dir);
                opt(image);
                opt(message_file);
            }
            S::ExportAccess {
                path, message_file, ..
            } => {
                opt(path);
                opt(message_file);
            }
            S::Import { access_file, .. }
                if vibe_registry::spot::share_link::parse_telegram_message_link(access_file)
                    .is_none() =>
            {
                *access_file = root.join(&*access_file).to_string_lossy().into_owned();
            }
            S::Pkg(args) => match &mut args.command {
                P::Publish {
                    package_dirs,
                    cover,
                    message_file,
                    ..
                } => {
                    for package_dir in package_dirs {
                        bind(package_dir);
                    }
                    opt(cover);
                    opt(message_file);
                }
                P::PublishBatch { batch_file, .. } => bind(batch_file),
                P::EditMessage { message_file, .. } => opt(message_file),
                P::UpdateMeta { cover, .. } => opt(cover),
                _ => {}
            },
            _ => {}
        },
        _ => {}
    }
}
