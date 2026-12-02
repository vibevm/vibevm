//! Caption validation before any publication network operation.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-PUBLISH");
use super::SpotPublishError;
/// Construct and validate the first caption before accessing Telegram (also used by dry-run).
pub fn package_caption(
    header: &str,
    description: Option<&str>,
    entities: Option<&[crate::spot::markdown::TelegramEntity]>,
) -> Result<(String, Vec<crate::spot::markdown::TelegramEntity>), SpotPublishError> {
    let caption = match (description, entities) {
        (d, Some(_)) => d.unwrap_or_default().to_owned(),
        (Some(d), None) => format!("{header} — {d}"),
        _ => header.into(),
    };
    crate::spot::markdown::validate_caption(&caption)?;
    let units = caption.encode_utf16().count();
    let entities = entities.unwrap_or_default();
    if entities.iter().any(|e| {
        e.offset
            .checked_add(e.length)
            .is_none_or(|end| end as usize > units)
    }) {
        return Err(SpotPublishError::Io(
            "caption entity outside description".into(),
        ));
    }
    Ok((caption, entities.to_vec()))
}
