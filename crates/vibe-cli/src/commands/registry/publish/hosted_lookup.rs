specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#REGISTRY-PROVIDED-BY-PROVENANCE");

use anyhow::Result;

// Only a host discovery failure is a missing baseline. The same HTTP error
// during repository creation must retain its original effect and diagnostic.
pub(super) struct HostedLookup(pub(super) Box<dyn vibe_publish::RepoCreator>);

impl vibe_publish::RepoCreator for HostedLookup {
    fn repo_exists_controlled(
        &self,
        org: &vibe_publish::ValidatedOrg,
        name: &str,
        token: &vibe_core::cancellation::CancellationToken,
    ) -> Result<bool, vibe_publish::PublishError> {
        self.0
            .repo_exists_controlled(org, name, token)
            .map_err(lookup_error)
    }
    fn repo_exists(
        &self,
        org: &vibe_publish::ValidatedOrg,
        name: &str,
    ) -> Result<bool, vibe_publish::PublishError> {
        self.0.repo_exists(org, name).map_err(lookup_error)
    }
    fn expected_org(&self) -> Option<&str> {
        self.0.expected_org()
    }
    fn host_name(&self) -> &str {
        self.0.host_name()
    }
    fn push_url(&self, org: &vibe_publish::ValidatedOrg, name: &str) -> String {
        self.0.push_url(org, name)
    }
    fn create_repo_controlled(
        &self,
        org: &vibe_publish::ValidatedOrg,
        name: &str,
        opts: &vibe_publish::CreateOpts,
        token: &vibe_core::cancellation::CancellationToken,
    ) -> Result<vibe_publish::RepoInfo, vibe_publish::PublishError> {
        self.0.create_repo_controlled(org, name, opts, token)
    }
    fn create_repo(
        &self,
        org: &vibe_publish::ValidatedOrg,
        name: &str,
        opts: &vibe_publish::CreateOpts,
    ) -> Result<vibe_publish::RepoInfo, vibe_publish::PublishError> {
        self.0.create_repo(org, name, opts)
    }
}

fn lookup_error(error: vibe_publish::PublishError) -> vibe_publish::PublishError {
    use vibe_publish::PublishError::*;
    match error {
        Cancelled { .. } | ControlUnavailable { .. } | ScopeViolation { .. } => error,
        _ => AnchorBaselineUnavailable,
    }
}
