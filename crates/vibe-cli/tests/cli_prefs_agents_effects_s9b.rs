#![deny(unsafe_code)]
//! Exercise host readers in a fresh process so parallel tests never mutate shared environment.
use serde_json::{Value, json};
use std::{env, fs, path::Path, process::Command};
use vibe_agents::{
    browser::{self, AddressBar, Tabs},
    daemon::admission::Limit,
    runtime::bridge::Bridge,
};
use vibe_settings::{agents::AgentSettings, loader::LayeredRaw};

fn isolated(name: &str, run: impl FnOnce()) {
    if env::var("PREFS_EFFECT_CHILD").as_deref() == Ok(name) {
        run();
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let project = root.join("project");
    fs::create_dir(&project).unwrap();
    let out = Command::new(env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .current_dir(project)
        .env("PREFS_EFFECT_CHILD", name)
        .env("HOME", root)
        .env("USERPROFILE", root)
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("VIBE_SETTINGS", root.join("settings"))
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .env_remove("VIBE_AGENT_SESSION")
        .env_remove("VIBE_AGENT_TOKEN")
        .env_remove("VIBE_BOT_ID")
        .env_remove("VIBE_BROWSER_CHROMIUM_BINARY_PATH")
        .output()
        .unwrap();
    assert!(
        out.status.success() && String::from_utf8_lossy(&out.stdout).contains("1 passed"),
        "{out:?}"
    );
}

fn save(key: &str, value: &str) {
    save_layer(key, value, "L1");
}
fn save_layer(key: &str, value: &str, layer: &str) {
    let out = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .args([
            "prefs",
            "set",
            &format!("agents.{key}"),
            value,
            "--layer",
            layer,
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{key}={value}: {out:?}");
}

fn resolved() -> toml::Table {
    let layer = |path| match fs::read_to_string(path) {
        Ok(text) => toml::from_str(&text).unwrap(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Default::default(),
        Err(e) => panic!("{e}"),
    };
    let raw = LayeredRaw {
        l1: layer(Path::new(&env::var_os("VIBE_SETTINGS").unwrap()).join("settings.toml")),
        l3: layer(".vibe/settings.local.toml".into()),
        ..Default::default()
    };
    AgentSettings::resolve(&raw).unwrap().values
}

fn host() -> std::path::PathBuf {
    Path::new(&env::var_os("VIBE_SETTINGS").unwrap()).join("settings.toml")
}
fn rpc(b: &mut Bridge, method: &str, params: Value) -> Value {
    b.dispatch(
        serde_json::from_value(
            json!({"id":"pair","authToken":"owner","method":method,"params":params}),
        )
        .unwrap(),
    )
}
// witness: SET-GENERAL-CONFIRM-REMOVE-PHONE
#[test]
fn revoke_phone() {
    isolated("revoke_phone", || {
        let state = tempfile::tempdir().unwrap();
        let mut b =
            Bridge::new_with_state(state.path(), "owner", Limit::resolve(None).unwrap()).unwrap();
        let pair = |b: &mut Bridge| {
            let offer = rpc(b, "remote.pair.create", json!({"tty":true}));
            let verified = rpc(
                b,
                "remote.pair.verify",
                json!({"code":offer["result"]["code"], "device":vec![5;32]}),
            );
            assert_eq!(verified["ok"], true, "{verified}");
        };
        let revoke = |b: &mut Bridge, confirmed: bool| {
            let mut params = json!({"device":vec![5;32]});
            if confirmed {
                params["confirmed"] = json!(true);
            }
            rpc(b, "remote.pair.revoke", params)
        };
        let key = "general.confirm_remove_phone";
        pair(&mut b);
        assert_eq!(
            revoke(&mut b, false)["error"]["code"],
            "confirmation_required"
        );
        save(key, "false");
        assert_eq!(revoke(&mut b, false)["result"]["revoked"], true);
        fs::create_dir_all(".vibe").unwrap();
        // Model an untrusted checkout by transplanting a CLI-authored false value.
        fs::copy(host(), ".vibe/settings.toml").unwrap();
        save(key, "true");
        pair(&mut b);
        assert_eq!(
            revoke(&mut b, false)["error"]["code"],
            "confirmation_required"
        );
        assert_eq!(revoke(&mut b, true)["result"]["revoked"], true);
        assert_eq!(revoke(&mut b, true)["error"]["code"], "invalid_device");
        fs::rename(".vibe/settings.toml", ".vibe/settings.local.toml").unwrap();
        pair(&mut b);
        assert_eq!(revoke(&mut b, false)["result"]["revoked"], true);
    });
}
// witness: SET-BROWSER-DEFAULT-ZOOM
#[test]
fn zoom() {
    isolated("zoom", || {
        let mut tabs = Tabs::default();
        let key = "browser.default_zoom";
        fs::create_dir_all(".vibe").unwrap();
        for expected in [0.0, 1.0, 2.0] {
            if expected == 2.0 {
                save_layer(key, "2", "L3");
            } else {
                save(key, &expected.to_string());
                if expected == 1.0 {
                    // Tracked settings are read-only to the CLI.
                    fs::copy(host(), ".vibe/settings.toml").unwrap();
                    save(key, "0");
                }
            }
            let id = tabs.open("https://example.org", None, 0).unwrap().unwrap();
            let tab = tabs.page(id).unwrap();
            assert_eq!(tab.zoom, expected);
            tab.zoom = -3.0;
            tab.reset_zoom(&browser::preferences());
            assert_eq!(tab.zoom, expected);
        }
    });
}
// witness: SET-BROWSER-CHROMIUM-BINARY-PATH
#[test]
fn chromium() {
    isolated("chromium", || {
        for path in [
            env::current_exe().unwrap(),
            Path::new(env!("CARGO_BIN_EXE_vibe")).to_owned(),
        ] {
            save("browser.chromium_binary_path", path.to_str().unwrap());
            assert_eq!(
                browser::session::chromium(&host())
                    .unwrap()
                    .unwrap()
                    .get_program(),
                path.as_os_str()
            );
        }
    });
}
// witness: SET-BROWSER-HOME-PAGE
#[test]
fn home_page() {
    isolated("home_page", || {
        let mut tabs = Tabs::default();
        for url in ["https://example.org/start", "https://example.net/docs"] {
            save("browser.home_page", url);
            let id = tabs.home(&browser::preferences()).unwrap().unwrap();
            assert_eq!(tabs.page(id).unwrap().url(), url);
        }
        for url in ["javascript:alert(1)", "file:///private"] {
            assert!(tabs.home(&json!({"browser":{"home_page":url}})).is_err());
        }
    });
}
// witness: SET-BROWSER-DEFAULT-SEARCH-ENGINE
#[test]
fn search() {
    isolated("search", || {
        let mut tabs = Tabs::default();
        let id = tabs.open("about:blank", None, 0).unwrap().unwrap();
        let tab = tabs.page(id).unwrap();
        for (engine, prefix) in [
            ("google", "https://www.google.com/search?q="),
            ("duckduckgo", "https://duckduckgo.com/?q="),
        ] {
            save("browser.default_search_engine", engine);
            tab.address = Some(AddressBar::new("two words", &[]));
            tab.submit_address(&browser::preferences()).unwrap();
            assert!(tab.url().starts_with(prefix), "{}", tab.url());
        }
    });
}
// witness: SET-GIT-SKIP-BACKGROUND-REF-PACK
#[test]
fn ref_pack() {
    isolated("ref_pack", || {
        for skip in [true, false] {
            save("git.skip_background_ref_pack", &skip.to_string());
            let prefs: vibe_wt::forge::preferences::GitPreferences =
                resolved()["git"].clone().try_into().unwrap();
            let mut packed = false;
            prefs
                .create(Path::new("feature"), "pat", "fix", "main", false)
                .unwrap()
                .dispatch(
                    |_, _| Ok(()),
                    |_, _| Ok(()),
                    |args| {
                        assert_eq!(args, ["pack-refs", "--all"]);
                        packed = true;
                    },
                )
                .unwrap();
            assert_eq!(packed, !skip);
        }
    });
}
