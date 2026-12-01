specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#command-summary");

use crate::{cli::ShowSectionArgs, output};
use vibe_workspace::spec_section::{self, ReadOptions};

pub(super) fn run_section(ctx: &output::Context, args: ShowSectionArgs) -> anyhow::Result<()> {
    let root = super::resolve_project_root(&args.path)?;
    let read = spec_section::read(
        &root,
        &args.address,
        ReadOptions {
            expand_embeds: args.expand_embeds,
        },
    )?;
    if ctx.is_json() {
        return ctx.emit_json(&read);
    }

    let mut package = read.package;
    if let Some(version) = read.version {
        package.push('@');
        package.push_str(&version);
    }
    println!(
        "--- {} ({package}, {}, {}, sha256:{})",
        read.address,
        read.file,
        read.disposition.as_str(),
        read.sha256
    );
    print!("{}", read.text);
    if !read.text.ends_with('\n') {
        println!();
    }
    Ok(())
}
