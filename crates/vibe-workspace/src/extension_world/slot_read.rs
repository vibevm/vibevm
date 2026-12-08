//! Read a selected extension manifest without following inner links.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-054#ORDER-LAW");
use super::*;
pub(super) fn manifest(
    workspace_root: &Path,
    package: &LockedPackage,
    root: &Path,
    manifest_path: PathBuf,
) -> Result<(PathBuf, Manifest), ExtensionWorldError> {
    let read = || -> anyhow::Result<_> {
        let project = vibe_safefs::Project::open(&workspace_root.canonicalize()?)?;
        let rel = crate::path_to_slash(root.strip_prefix(workspace_root)?);
        let slot = if package.materialization.is_in_place() {
            project.dir(&rel.split('/').collect::<Vec<_>>(), false)?
        } else {
            crate::vibedeps::open_declared_slot_with_policy(
                &project,
                &rel,
                &crate::vibedeps::resolve_trusted_policy(&project)?,
            )?
        };
        let bytes = project
            .read_source_bytes_in(&slot, Manifest::FILENAME)?
            .ok_or_else(|| anyhow::anyhow!("missing slot manifest"))?;
        Ok((
            slot.path().to_owned(),
            Manifest::parse_str(std::str::from_utf8(&bytes)?)?,
        ))
    };
    read().map_err(|error| ExtensionWorldError::UnreadableSlot {
        manifest: manifest_path.clone(),
        source: Box::new(vibe_core::Error::Read {
            path: manifest_path,
            source: std::io::Error::other(error),
        }),
    })
}
