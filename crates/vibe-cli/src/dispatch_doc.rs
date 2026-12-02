specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#cli-surface");

use crate::{cli::DocArgs, commands, output::Context};

pub(crate) fn run(ctx: &Context, args: DocArgs, env: commands::doc::DocEnv) -> anyhow::Result<()> {
    commands::doc::run(ctx, args, env)
}
