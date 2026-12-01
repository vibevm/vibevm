use std::collections::BTreeSet;
use std::path::PathBuf;

use super::{CLI_CODES, classify};
use crate::exit_code::{GENERAL, USAGE};
use vibe_lifecycle::LifecycleLeaseError;

#[test]
fn failure_code_of_a_busy_lease_is_project_busy() {
    let busy = || LifecycleLeaseError::Busy {
        root: PathBuf::from("/p"),
        holder: None,
    };
    for err in [
        anyhow::Error::from(busy()),
        anyhow::Error::from(vibe_install::Error::Lease(busy())),
    ] {
        let c = classify(&err);
        assert_eq!(
            (c.code, c.exit, c.refusal, c.remedy),
            ("project_busy", GENERAL, true, None)
        );
    }
}

#[test]
fn failure_code_of_an_offline_miss_is_offline_unavailable() {
    let miss = vibe_resolver::DepProviderError::OfflineUnavailable {
        group: vibe_core::Group::parse("org.vibevm").unwrap(),
        name: "wal".into(),
        message: "m".into(),
    };
    let err = vibe_install::Error::Solve(vibe_resolver::SolveError::Provider(miss));
    let c = classify(&err.into());
    assert_eq!(
        (c.code, c.exit, c.refusal, c.remedy),
        ("offline_unavailable", GENERAL, true, None)
    );
}

#[test]
fn failure_code_of_an_untyped_error_is_unclassified() {
    let c = classify(&anyhow::anyhow!("whoops"));
    assert_eq!(
        (c.code, c.exit, c.refusal),
        ("unclassified", GENERAL, false)
    );
}

#[test]
fn failure_code_of_an_app_error_follows_its_class() {
    let locked = vibe_app::AppError::from(vibe_app::StateError::Locked {
        path: "lock".into(),
    });
    let c = classify(&locked.into());
    assert_eq!((c.code, c.exit, c.refusal), ("locked", USAGE, true));
    let err = anyhow::Error::from(vibe_app::AppError::Hook {
        hook: "pre_install",
        key: "k".into(),
        reason: "r".into(),
    })
    .context("installing");
    let c = classify(&err);
    assert_eq!((c.exit, c.refusal), (GENERAL, false));
}

#[test]
fn failure_code_catalog_rows_are_unique_snake_case() {
    let codes: BTreeSet<_> = CLI_CODES.iter().map(|row| row.code).collect();
    assert_eq!(CLI_CODES.len(), codes.len());
    assert_eq!(
        codes,
        BTreeSet::from([
            "usage",
            "consent_required",
            "remap_package_missing",
            "remap_unreachable",
            "locked_remap_source",
            "malformed_redirect_block",
            "kind_mismatch",
            "user_declined",
            "ambiguous_package",
            "project_busy",
            "offline_unavailable",
            "unclassified"
        ])
    );
    for code in codes {
        assert!(code.starts_with(|c: char| c.is_ascii_lowercase()));
        assert!(
            code.bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        );
    }
}
