//! Bounded, local caption input. Errors never include the text or a caller-supplied path.
use anyhow::{Context, Result, ensure};
use std::{io::Read, path::Path};
use vibe_registry::spot::markdown::{
    FormattedTelegramText, markdown_to_telegram, validate_caption,
};
pub(super) fn load(
    message: Option<&str>,
    file: Option<&Path>,
) -> Result<Option<FormattedTelegramText>> {
    const MAX: usize = 64 * 1024;
    let raw = match (message, file) {
        (None, None) => return Ok(None),
        (Some(s), None) => {
            ensure!(s.len() <= MAX, "Markdown input exceeds 64 KiB");
            s.to_owned()
        }
        (None, Some(p)) => {
            let f = std::fs::File::open(p).context("cannot open Markdown file")?;
            ensure!(
                f.metadata()?.is_file(),
                "Markdown input must be a regular file"
            );
            let mut data = Vec::new();
            f.take((MAX + 1) as u64)
                .read_to_end(&mut data)
                .context("cannot read Markdown file")?;
            ensure!(data.len() <= MAX, "Markdown input exceeds 64 KiB");
            String::from_utf8(data)
                .map_err(|_| anyhow::anyhow!("Markdown file must contain UTF-8 text"))?
        }
        _ => anyhow::bail!("choose --message or --message-file, not both"),
    };
    let body = markdown_to_telegram(&raw);
    validate_caption(&body.text)?;
    Ok(Some(body))
}
