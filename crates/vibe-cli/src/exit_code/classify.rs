#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#output-format");

use serde_json::Value;
use vibe_install::Error as Install;
use vibe_lifecycle::LifecycleLeaseError;
use vibe_registry::RegistryError;
use vibe_resolver::{DepProviderError, SolveError};
use vibe_workspace::WorkspaceError;

use super::InstallError;

#[allow(dead_code)]
pub(crate) struct CliCode {
    pub(crate) code: &'static str,
    pub(crate) exit: u8,
    pub(crate) refusal: bool,
    pub(crate) meaning: &'static str,
}

macro_rules! catalog {
    ($($name:ident: ($code:literal, $exit:ident, $refusal:literal, $meaning:literal)),+ $(,)?) => {
        $(const $name: CliCode = CliCode { code: $code, exit: super::$exit, refusal: $refusal, meaning: $meaning };)+
        #[allow(dead_code)]
        pub(crate) const CLI_CODES: &[CliCode] = &[$($name),+];
    };
}

catalog! {
    USAGE: ("usage", USAGE, true, "the command line does not parse"),
    CONSENT_REQUIRED: ("consent_required", USAGE, true, "a remap question needs the user's answer and nobody can be asked"),
    REMAP_PACKAGE_MISSING: ("remap_package_missing", USAGE, true, "a named remap package is not installed in this home"),
    REMAP_UNREACHABLE: ("remap_unreachable", USAGE, true, "a declared artifact has no reachable source under the remap policy"),
    LOCKED_REMAP_SOURCE: ("locked_remap_source", USAGE, true, "the lock names a remap source this run cannot use"),
    MALFORMED_REDIRECT_BLOCK: ("malformed_redirect_block", PACKAGE_CONFLICT, false, "an instruction file's managed <vibevm> block is malformed"),
    KIND_MISMATCH: ("kind_mismatch", TYPE_MISMATCH, true, "a pkgref's kind disagrees with the package's declared kind"),
    USER_DECLINED: ("user_declined", USER_DECLINED, true, "the user declined the plan"),
    AMBIGUOUS_PACKAGE: ("ambiguous_package", AMBIGUOUS_PACKAGE, true, "a short name matches packages in two or more groups"),
    FOREIGN_CONSENT_REQUIRED: ("foreign_consent_required", CONSENT_REQUIRED, true, "modifying another program's files requires explicit consent"),
    SCRIPT_TRUST_REQUIRED: ("trust_required", TRUST_REQUIRED, true, "executing a repository script requires exact-text trust"),
    PROJECT_BUSY: ("project_busy", GENERAL, true, "another mutating command holds the project's lifecycle lease"),
    OFFLINE_UNAVAILABLE: ("offline_unavailable", GENERAL, true, "an offline run's local sources do not hold the package"),
    UNCLASSIFIED: ("unclassified", GENERAL, false, "vibe has not classified this failure"),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Classified {
    pub(crate) code: &'static str,
    pub(crate) exit: u8,
    pub(crate) refusal: bool,
    pub(crate) remedy: Option<Value>,
}

impl From<&CliCode> for Classified {
    fn from(row: &CliCode) -> Self {
        Self {
            code: row.code,
            exit: row.exit,
            refusal: row.refusal,
            remedy: None,
        }
    }
}

pub(super) fn install_code(err: &InstallError) -> &'static CliCode {
    match err {
        InstallError::UserDeclined => &USER_DECLINED,
        InstallError::AmbiguousPackage { .. } => &AMBIGUOUS_PACKAGE,
    }
}

