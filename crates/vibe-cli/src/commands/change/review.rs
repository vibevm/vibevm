specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-COMMAND");

use crate::{
    cli::{ChangeReviewArgs, ReviewFormat},
    output::Context,
};
use vibe_requirements::change::review::{render_markdown, render_text, review_change};
use vibe_trace::providers::HostTraceCoverage;

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-COMMAND")]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-COMMAND")]
pub(super) fn run(ctx: &Context, args: ChangeReviewArgs) -> anyhow::Result<Option<u8>> {
    let format = match (ctx.is_json(), args.format) {
        (true, Some(ReviewFormat::Text | ReviewFormat::Markdown)) => {
            eprintln!("error: --json conflicts with a non-JSON --format");
            return Ok(Some(crate::exit_code::USAGE));
        }
        (true, _) => ReviewFormat::Json,
        (false, format) => format.unwrap_or(ReviewFormat::Text),
    };
    let selected = super::selected(&args.path, &args.target_pair)?;
    let today = chrono::Utc::now().date_naive().to_string();
    let report = review_change(
        &selected,
        &args.id,
        args.against.as_deref(),
        args.with_coverage,
        &today,
        &HostTraceCoverage,
    )?;
    match format {
        ReviewFormat::Json => println!("{}", serde_json::to_string_pretty(&report)?),
        ReviewFormat::Text => print!("{}", render_text(&report)),
        ReviewFormat::Markdown => print!("{}", render_markdown(&report)),
    }
    Ok(None)
}
