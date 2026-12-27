#![deny(unsafe_code)]
use super::*;
use std::{collections::BTreeSet, process::Command};

// Exercise the compiled registry, not the source spelling of ROWS. Python's
// standard library supplies XML and JSON parsers without runtime dependencies.
#[test]
fn live_register() {
    let mut ids = BTreeSet::new();
    let mut keys = BTreeSet::new();
    let mut rows = Vec::new();
    for d in REGISTER.iter() {
        assert!(
            ids.insert(d.id) && keys.insert(&d.key),
            "{} {}",
            d.id,
            d.key
        );
        assert_ne!(d.label_en.trim(), d.label_ru.trim(), "{}", d.id);
        for label in [&d.label_en, &d.label_ru] {
            assert!(
                !label.trim().is_empty()
                    && label != d.id
                    && !matches!(
                        label.to_lowercase().as_str(),
                        "todo" | "tbd" | "placeholder" | "?"
                    ),
                "{}",
                d.id
            );
        }
        let mut row = toml::Table::new();
        row.insert("id".into(), d.id.into());
        if let Some(domain) = d.domain {
            row.insert("value_type".into(), domain.value_type.into());
            row.insert("values_json".into(), domain.values_json.into());
            row.insert("default_json".into(), domain.default_json.into());
            row.insert("scope".into(), domain.scope.into());
            if let Some(classes) = domain.code_bearing {
                row.insert("code_bearing".into(), classes.into());
            }
            row.insert("person_only".into(), domain.person_only.into());
            row.insert("rebindable".into(), domain.rebindable.into());
            row.insert(
                "where_edited".into(),
                Value::Array(domain.editors.iter().map(|&s| s.into()).collect()),
            );
        }
        row.insert("key".into(), d.key.clone().into());
        row.insert("class".into(), format!("{:?}", d.class).into());
        row.insert("access".into(), format!("{:?}", d.access).into());
        row.insert("rule".into(), format!("{:?}", d.rule).into());
        row.insert("label_en".into(), d.label_en.clone().into());
        row.insert("label_ru".into(), d.label_ru.clone().into());
        let kind = match d.rule {
            Decimal(..) | Contrast => "float",
            _ => d.kind().label(),
        };
        row.insert("type".into(), kind.into());
        for platform in [
            Platform::Linux,
            Platform::Mac,
            Platform::Windows,
            Platform::Other,
        ] {
            row.insert(format!("visible_{platform:?}"), d.visible(platform).into());
            if let Some(value) = d.default_for(platform) {
                assert!(d.rule.valid(&value), "{} {value}", d.id);
                row.insert(format!("default_{platform:?}"), value);
            }
        }
        match d.rule {
            Stepped(a, b, _, _) | Number(a, b, _) | OptionalNumber(a, b) => {
                assert!(
                    a <= b && d.rule.valid(&a.into()) && d.rule.valid(&b.into()),
                    "{}",
                    d.id
                );
                for n in [a.checked_sub(1), b.checked_add(1)].into_iter().flatten() {
                    assert!(!d.rule.valid(&n.into()), "{}", d.id);
                }
                let step = match d.rule {
                    Stepped(_, _, step, _) => step,
                    _ => 1,
                };
                row.insert("step".into(), step.into());
                row.insert("min".into(), a.into());
                row.insert("max".into(), b.into());
            }
            Choice(c) | OptionalChoice(c) => {
                assert!(!c.is_empty() && c.iter().collect::<BTreeSet<_>>().len() == c.len());
                assert!(
                    c.iter().all(|&s| d.rule.valid(&s.into()))
                        && !d.rule.valid(&"__invalid__".into())
                );
                row.insert(
                    "choices".into(),
                    Value::Array(c.iter().map(|&x| x.into()).collect()),
                );
            }
            Contrast => {
                // 1 disables contrast; the custom slider starts at 1.1.
                assert!(d.rule.valid(&1.into()));
                assert!(!d.rule.valid(&1.05.into()));
                for (k, n) in [("min", 1.1), ("max", 21.0), ("step", 0.1)] {
                    assert!(d.rule.valid(&n.into()) || k == "step");
                    row.insert(k.into(), n.into());
                }
            }
            CacheTtl => {
                row.insert(
                    "choices".into(),
                    Value::Array(vec![300000.into(), 3600000.into()]),
                );
            }
            Decimal(a, b, step, _) => {
                for (k, n) in [("min", a), ("max", b), ("step", step)] {
                    row.insert(k.into(), (n as f64 / 100.).into());
                }
            }
            _ => {}
        }
        rows.push(Value::Table(row));
    }
    assert_eq!(inventory().count(), 834);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("compiled.toml");
    let data = toml::Table::from_iter([("rows".into(), Value::Array(rows))]);
    std::fs::write(&path, toml::to_string(&data).unwrap()).unwrap();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let result = Command::new(if cfg!(windows) { "python" } else { "python3" })
        .arg("-I")
        .arg(root.join("tests/live_register.py"))
        .arg(path)
        .arg(root.join("../../vibevm/vibespecs/modules"))
        .output()
        .expect("Python 3.11+ for live XML/JSON contract tests");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn boundaries_and_fallbacks() {
    use crate::{agents::AgentSettings, loader::LayeredRaw, portable};
    for n in [0, 1, 4096, 4097] {
        let v = Value::Integer(n);
        let expected = (1..=4096).contains(&n);
        assert_eq!(portable::valid("terminalLimit", &v), expected);
        assert_eq!(
            descriptor("agents.terminalLimit").unwrap().rule.valid(&v),
            expected
        );
    }
    for (ms, expected) in [(-1, 180000), (200000, 200000), (1800001, 1800000)] {
        let mut raw = LayeredRaw::new();
        raw.l1 = toml::from_str(&format!(
            r#"
 vibe.ui.language="ru"
 [agents]
 keepAwake="while-working"
 list_group_by="unknown"
 hook_consent={{example="granted"}}
 git.worktree_create_timeout={ms}
 workspaces.inline_agent_detail="unknown"
 workspaces.project_order_by="unknown"
 workspaces.card_properties=["branch","unread","status","ci"]
 "#
        ))
        .unwrap();
        let settings = AgentSettings::resolve_checked(&raw).unwrap();
        assert_eq!(settings.preferences.language, "ru");
        assert_eq!(settings.preferences.keep_awake, "auto");
        assert_eq!(settings.values["list_group_by"].as_str(), Some("status"));
        assert_eq!(
            settings.values["git"]["worktree_create_timeout"].as_integer(),
            Some(expected)
        );
        assert_eq!(
            settings.values["workspaces"]["inline_agent_detail"].as_str(),
            Some("compact")
        );
        assert_eq!(
            settings.values["workspaces"]["project_order_by"].as_str(),
            Some("manual")
        );
        assert_eq!(
            settings.preferences.workspaces.card_properties,
            ["status", "unread", "ci", "branch"]
        );
    }
    let mut raw = LayeredRaw::new();
    raw.l1 =
        toml::from_str(r#"agents.workspaces.card_properties=["branch","future","ci","branch"]"#)
            .unwrap();
    let settings = AgentSettings::resolve_checked(&raw).unwrap();
    assert_eq!(
        settings.preferences.workspaces.card_properties,
        ["status", "unread", "ci", "branch"]
    );
    for bad in [
        "workspaces.card_properties=false",
        "workspaces.card_properties=[1]",
        "hook_consent={test='ask'}",
        "hosts.forge_repos.sign_in=true",
        "session_history.retention_days=0",
        "session_history.retention_days=3651",
    ] {
        let mut raw = LayeredRaw::new();
        raw.l1 = toml::from_str(&format!("agents.{bad}")).unwrap();
        assert!(AgentSettings::resolve_checked(&raw).is_err(), "{bad}");
    }
}
