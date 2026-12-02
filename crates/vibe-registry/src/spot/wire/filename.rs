//! Presentation-only names for Telegram documents. Never use these to select an artifact.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-KIND");
use super::SpotWireError;
pub fn validate_spot_filename(raw: &str) -> Result<String, SpotWireError> {
    let name = raw.trim();
    if raw.chars().any(char::is_control)
        || name.is_empty()
        || name == "."
        || name.contains("..")
        || name.contains(['/', '\\'])
        || name.chars().count() > 128
    {
        return Err(SpotWireError::InvalidPayload(
            "invalid Telegram document filename",
        ));
    }
    Ok(name.to_owned())
}
pub(crate) fn part_filename(name: &str, idx: usize, count: usize) -> String {
    if count == 1 {
        return name.into();
    }
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => {
            format!("{stem}-part-{idx}.{ext}")
        }
        _ => format!("{name}-part-{idx}"),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        assert_eq!(
            validate_spot_filename(" MyApp-1.0.tar.gz ").unwrap(),
            "MyApp-1.0.tar.gz"
        );
        for invalid in [
            "",
            "  ",
            ".",
            "a..b",
            "dir/a",
            "dir\\a",
            "x\0",
            "x\n",
            &"я".repeat(129),
        ] {
            assert!(validate_spot_filename(invalid).is_err());
        }
        assert_eq!(part_filename("Release_2.png", 1, 3), "Release_2-part-1.png");
        assert_eq!(part_filename("Release", 0, 2), "Release-part-0");
        assert_eq!(part_filename("Single.png", 0, 1), "Single.png");
    }
}
