#![deny(unsafe_code)]
use std::{collections::BTreeSet, fs};
use toml::Value;
use vibe_settings::{
    agents::{self, AgentSettings, Problem, Writer, save_setting},
    loader::{Layer, LayeredRaw, load_layer},
    portable,
    schema::{Schema, register::*},
};
#[test]
fn inventory_and_schema() {
    let mut keys = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let mut schema = Schema::new();
    agents::register(&mut schema).unwrap();
    portable::register(&mut schema).unwrap();
    for row in REGISTER.iter() {
        assert!(keys.insert(&row.key), "{}", row.key);
        assert!(ids.insert(row.id), "{}", row.id);
        assert!(!row.label_en.is_empty() && row.label_ru.chars().any(|c| ('А'..='я').contains(&c)));
        assert!(!row.description_en.is_empty() && !row.description_ru.is_empty());
        assert!(!row.key.contains("detect_plain_links"));
        assert_eq!(
            row.access == Access::External,
            row.access.layers().is_empty()
        );
        if row.access != Access::External {
            assert!(schema.contains(&row.key), "{}", row.key);
        }
        if !matches!(row.class, Class::Mvp | Class::VibevmWide | Class::Native) {
            assert_eq!(row.access, Access::External);
            assert!(!row.visible(Platform::Linux))
        }
    }
    assert_eq!(
        inventory().filter(|d| d.id.starts_with("SET-")).count(),
        657
    );
    assert_eq!(
        inventory().filter(|d| d.id.starts_with("KEY-")).count(),
        177
    );
    assert_eq!(
        inventory()
            .filter(|d| matches!(d.class, Class::Mvp | Class::VibevmWide))
            .count(),
        488
    );
}
#[test]
fn every_writable_row_roundtrips() {
    let d = tempfile::tempdir().unwrap();
    for row in REGISTER.iter() {
        let path = d.path().join(row.id);
        let Some(&layer) = row.access.layers().first() else {
            assert!(
                save_setting(
                    &path,
                    Layer::L1,
                    Writer::InteractiveTui,
                    &row.key,
                    false.into()
                )
                .is_err()
            );
            assert!(!path.exists());
            continue;
        };
        let sample = row
            .default_for(Platform::current())
            .unwrap_or_else(|| match row.rule {
                Rule::OptionalChoice(c) => c[0].into(),
                Rule::OptionalNumber(min, _) => min.into(),
                Rule::Chord => false.into(),
                Rule::CleanupOverride => "off".into(),
                _ => panic!("{}", row.key),
            });
        assert!(row.rule.valid(&sample), "{}", row.key);
        save_setting(
            &path,
            layer,
            Writer::InteractiveTui,
            &row.key,
            sample.clone(),
        )
        .unwrap_or_else(|e| panic!("{}: {e}", row.key));
        let mut raw = LayeredRaw::new();
        let table = load_layer(&path).unwrap();
        if layer == Layer::L1 {
            raw.l1 = table
        } else {
            raw.l3 = table
        }
        let resolved = AgentSettings::resolve_checked(&raw).unwrap();
        let actual = row
            .relative()
            .split('.')
            .fold(&Value::Table(resolved.values), |v, k| &v[k])
            .clone();
        assert_eq!(actual, sample, "{}", row.key);
    }
}
#[test]
fn platform_defaults() {
    for p in [Platform::Linux, Platform::Mac, Platform::Windows] {
        let s = AgentSettings::resolve_for(&LayeredRaw::new(), p)
            .unwrap()
            .preferences;
        assert_eq!(s.middle_click_paste, p == Platform::Linux);
        assert_eq!(s.right_click_paste, p == Platform::Windows);
        assert_eq!(
            descriptor("agents.hosts.ssh_connection_reuse")
                .unwrap()
                .visible(p),
            p != Platform::Windows
        );
        assert_eq!(
            descriptor("agents.terminal.windows_shell")
                .unwrap()
                .visible(p),
            p == Platform::Windows
        );
        assert!(!s.bell && !s.attention.bell);
        assert_eq!(s.keep_awake, "off");
        assert_eq!(s.word_separators, " ,:;()[]{}");
        assert_eq!(
            s.workspaces.card_properties,
            CARD_ORDER
                .iter()
                .copied()
                .filter(|s| !matches!(*s, "ci" | "branch"))
                .collect::<Vec<_>>()
        );
        assert_eq!(s.attention.snooze_minutes, 15);
        assert!(!s.orchestration.coordinator_approvals);
        assert_eq!(s.orchestration.worker_nesting_limit, 4);
        assert!(
            s.attention.notifies("ask")
                && s.attention.notifies("error")
                && s.attention.notifies("done")
        );
        assert!(!s.attention.notifies("ci"));
    }
    for (k, v) in portable::defaults() {
        assert_eq!(
            descriptor(&format!("agents.{k}"))
                .unwrap()
                .default_for(Platform::current()),
            Some(v),
            "{k}"
        )
    }
}
#[test]
fn layering_and_rules() {
    let mut raw = LayeredRaw::new();
    raw.l1=toml::from_str("agents.terminalLimit=16\nagents.attention.rules=[{agent='x',call='never'}]\nagents.attention.quiet_hours='22:00-08:00'").unwrap();
    raw.l2=toml::from_str("agents.terminalLimit=48\nagents.attention.notify=['ci','pr']\nagents.attention.rules=[{agent='y',priority='low'}]").unwrap();
    assert_eq!(
        AgentSettings::resolve(&raw)
            .unwrap()
            .preferences
            .terminal_limit,
        48
    );
    raw.l3=toml::from_str("agents.terminalLimit=1024\nagents.keepAwake='while-working'\nagents.attention.rules=[{agent='z',priority='high'}]").unwrap();
    let s = AgentSettings::resolve(&raw).unwrap().preferences;
    assert_eq!(s.terminal_limit, 1024);
    assert_eq!(s.attention.quiet_hours, "22:00-08:00");
    assert!(s.attention.notifies("pr") && s.attention.notifies("ci"));
    assert_eq!(
        s.attention
            .rules
            .iter()
            .map(|t| t["agent"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["z", "y", "x"]
    );
}
#[test]
fn fail_closed() {
    for setting in [
        "terminalLimit=0",
        "terminalLimit=4097",
        "keepAwake='sometimes'",
        "editor.auto_save_delay=249",
        "attention.digest_minutes=1",
        "attention.quiet_hours='24:00-25:00'",
        "attention.notify=['bogus']",
        "cleanup.merged=true",
        "orchestration.worker_cap=-2",
        "links.unc_hosts=['../bad']",
        "workspaces.card_properties=['bad']",
        "automations.concurrency_limit=0",
        "accounts.antigravity_auth_method={method='oauth-enterprise'}",
    ] {
        let mut raw = LayeredRaw::new();
        raw.l1 = toml::from_str(&format!("agents.{setting}")).unwrap();
        assert!(AgentSettings::resolve_checked(&raw).is_err(), "{setting}");
    }
    for setting in [
        "osc52_policy='allow'",
        "permission_default='allow'",
        "orchestration.coordinator_approvals=true",
        "accounts.deepseek_api_key='private'",
        "unknown.nested.token='private'",
        "browser.computer_use=true",
        "links.unc_hosts=['server']",
        "shell_args=['-c']",
        "session_history.search_enabled=true",
        "workspace_trust='trusted'",
        "hook_consent='allow'",
    ] {
        let mut raw = LayeredRaw::new();
        raw.l2 = toml::from_str(&format!("agents.{setting}")).unwrap();
        let e = AgentSettings::resolve_checked(&raw).unwrap_err();
        assert_eq!(e.problem, Problem::ForbiddenLayer);
        assert_eq!(e.layer, Layer::L2);
        assert!(!e.to_string().contains("private"));
    }
}
#[test]
fn atomic_leaf_writes() {
    let d = tempfile::tempdir().unwrap();
    for layer in [Layer::L1, Layer::L3] {
        let path = d.path().join(if layer == Layer::L1 {
            "settings.toml"
        } else {
            "settings.local.toml"
        });
        let src = "\u{feff}# preferences\r\n[agents.attention]\r\n  enabled = true # channel\r\nunknown = 3";
        fs::write(&path, src).unwrap();
        for (writer, key, value) in [
            (
                Writer::Web,
                "agents.orchestration.coordinator_approvals",
                true.into(),
            ),
            (Writer::InteractiveTui, "agents.terminalLimit", 0.into()),
            (Writer::Script, "agents.unknown", true.into()),
        ] {
            assert!(save_setting(&path, layer, writer, key, value).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), src);
        }
        save_setting(
            &path,
            layer,
            Writer::InteractiveTui,
            "agents.attention.enabled",
            false.into(),
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            src.replace("true", "false")
        );
    }
}

#[test]
fn portable_fragments_keep_private_neighbors() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let source =
        "[agents.links]\nload_preview=true # keep\nclick_mode='open'\nunc_hosts=['private']\n";
    fs::write(&path, source).unwrap();
    let mut file =
        portable::LayerFile::open_at(path.clone(), dir.path().join("queue"), Layer::L1).unwrap();
    assert!(
        file.status()
            .ignored_keys
            .contains(&"links.unc_hosts".to_owned())
    );
    file.set(
        "links",
        Value::Table(toml::from_str("load_preview=false").unwrap()),
    )
    .unwrap();
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        source.replace("true", "false")
    );
    assert_eq!(
        portable::LayerFile::resolve(&[&file])["links"]["click_mode"].as_str(),
        Some("open")
    );
    assert!(
        file.set("osc52_allow_providers", Value::Array(vec![]))
            .is_err()
    );
}
