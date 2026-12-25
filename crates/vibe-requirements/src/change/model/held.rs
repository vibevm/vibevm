#![deny(unsafe_code)]
//! Native delta writers keep one change directory from lock acquisition through recheck.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS");

use super::{ChangeModel, ModelError, parse_model};
use crate::change::{PIN_PROTOCOL, PinReport, SavedChangeError, plan_pins, read, read_documents};
use std::io;
use std::path::{Path, PathBuf};
use vibe_core::manifest::change::{
    CHANGE_MANIFEST, ChangeContext, ChangeId, DELTA_FILE, DeltaPin, plan_delta_pins,
};
use vibe_dialect::{Diagnostic, Severity, diagnostic::CONCURRENT_MANIFEST_EDIT};
use vibe_safefs::{FileIdentity, Pinned, Project};
use vibe_workspace::SelectedWorkspace;

type PinResult = Result<PinReport, Box<dyn std::error::Error + Send + Sync>>;

fn concurrent(id: &str, message: &str, fix: &str) -> PinReport {
    PinReport {
        protocol: PIN_PROTOCOL,
        change: id.into(),
        operations: Vec::new(),
        diagnostics: vec![Diagnostic {
            severity: Severity::Error,
            code: CONCURRENT_MANIFEST_EDIT,
            message: message.into(),
            file: None,
            start_line: None,
            end_line: None,
            address: None,
            fix: Some(fix.into()),
        }],
    }
}

/// The selected node and change directory; opening them does not read any change inputs.
/// ```
/// # use vibe_requirements::change::{HeldChange, ModelError};
/// # fn writer(selected: &vibe_workspace::SelectedWorkspace, id: &str) -> Result<(), Box<dyn std::error::Error>> {
/// let change = HeldChange::open(selected, id)?;
/// let _guard = change.directory().create_delta_lock()?;
/// let read = change.read_model()?;
/// assert_eq!(read.model().id, id);
/// read.recheck()?; // immediately before publication or a no-edit return
/// # Ok(()) }
/// ```
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS")]
pub struct HeldChange {
    project: Project,
    context: ChangeContext,
    logical: PathBuf,
    directory: Pinned,
    ancestry: Vec<FileIdentity>,
}

/// A model and its immutable delta preimage, bound to the directory that supplied it.
/// ```
/// # fn verify(read: &vibe_requirements::change::HeldChangeRead<'_>) -> Result<(), vibe_requirements::change::ModelError> {
/// let preimage = read.model().delta_text.as_deref(); // None if absent
/// read.recheck()
/// # }
/// ```
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS")]
pub struct HeldChangeRead<'a> {
    held: &'a HeldChange,
    model: ChangeModel,
    delta_identity: Option<FileIdentity>,
}

// Always start at the original node capability, including when rechecking its descendants.
fn walk(project: &Project, logical: &Path) -> Option<(Pinned, Vec<FileIdentity>)> {
    let mut parent = project.root_dir().ok()?;
    let mut ancestry = Vec::new();
    for component in logical.iter() {
        parent = parent.open_child_checked(component.to_str()?).ok()??;
        ancestry.push(parent.identity().ok()?);
    }
    Some((parent, ancestry))
}

impl HeldChange {
    /// Select and pin the native manifest in one writer transaction.
    #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND")]
    pub fn pin(selected: &SelectedWorkspace, id: &str, refresh: bool) -> PinResult {
        Self::open(selected, id)?.pin_with(selected, id, refresh, || {})
    }

