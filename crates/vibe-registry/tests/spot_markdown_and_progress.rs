//! Compatibility and boundaries of the package caption seen by Telegram.
use vibe_registry::spot::{markdown::*, publish::package_caption};
#[test]
fn legacy_and_rich_prefixes_remain_distinct() {
    let header = "spot:package org.example/tool@1.0.0";
    assert_eq!(
        package_caption(header, Some("release"), None).unwrap().0,
        format!("{header} — release")
    );
    assert_eq!(
        package_caption(header, Some("release"), Some(&[]))
            .unwrap()
            .0,
        format!("{header}\n\nrelease")
    );
    let s = "🔥".repeat(512);
    assert!(validate_caption(&s).is_ok());
    assert!(package_caption(header, Some(&s), Some(&[])).is_err());
}
