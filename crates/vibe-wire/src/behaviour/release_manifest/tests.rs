use super::*;

#[test]
fn vibemux_component() {
    use DistributionComponentName::*;
    assert_eq!(Vibemux.as_str(), "vibemux");
    assert_eq!(serde_json::to_value(Vibemux).unwrap(), "vibemux");
    let mut components = [Vibe, VibeIndex, VibeAppProxy, Vwt, Jsonslug, Vibemux]
        .into_iter()
        .map(|name| DistributionComponent {
            path: name.as_str().into(),
            name,
            size: 1,
            digest: format!("sha256:{}", "a".repeat(64)),
        })
        .collect::<Vec<_>>();
    let target = "x86_64-unknown-linux-gnu";
    validate_components(target, &components).unwrap();
    components.retain(|c| c.name != Jsonslug);
    assert!(matches!(
        validate_components(target, &components),
        Err(ReleaseManifestError::Components { .. })
    ));
}
