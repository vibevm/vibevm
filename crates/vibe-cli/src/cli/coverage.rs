specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-COMMAND");

use std::path::PathBuf;
use vibe_requirements::coverage::{CoverageQuery, validate_query};

#[derive(Debug, clap::Args)]
#[command(group(clap::ArgGroup::new("selector").required(true).multiple(false).args(["change", "prefix"])))]
pub struct CoverageArgs {
    #[command(flatten)]
    pub target_pair: crate::cli::TargetPairArgs,
    /// Report requirements affected or added by this change.
    #[arg(long, value_name = "ID", value_parser = change)]
    pub change: Option<String>,
    /// Report live baseline requirements under this spec:// address prefix.
    #[arg(long, value_name = "URI", value_parser = prefix)]
    pub prefix: Option<String>,
    /// Read run evidence from this local JSON file.
    #[arg(long, value_name = "PATH")]
    pub evidence: Option<PathBuf>,
    /// Select a project or workspace node.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}

fn change(value: &str) -> Result<String, String> {
    validate_query(&CoverageQuery {
        change: Some(value.into()),
        prefix: None,
    })
    .map_err(|error| error.to_string())?;
    Ok(value.into())
}

fn prefix(value: &str) -> Result<String, String> {
    validate_query(&CoverageQuery {
        change: None,
        prefix: Some(value.into()),
    })
    .map_err(|error| error.to_string())?;
    Ok(value.into())
}