    pub(in crate::change) fn pin_with(
        &self,
        selected: &SelectedWorkspace,
        id: &str,
        refresh: bool,
        before_commit: impl FnOnce(),
    ) -> PinResult {
        let _guard = match self.directory.create_delta_lock() {
            Ok(guard) => guard,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                return Ok(concurrent(
                    id,
                    "delta.lock is held",
                    "retry when the other delta writer finishes",
                ));
            }
            Err(error) => return Err(error.into()),
        };
        let read = self.read_model()?;
        let model = read.model();
        let report = plan_pins(model, &read_documents(selected, model)?, refresh);
        let pins: Vec<_> = report
            .operations
            .iter()
            .filter(|row| row.after != row.before)
            .filter_map(|row| {
                Some(DeltaPin {
                    operation: &row.id,
                    base: row.after.as_deref()?,
                })
            })
            .collect();
        let mut stage = None;
        if !pins.is_empty() {
            let text = model
                .delta_text
                .as_deref()
                .ok_or_else(|| ModelError::Unavailable(DELTA_FILE.into()))?;
            let plan = plan_delta_pins(text, &model.manifest, &pins)?;
            if plan.after != plan.before {
                stage = Some(self.project.prepare_in(
                    &self.directory,
                    DELTA_FILE,
                    plan.after.as_bytes(),
                    None,
                )?);
            }
        }
        before_commit();
        if read.recheck().is_err() {
            return Ok(concurrent(
                id,
                "delta.toml changed during the operation",
                "retry the operation",
            ));
        }
        if let Some(mut stage) = stage {
            stage.commit_replace()?;
        }
        Ok(report)
    }

    /// Resolve the selected node and validate the native id before attempting a lock.
    #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS")]
    pub fn open(selected: &SelectedWorkspace, id: &str) -> Result<Self, ModelError> {
        let project = Project::open(&selected.selected_root)
            .map_err(|_| SavedChangeError::Unavailable("held selected node"))?;
        let context = read::context(&project, selected.selected.as_str(), None)?;
        let id = ChangeId::parse(id).map_err(SavedChangeError::from)?;
        let logical = context.directory(&id);
        let (directory, ancestry) = walk(&project, &logical)
            .ok_or(SavedChangeError::Unavailable("held change directory"))?;
        Ok(Self {
            project,
            context,
            logical,
            directory,
            ancestry,
        })
    }

    /// Parent capability for the writer's lock and staged files.
    #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS")]
    pub fn directory(&self) -> &Pinned {
        &self.directory
    }

    /// Read all change inputs below the lock parent; the writer must already hold its guard.
    #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS")]
    pub fn read_model(&self) -> Result<HeldChangeRead<'_>, ModelError> {
        let read = |name: &str| self.project.read_source_bytes_in(&self.directory, name);
        let bytes = read(CHANGE_MANIFEST)
            .ok()
            .flatten()
            .ok_or(SavedChangeError::Unavailable("change manifest"))?;
        let manifest = read::parse_declaration(&bytes, &self.context, &self.logical)?;
        let inputs = read::read_inputs_with(&manifest, |name| {
            read(name).map_err(|_| SavedChangeError::Unavailable("held role input"))
        })?;
        let delta = self
            .project
            .read_source_observation_in(&self.directory, DELTA_FILE)
            .map_err(|_| ModelError::Unavailable(DELTA_FILE.into()))?;
        let identity = delta.as_ref().map(|d| d.identity());
        let model = parse_model(manifest, &inputs, delta.map(|d| d.into_bytes()), |path| {
            read(path).ok().flatten()
        })?;
        Ok(HeldChangeRead {
            held: self,
            model,
            delta_identity: identity,
        })
    }
}

