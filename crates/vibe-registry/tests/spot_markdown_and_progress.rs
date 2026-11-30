//! Compatibility and boundaries of the package caption seen by Telegram.
use vibe_registry::spot::{markdown::*, publish::package_caption};
#[test]
fn package_captions_preserve_coordinates_or_rendered_markdown() {
    let header = "org.example/tool@1.0.0";
    assert_eq!(package_caption(header, None, None).unwrap().0, header);
    assert_eq!(
        package_caption(header, Some("release"), None).unwrap().0,
        format!("{header} — release")
    );
    assert_eq!(
        package_caption(header, Some("release"), Some(&[]))
            .unwrap()
            .0,
        "release"
    );
    let s = "🔥".repeat(512);
    assert!(validate_caption(&s).is_ok());
    assert_eq!(package_caption(header, Some(&s), Some(&[])).unwrap().0, s);
    assert!(package_caption(header, Some(&(s.clone() + "x")), Some(&[])).is_err());
    assert!(package_caption(header, Some(&s), None).is_err());
}
