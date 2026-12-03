//! Read-only promotion ingress. A verified choice does not initialize its destination.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-DIALECT-BRIDGE");
use super::*;
use vibe_spec::{FileResolver, SelfCoordinate, SpecAddress};
use vibe_workflow::tracks::selection;

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-DIALECT-BRIDGE"
)]
pub(super) fn start(p: &Project, track: WorkflowTrack, file: &str) -> Result<Value> {
    if !matches!(track, WorkflowTrack::Import | WorkflowTrack::Adopt) {
        return Err(UnsupportedTrack.into());
    }
    let (choice, report) = selection::verify(p, track, file)?;
    if choice.selection.subject_revision.is_none()
        || !report.domains.iter().any(|d| {
            d.domain == "."
                && d.project_process.as_deref() == Some("vibesdd")
                && !d.installed.is_empty()
        })
    {
        return Err(PrerequisiteMissing.into());
    }
    let bytes = p
        .read_source_bytes("vibe.toml")
        .map_err(|_| PrerequisiteMissing)?
        .ok_or(PrerequisiteMissing)?;
    let text = std::str::from_utf8(&bytes).map_err(|_| PrerequisiteMissing)?;
    let manifest =
        vibe_core::manifest::Manifest::parse_str(text).map_err(|_| PrerequisiteMissing)?;
    let node = manifest.project.ok_or(PrerequisiteMissing)?;
    let world = |g: &vibe_core::Group| g.as_str() == "org.vibevm.world";
    if !manifest
        .requires
        .packages
        .iter()
        .any(|r| r.name == "vibesdd" && r.group.as_ref().is_some_and(world))
    {
        return Err(PrerequisiteMissing.into());
    }
    let resolver = FileResolver::with_selected_world(
        p.root_path(),
        p.root_path(),
        Default::default(),
        SelfCoordinate::new(node.group.map(|g| g.to_string()), node.name),
    );
    let addr = SpecAddress::parse(&choice.target).map_err(|_| MissingSelection)?;
    resolver
        .resolve_file(&addr)
        .map_err(|_| PrerequisiteMissing)?;
    // Track activation and pinned staging belong to the subsequent promotion entry.
    Err(UnsupportedTrack.into())
}
