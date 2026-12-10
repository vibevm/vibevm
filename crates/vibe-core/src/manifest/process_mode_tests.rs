specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES");
use super::*;

#[test]
fn process_mode_roundtrip_and_validation() {
    for (spelling, mode) in [
        ("vibesdd", ProcessMode::VibeSdd),
        ("classic", ProcessMode::Classic),
        ("openspec", ProcessMode::OpenSpec),
        ("speckit", ProcessMode::SpecKit),
    ] {
        let m = Manifest::parse_str(&format!(
            "[project]\nname='demo'\nversion='1.0.0'\nprocess_mode='{spelling}'\nprocess='custom'\n"
        ))
        .unwrap();
        assert_eq!(m.project.as_ref().unwrap().process_mode, Some(mode));
        assert_eq!(
            m.project.as_ref().unwrap().process.as_deref(),
            Some("custom")
        );
        let text = toml::to_string(&m).unwrap();
        assert_eq!(
            Manifest::parse_str(&text)
                .unwrap()
                .project
                .unwrap()
                .process_mode,
            Some(mode)
        );
    }
    let mut m = Manifest::new_project("demo", "1.0.0");
    assert!(!toml::to_string(&m).unwrap().contains("process_mode"));
    let row: SourceDescriptor = serde_json::from_value(serde_json::json!({"directory":"openspec", "media":"text/markdown", "interpretation":"dialect", "role":"spec", "loading":"scan", "dialect":"openspec", "edition":"2.2", "mount":"openspec"})).unwrap();
    m.project.as_mut().unwrap().sources = Some(vec![row]);
    m.project.as_mut().unwrap().process_mode = Some(ProcessMode::SpecKit);
    assert!(
        m.validate()
            .unwrap_err()
            .to_string()
            .contains("contradicts")
    );
    m.project.as_mut().unwrap().process_mode = Some(ProcessMode::OpenSpec);
    m.validate().unwrap();
}