impl HeldChangeRead<'_> {
    /// The observed model; its original delta text is also the byte preimage.
    #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS")]
    pub fn model(&self) -> &ChangeModel {
        &self.model
    }

    /// Refuse rebinding or delta drift, including a same-byte replacement. This finite
    /// check cooperates with locked writers; it is not an atomic filesystem CAS.
    #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS")]
    pub fn recheck(&self) -> Result<(), ModelError> {
        let held = self.held;
        let (_, ancestry) =
            walk(&held.project, &held.logical).ok_or(ModelError::ConcurrentManifestEdit)?;
        if ancestry != held.ancestry || !held.project.original_ancestry_matches() {
            return Err(ModelError::ConcurrentManifestEdit);
        }
        let delta = held
            .project
            .read_source_observation_in(&held.directory, DELTA_FILE)
            .map_err(|_| ModelError::ConcurrentManifestEdit)?;
        if delta.as_ref().map(|d| d.identity()) != self.delta_identity
            || delta.as_ref().map(|d| d.bytes())
                != self.model.delta_text.as_ref().map(|text| text.as_bytes())
        {
            return Err(ModelError::ConcurrentManifestEdit);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const ID: &str = "chg-0123456789abcdef0123456789abcdef";
    const DECL: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../formats/corpora/change-manifest/e1/valid/representative.toml"
    ));
    const DELTA: &str = "schema = 1\n[[operation]]\nid = 'op-001'\nclass = 'replace'\ntarget = 'spec://org.fixture/alpha/common/SESSION#UNIT'\npayload = 'payload/op-001.xml'\n";
    const FILES: [&str; 5] = [
        CHANGE_MANIFEST,
        "intent.md",
        "acceptance.md",
        DELTA_FILE,
        "payload/op-001.xml",
    ];

    fn populate(dir: &Path, label: &str) {
        fs::create_dir_all(dir.join("payload")).unwrap();
        let payload = format!(
            "<spec xmlns=\"https://vibevm.org/spec/1\"><UNIT title=\"Unit\"><p>{label}</p></UNIT></spec>"
        );
        for (name, data) in FILES.into_iter().zip([DECL, label, label, DELTA, &payload]) {
            fs::write(dir.join(name), data).unwrap();
        }
    }

    #[test]
    #[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS")]
    fn foundation_native_pin_transaction_drift() {
        let (_root, selected, dir) = pin_fixture();
        let delta = dir.join(DELTA_FILE);
        for edit in [true, false] {
            if !edit {
                fs::remove_file(&delta).unwrap();
            }
            let report = HeldChange::open(&selected, ID)
                .unwrap()
                .pin_with(&selected, ID, false, || {
                    assert!(dir.join("delta.lock").exists());
                    fs::write(&delta, b"foreign").unwrap();
                })
                .unwrap();
            assert_drift(report);
            assert_eq!(fs::read(&delta).unwrap(), b"foreign");
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 5);
        }
    }

    #[cfg(unix)]
    #[test]
    #[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS")]
    fn foundation_native_pin_transaction_rebound() {
        let (root, selected, dir) = pin_fixture();
        let before = snapshot(&dir);
        let aside = root.path().join("aside");
        let other = root.path().join("other");
        populate(&other, "foreign");
        fs::write(other.join(DELTA_FILE), b"foreign").unwrap();
        let foreign = snapshot(&other);
        let report = HeldChange::open(&selected, ID)
            .unwrap()
            .pin_with(&selected, ID, false, || {
                fs::rename(&dir, &aside).unwrap();
                fs::rename(&other, &dir).unwrap();
            })
            .unwrap();
        assert_drift(report);
        assert_eq!(snapshot(&dir), foreign);
        assert_eq!(snapshot(&aside), before);
        for location in [&dir, &aside] {
            assert_eq!(fs::read_dir(location).unwrap().count(), 5);
        }
    }

    fn pin_fixture() -> (tempfile::TempDir, SelectedWorkspace, PathBuf) {
        let (root, selected, dir) = setup();
        populate(&dir, "original");
        fs::write(
            dir.join(DELTA_FILE),
            DELTA.replace("'replace'", "'add'")
                + "parent = 'spec://org.fixture/alpha/common/SESSION#ROOT'\n",
        )
        .unwrap();
        (root, selected, dir)
    }

    fn assert_drift(report: PinReport) {
        assert!(report.operations.is_empty());
        assert_eq!(report.diagnostics.len(), 1);
        let d = &report.diagnostics[0];
        assert_eq!(
            (d.severity, d.code, d.message.as_str()),
            (
                Severity::Error,
                CONCURRENT_MANIFEST_EDIT,
                "delta.toml changed during the operation"
            )
        );
    }

    fn snapshot(dir: &Path) -> Vec<Option<Vec<u8>>> {
        FILES
            .iter()
            .map(|name| match fs::read(dir.join(name)) {
                Ok(bytes) => Some(bytes),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => panic!("{name}: {e}"),
            })
            .collect()
    }

    fn setup() -> (tempfile::TempDir, SelectedWorkspace, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        fs::write(
            root.path().join("vibe.toml"),
            "[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n",
        )
        .unwrap();
        let dir = root
            .path()
            .join(vibe_core::layout::current_specs_root())
            .join("changes")
            .join(ID);
        fs::create_dir_all(&dir).unwrap();
        let selected = vibe_workspace::Workspace::discover_selected(root.path()).unwrap();
        (root, selected, dir)
    }

    #[test]
    #[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS")]
    fn foundation_held_change_reader_rebinding() {
        let (root, selected, a) = setup();
        let held = HeldChange::open(&selected, ID).unwrap(); // no change inputs exist yet
        populate(&a, "original");
        let b = root.path().join("other");
        populate(&b, "replacement");
        let (before_a, before_b) = (snapshot(&a), snapshot(&b));
        let aside = root.path().join("aside");
        match fs::rename(&a, &aside) {
            Ok(()) => {
                fs::rename(&b, &a).unwrap();
                let read = held.read_model().unwrap();
                assert_eq!(Some(&read.model().payload[0].bytes), before_a[4].as_ref());
                assert!(matches!(
                    read.recheck(),
                    Err(ModelError::ConcurrentManifestEdit)
                ));
                assert_eq!((snapshot(&aside), snapshot(&a)), (before_a, before_b));
            }
            Err(e)
                if cfg!(windows)
                    && (e.kind() == std::io::ErrorKind::PermissionDenied
                        || e.raw_os_error() == Some(32)) =>
            {
                // The platform pins the spelling too. Inject the other directory's identity.
                let mut held = held;
                *held.ancestry.last_mut().unwrap() = Project::open(&b)
                    .unwrap()
                    .root_dir()
                    .unwrap()
                    .identity()
                    .unwrap();
                assert!(matches!(
                    held.read_model().unwrap().recheck(),
                    Err(ModelError::ConcurrentManifestEdit)
                ));
                assert_eq!((snapshot(&a), snapshot(&b)), (before_a, before_b));
            }
            Err(e) => panic!("could not move original: {e}"),
        }
    }

    #[test]
    #[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS")]
    fn foundation_held_change_reader_delta_preimage() {
        let (root, selected, a) = setup();
        populate(&a, "original");
        let b = root.path().join("other");
        populate(&b, "other");
        let before_b = snapshot(&b);
        let held = HeldChange::open(&selected, ID).unwrap();
        let delta = a.join(DELTA_FILE);
        for (original, replacement) in [
            (Some(DELTA), Some("schema = 1\n")),
            (Some(DELTA), Some(DELTA)),
            (Some(DELTA), None),
            (None, Some("")),
        ] {
            if let Some(text) = original {
                fs::write(&delta, text).unwrap();
            }
            let read = held.read_model().unwrap();
            assert_eq!(read.model().delta_text.as_deref(), original);
            read.recheck().unwrap();
            if original == replacement {
                fs::rename(&delta, root.path().join("old-delta")).unwrap();
            }
            if let Some(text) = replacement {
                fs::write(&delta, text).unwrap();
            } else {
                fs::remove_file(&delta).unwrap();
            }
            let after_edit = snapshot(&a);
            assert!(matches!(
                read.recheck(),
                Err(ModelError::ConcurrentManifestEdit)
            ));
            assert_eq!(snapshot(&a), after_edit);
            assert_eq!(snapshot(&b), before_b);
        }
    }
}
