//! Seed flow requirements only for a newly created, registry-enabled project.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#INIT-MINUTE-ZERO");

use super::{process_plan, root_role::RootPlan, stealth};
use crate::cli::{InitArgs, InitProcessMode as Mode, InitType};
use anyhow::Result;
use vibe_core::PackageRef;

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-094#SDD-1016-DO-AND-SHORT-SKILLS"
)]
pub(super) fn seed_manifest(args: &InitArgs, plan: &mut RootPlan, eligible: bool) -> Result<bool> {
    if !eligible
        || plan.role != InitType::Project
        || args.detect_stack
        || args.from_flow.is_some()
        || stealth::has_stealth_flags(args)
        || args.no_sdd_flow
        || args.no_registry
        || (args.registry.is_none()
            && args.registry_url.is_none()
            && crate::read_env_opt("VIBE_NO_DEFAULT_REGISTRY").is_some())
    {
        return Ok(false);
    }
    let flow = match process_plan::mode(args) {
        Mode::Classic => return Ok(false),
        Mode::Vibesdd => {
            if let Some(project) = &mut plan.manifest.project {
                project.process.get_or_insert_with(|| "vibesdd".into());
            }
            "vibesdd"
        }
        Mode::Openspec => "vibeopenspec",
        Mode::Speckit => "vibespeckit",
    };
    for name in [flow, "bounded"] {
        let requirement = PackageRef::parse(&format!("flow:org.vibevm.sdd/{name}@>=1.0.15"))?;
        let packages = &mut plan.manifest.requires.packages;
        if !packages.contains(&requirement) {
            packages.push(requirement);
        }
    }
    Ok(true)
}
