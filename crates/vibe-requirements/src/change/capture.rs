//! Origin captures read from the installed world; never fetched.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-AUTHORED-GRAMMAR");

use std::collections::BTreeMap;
use std::path::Path;
use vibe_core::manifest::Lockfile;
use vibe_spec::{Authority, FileResolver, SelectedPackage, SelfCoordinate, SpecAddress};
use vibe_workspace::vibedeps::{SlotRecord, read_slot_record, slot_abs_path};

/// The exact package pin from the lock and the two digests from its slot record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginCapture {
    pub package: String,
    pub manifest_sha256: String,
    /// Normalized slot-relative path used to look up the document's digest.
    pub document_path: String,
    pub document_sha256: String,
}

/// Why the selected project could not supply an installed origin capture.
#[derive(Debug, thiserror::Error)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-AUTHORED-GRAMMAR"
)]
pub enum OriginCaptureError {
    #[error(
        "violates REQ spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-AUTHORED-GRAMMAR: origin address {address} refused: {reason}; fix surface: the cited spec address"
    )]
    Address {
        address: String,
        reason: &'static str,
    },
    #[error(
        "violates REQ spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-AUTHORED-GRAMMAR: {coordinate} is not locked in this project; fix surface: vibe install the origin package"
    )]
    NotInstalled { coordinate: String },
    #[error(
        "violates REQ spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-AUTHORED-GRAMMAR: installed origin unreadable: {0}; fix surface: reinstall the origin package"
    )]
    Unavailable(String),
}

fn row(record: &SlotRecord, path: &str) -> Result<String, OriginCaptureError> {
    record
        .files
        .iter()
        .find(|file| file.path == path)
        .map(|file| format!("sha256:{}", file.sha256))
        .ok_or_else(|| {
            OriginCaptureError::Unavailable(format!("slot record has no row for {path}"))
        })
}

/// Capture the recorded digests of the manifest and the whole cited document.
/// `world_root` is the workspace directory that owns the lock and dependency slots.
///
/// ```
/// use vibe_requirements::change::{OriginCaptureError, capture_origin};
/// let root = tempfile::tempdir().unwrap();
/// let consumer = vibe_spec::SelfCoordinate::new(Some("org.consumer".into()), "demo".into());
/// let result = capture_origin(root.path(), &consumer, "spec://org.example/payments/FEAT-004#DELIVERY");
/// assert!(matches!(result, Err(OriginCaptureError::NotInstalled { .. })));
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-AUTHORED-GRAMMAR"
)]
pub fn capture_origin(
    world_root: &Path,
    consumer: &SelfCoordinate,
    address: &str,
) -> Result<OriginCapture, OriginCaptureError> {
    let refuse = |reason| OriginCaptureError::Address {
        address: address.to_string(),
        reason,
    };
    let addr = SpecAddress::parse(address).map_err(|_| refuse("not a spec:// address"))?;
    let Authority::Package {
        group,
        name,
        version: None,
    } = &addr.authority
    else {
        return Err(refuse("must name group/name without a version"));
    };
    if consumer.group.as_deref() == Some(group.as_str()) && consumer.name == *name {
        return Err(refuse("names this project, not an installed dependency"));
    }
    let group = vibe_core::Group::parse(group).map_err(|_| refuse("invalid group"))?;
    let coordinate = format!("{group}/{name}");
    let lock_path = world_root.join(Lockfile::FILENAME);
    if !lock_path.is_file() {
        return Err(OriginCaptureError::NotInstalled { coordinate });
    }
    let lock = Lockfile::read(&lock_path)
        .map_err(|err| OriginCaptureError::Unavailable(err.to_string()))?;
    let p = lock
        .find(&group, name)
        .ok_or_else(|| OriginCaptureError::NotInstalled {
            coordinate: coordinate.clone(),
        })?;
    if p.materialization.is_in_place() {
        return Err(OriginCaptureError::Unavailable(format!(
            "{coordinate} is installed in place and has no slot record"
        )));
    }
    let slot = slot_abs_path(world_root, &p.group, p.name.as_str(), &p.version);
    let record = read_slot_record(&slot).map_err(OriginCaptureError::Unavailable)?;
    let selected = BTreeMap::from([(
        (p.group.to_string(), p.name.to_string()),
        SelectedPackage::new(p.version.to_string(), &slot),
    )]);
    let file =
        FileResolver::with_selected_world(world_root, world_root, selected, consumer.clone())
            .resolve_file(&addr)
            .map_err(|_| refuse("does not resolve in the installed world"))?;
    let relative = file
        .strip_prefix(&slot)
        .map_err(|_| refuse("resolves outside the locked slot"))?;
    let manifest_sha256 = row(&record, "vibe.toml")?;
    let document_path = vibe_core::machine_json_path(relative);
    let document_sha256 = row(&record, &document_path)?;
    let package = p
        .as_package_ref()
        .map_err(|err| OriginCaptureError::Unavailable(err.to_string()))?
        .to_string();
    Ok(OriginCapture {
        package,
        manifest_sha256,
        document_path,
        document_sha256,
    })
}