pub(crate) fn classify(err: &anyhow::Error) -> Classified {
    if err.is::<super::GitIndexLocked>() {
        return Classified {
            code: "git-index-locked",
            exit: super::GIT_INDEX_LOCKED,
            refusal: true,
            remedy: None,
        };
    }
    if let Some(dl) = err.downcast_ref::<crate::commands::dl::DlError>() {
        let exit = dl.exit_code();
        return Classified {
            code: dl.code,
            exit,
            refusal: exit == super::USAGE,
            remedy: None,
        };
    }
    if let Some(install_err) = err.downcast_ref::<InstallError>() {
        let row = install_code(install_err);
        return Classified {
            remedy: install_err.remedy(),
            ..row.into()
        };
    }
    if super::is_cancelled(err) {
        return Classified {
            exit: super::CANCELLED,
            ..(&UNCLASSIFIED).into()
        };
    }
    for cause in err.chain() {
        if cause.is::<vibe_core::manifest::LockedRemapSourceError>() {
            return (&LOCKED_REMAP_SOURCE).into();
        }
        if let Some(consent) = cause.downcast_ref::<super::ForeignConsentRequired>() {
            return Classified {
                remedy: Some(serde_json::json!({
                    "plan_hash": consent.plan_hash,
                    "apply_hint": consent.apply_hint,
                })),
                ..(&FOREIGN_CONSENT_REQUIRED).into()
            };
        }
        if let Some(trust) = cause.downcast_ref::<super::ScriptTrustRequired>() {
            return Classified {
                remedy: Some(serde_json::json!({
                    "script_hash": trust.script_hash,
                    "apply_hint": trust.apply_hint,
                })),
                ..(&SCRIPT_TRUST_REQUIRED).into()
            };
        }
        if let Some(consent) = cause.downcast_ref::<crate::commands::remap::ConsentRequired>() {
            return Classified {
                remedy: Some(serde_json::json!({"args": consent.remedy_args})),
                ..(&CONSENT_REQUIRED).into()
            };
        }
        if cause.is::<crate::commands::remap::RemapPackageMissing>() {
            return (&REMAP_PACKAGE_MISSING).into();
        }
        if cause.is::<crate::commands::remap::RemapUnreachable>() {
            return (&REMAP_UNREACHABLE).into();
        }
    }
    if let Some(app_err) = crate::output::app_error(err) {
        let class = app_err.class();
        let code = app_err.code();
        return Classified {
            code,
            exit: super::app_exit_code(class),
            refusal: class == vibe_app::ErrorClass::Refusal,
            remedy: (code == "license_required")
                .then(|| serde_json::json!({"args": ["--accept-license"]})),
        };
    }
    // Transparent wrappers may forward source() past the inner error.
    for cause in err.chain() {
        if matches!(
            cause.downcast_ref(),
            Some(WorkspaceError::MalformedRedirectBlock { .. })
        ) || matches!(
            cause.downcast_ref(),
            Some(Install::Workspace(
                WorkspaceError::MalformedRedirectBlock { .. }
            ))
        ) {
            return (&MALFORMED_REDIRECT_BLOCK).into();
        }
        if matches!(cause.downcast_ref(), Some(SolveError::KindMismatch { .. }))
            || matches!(
                cause.downcast_ref(),
                Some(Install::Solve(SolveError::KindMismatch { .. }))
            )
        {
            return (&KIND_MISMATCH).into();
        }
    }
    for cause in err.chain() {
        if matches!(cause.downcast_ref(), Some(LifecycleLeaseError::Busy { .. }))
            || matches!(
                cause.downcast_ref(),
                Some(Install::Lease(LifecycleLeaseError::Busy { .. }))
            )
        {
            return (&PROJECT_BUSY).into();
        }
    }
    for cause in err.chain() {
        if matches!(
            cause.downcast_ref(),
            Some(RegistryError::OfflinePackageUnavailable { .. })
        ) || matches!(
            cause.downcast_ref(),
            Some(DepProviderError::OfflineUnavailable { .. })
        ) || matches!(
            cause.downcast_ref(),
            Some(SolveError::Provider(
                DepProviderError::OfflineUnavailable { .. }
            ))
        ) || matches!(
            cause.downcast_ref(),
            Some(
                Install::Solve(SolveError::Provider(
                    DepProviderError::OfflineUnavailable { .. }
                )) | Install::Registry(RegistryError::OfflinePackageUnavailable { .. })
            )
        ) {
            return (&OFFLINE_UNAVAILABLE).into();
        }
    }
    (&UNCLASSIFIED).into()
}

pub(crate) fn stamp(payload: &mut Value, err: &anyhow::Error) {
    if let Some(object) = payload.as_object_mut() {
        let failure = classify(err);
        if failure.exit == super::GIT_INDEX_LOCKED {
            object.insert(
                "error".into(),
                serde_json::json!({
                    "code": failure.code,
                    "message": format!("{err:#}"),
                }),
            );
        }
        object
            .entry("code")
            .or_insert_with(|| Value::from(failure.code));
        object.insert("refusal".into(), Value::Bool(failure.refusal));
        if let Some(remedy) = failure.remedy {
            if let Some(map) = remedy.as_object() {
                for key in ["plan_hash", "script_hash", "apply_hint"] {
                    if let Some(val) = map.get(key) {
                        object.entry(key).or_insert_with(|| val.clone());
                    }
                }
            }
            object.entry("remedy").or_insert(remedy);
        }
    }
}

#[cfg(test)]
mod tests;
