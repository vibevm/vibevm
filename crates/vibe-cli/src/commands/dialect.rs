//! `vibe dialect`: the dialect editions this vibe reads and the dialect sources
//! of a project (PROP-081 §10).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-COMMANDS");

use anyhow::Result;
use specmark::spec;

use crate::output::Context;

/// `vibe dialect`: list the editions this vibe reads, or check the dialect
/// sources of a project.
#[derive(Debug, clap::Args)]
pub struct DialectArgs {
    #[command(subcommand)]
    pub command: DialectCommand,
}

/// The subcommands of `vibe dialect`.
#[derive(Debug, clap::Subcommand)]
pub enum DialectCommand {
    /// Print the recipes of the registry, one `<dialect>/<edition>#<revision>` per line.
    List,
}

/// Run one `vibe dialect` subcommand. `Ok(Some(code))` asks the composition
/// root to exit with that code after the output is written.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-COMMANDS")]
pub fn run(ctx: &Context, args: DialectArgs) -> Result<Option<u8>> {
    match args.command {
        DialectCommand::List => {
            list(ctx)?;
            Ok(None)
        }
    }
}

fn list(ctx: &Context) -> Result<()> {
    let ids: Vec<String> = vibe_dialect::recipes()
        .iter()
        .map(ToString::to_string)
        .collect();
    if ctx.is_json() {
        println!("{}", serde_json::to_string(&ids)?);
    } else {
        for id in ids {
            println!("{id}");
        }
    }
    Ok(())
}
