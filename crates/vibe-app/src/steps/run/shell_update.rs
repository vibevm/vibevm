//! An ordinary external update needs an authored update command. A same-version
//! refresh can instead rerun the normal install command, without forcing it.
use super::*;
pub(super) fn check<'a>(
    flags: &RunFlags,
    shells: impl Iterator<Item = &'a crate::steps::PlannedStep>,
    key: &str,
) -> Result<(), AppError> {
    let shells: Vec<_> = shells
        .filter_map(|planned| match &planned.step.kind {
            StepKind::Shell { update, .. } if planned.step.origin == StepOrigin::Authored => {
                Some(update.is_some())
            }
            _ => None,
        })
        .collect();
    if flags.update_in_place
        && !flags.allow_install_fallback
        && !flags.force
        && !shells.is_empty()
        && !shells.contains(&true)
    {
        return Err(AppError::MissingUpdate { key: key.into() });
    }
    Ok(())
}
