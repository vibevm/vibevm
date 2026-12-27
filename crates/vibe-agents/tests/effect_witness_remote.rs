#![deny(unsafe_code)]
use serde_json::Value;
use vibe_agents::remote::{
    Caller,
    ssh::{Client, Mode, Platform, Target},
};
fn prefs(text: &str) -> Value {
    serde_json::to_value(toml::from_str::<toml::Table>(text).unwrap()).unwrap()["agents"].take()
}
fn client() -> Client {
    Client {
        platform: Platform::Linux,
        reuse: None,
        state: std::env::temp_dir(),
        targets: [(
            "box".into(),
            Target {
                destination: "box".into(),
                unclaimed_hostname: None,
                port: None,
                identity_file: None,
                jump: None,
            },
        )]
        .into(),
    }
}
fn launch(text: &str, mode: Mode) -> (String, Vec<String>) {
    let spec = client()
        .plan_with(&prefs(text), "box", Caller::Person, mode, "token".into())
        .unwrap();
    (spec.program, spec.args)
}
#[test]
// effect-witness: SET-SSH-CONNECTION-REUSE
fn multiplex() {
    for (flag, opt) in [(true, "ControlMaster=auto"), (false, "ControlPath=none")] {
        assert!(
            launch(
                &format!("agents.hosts.ssh_connection_reuse={flag}"),
                Mode::Managed
            )
            .1
            .contains(&opt.into())
        );
    }
}
#[test]
// effect-witness: SET-SSH-TARGET-CONNECTION-IDENTITY
fn target_connection_identity() {
    for v in ["first", "second"] {
        let result = launch(
            &format!(
                "agents.ssh.target_connection_identity={{alias='box',username='{v}',label='Work'}}"
            ),
            Mode::Managed,
        );
        assert_eq!(result.1.last().unwrap(), &format!("{v}@box"));
    }
}
#[test]
// effect-witness: SET-SSH-TARGET-IDENTITY-FILE
fn target_identity_file() {
    for v in ["first", "second"] {
        let result = launch(
            &format!("agents.ssh.target_identity_file='{v}'"),
            Mode::Managed,
        );
        assert!(result.1.windows(2).any(|w| w == ["-i", v]));
    }
}
#[test]
// effect-witness: SET-SSH-TARGET-JUMP-HOST
fn target_jump_host() {
    for v in ["first", "second"] {
        let result = launch(&format!("agents.ssh.target_jump_host='{v}'"), Mode::Managed);
        assert!(result.1.windows(2).any(|w| w == ["-J", v]));
    }
}
#[test]
// effect-witness: SET-SSH-NATIVE-CLIENT-BINARY
fn native_client_binary() {
    for v in ["first", "second"] {
        let result = launch(
            &format!("agents.ssh.native_client_binary='{v}'"),
            Mode::Managed,
        );
        assert_eq!(result.0, v);
    }
}
#[test]
// effect-witness: SET-SSH-NATIVE-SFTP-BINARY
fn native_sftp_binary() {
    for v in ["first", "second"] {
        let result = launch(&format!("agents.ssh.native_sftp_binary='{v}'"), Mode::Sftp);
        assert_eq!(result.0, v);
    }
}
#[test]
// effect-witness: SET-SSH-PORT-FORWARDS
fn saved_forward() {
    for port in [9000, 9001] {
        let v = prefs(&format!(
            "agents.ssh.port_forwards=[{{target='box',local={port},remote=80,remote_host='127.0.0.1',bind='127.0.0.2'}}]"
        ));
        let plans = client().forwards(&v, "box", Caller::Person).unwrap();
        assert!(
            plans[0]
                .args
                .contains(&format!("127.0.0.2:{port}:127.0.0.1:80"))
        );
        assert!(client().forwards(&v, "box", Caller::Agent).is_err());
    }
    let bad = prefs(
        "agents.ssh.port_forwards=[{target='box',local=9002,remote=80,remote_host='db.internal',bind='127.0.0.2'}]",
    );
    assert!(matches!(
        client().forwards(&bad, "box", Caller::Person),
        Err(Refusal::Invalid)
    ));
}
use vibe_agents::remote::wsl_vm::{Discovery, ordered};
fn startup(text: &str) -> bool {
    Discovery::default()
        .startup(&prefs(text), true, Some(true), std::env::temp_dir())
        .unwrap()
        .is_some_and(|s| s.args.contains(&"--running".to_owned()))
}
#[test]
// effect-witness: SET-WSL-HOSTS-ENABLED
fn wsl_enabled() {
    for flag in [true, false] {
        assert_eq!(
            startup(&format!(
                "[agents.wsl]\nhosts_enabled={flag}\nhost_connect_on_launch=true"
            )),
            flag
        );
    }
}
#[test]
// effect-witness: SET-WSL-HOST-CONNECT-ON-LAUNCH
fn wsl_startup() {
    for flag in [true, false] {
        assert_eq!(
            startup(&format!(
                "[agents.wsl]\nhosts_enabled=true\nhost_connect_on_launch={flag}"
            )),
            flag
        );
    }
}
#[test]
// effect-witness: SET-WSL-WINDOWS-TERMINAL-DISTRO
fn distro() {
    for name in ["Debian", "Ubuntu"] {
        let v = prefs(&format!("agents.wsl.windows_terminal_distro='{name}'"));
        assert_eq!(ordered(b"Ubuntu\nDebian", None, &v).unwrap()[0], name);
    }
}
#[test]
// effect-witness: SET-SSH-RECONNECT-ON-LAUNCH
fn redial() {
    for flag in [true, false] {
        let mut r = vibe_agents::remote::ssh::Reconnect::default();
        assert_eq!(
            r.startup(&prefs(&format!(
                "agents.hosts.ssh_reconnect_on_launch={flag}"
            ))),
            flag.then_some(0)
        );
        assert_eq!(r.delay_secs(), flag.then_some(1));
    }
}
use vibe_agents::remote::{
    Refusal,
    pairing::{Capability, Devices},
};
fn invalidate(a: &str, b: &str) {
    let mut d = Devices::new("box".into(), [1; 32]);
    let issue = |d: &mut Devices| {
        d.issue_with(
            &prefs(a),
            Caller::Person,
            true,
            Caller::Mobile,
            [Capability::View].into(),
            1,
        )
        .unwrap()
    };
    let code = issue(&mut d);
    assert!(
        d.exchange_with(&prefs(a), code.qr_payload(), [2; 32], 2)
            .is_ok()
    );
    let code = issue(&mut d);
    assert!(matches!(
        d.exchange_with(&prefs(b), code.qr_payload(), [3; 32], 2),
        Err(Refusal::Superseded)
    ));
    assert!(
        d.exchange_with(&prefs(a), code.qr_payload(), [3; 32], 3)
            .is_err()
    );
}
#[test]
// effect-witness: SET-REMOTE-PAIRING-INTERFACE
fn pairing_interface() {
    invalidate(
        "agents.remote.pairing_interface={adapter='eth0',ip='192.168.1.1'}",
        "agents.remote.pairing_interface={adapter='eth0',ip='192.168.1.2'}",
    );
}
#[test]
// effect-witness: SET-MOBILE-PAIRING-ROUTE-POLICY
fn pairing_route_policy() {
    invalidate(
        "agents.mobile.pairing_route_policy='automatic'",
        "agents.mobile.pairing_route_policy='local-only'",
    );
}
#[test]
// effect-witness: SET-MOBILE-PAIRING-HOST-ADDRESS
fn pairing_host_address() {
    invalidate(
        "agents.mobile.pairing_host_address='192.168.1.1'",
        "agents.mobile.pairing_host_address='192.168.1.2'",
    );
}
#[test]
// effect-witness: SET-MOBILE-PAIRING-ADVERTISE-LAN-WITH-RELAY
fn pairing_advertise_lan_with_relay() {
    invalidate(
        "agents.mobile.pairing_advertise_lan_with_relay=false",
        "agents.mobile.pairing_advertise_lan_with_relay=true",
    );
}
#[test]
// effect-witness: SET-REMOTE-SERVE-PORT-AND-BIND
fn serve_port_and_bind() {
    invalidate(
        "agents.remote.serve_port_and_bind={port=8000}",
        "agents.remote.serve_port_and_bind={port=8001}",
    );
}
#[test]
// effect-witness: SET-REMOTE-SERVE-PAIRING-AND-PUBLIC-POLICY
fn serve_pairing_and_public_policy() {
    invalidate(
        "agents.remote.serve_pairing_and_public_policy={pairing=true}",
        "agents.remote.serve_pairing_and_public_policy={pairing=false}",
    );
}
use vibe_agents::desktop_auto::emulator::{inventory, select};
fn sdk() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    for (sub, name) in [("emulator", "emulator"), ("platform-tools", "adb")] {
        let dir = root.path().join(sub);
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(
            dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)),
            [],
        )
        .unwrap();
    }
    root
}
#[test]
// effect-witness: SET-MOBILE-EMULATOR-ENABLED
fn enabled() {
    let dir = sdk();
    for flag in [true, false] {
        let v = prefs(&format!("agents.mobile.emulator_enabled={flag}"));
        assert_eq!(
            inventory(&v, [dir.path().to_owned()], "id".into())
                .is_ok_and(|s| s.args == ["-list-avds"]),
            flag
        );
    }
}
#[test]
// effect-witness: SET-MOBILE-EMULATOR-ANDROID-SDK-PATH
fn sdk_location() {
    let first = sdk();
    let second = sdk();
    for d in [&first, &second] {
        let v = prefs(&format!(
            "[agents.mobile]\nemulator_enabled=true\nemulator_android_sdk_path='{}'",
            d.path().display()
        ));
        assert!(
            std::path::Path::new(&inventory(&v, [], "id".into()).unwrap().program)
                .starts_with(d.path())
        );
    }
}
#[test]
// effect-witness: SET-MOBILE-EMULATOR-DEFAULT-DEVICE
fn avd() {
    for name in ["phone", "tablet"] {
        let v = prefs(&format!(
            "[agents.mobile]\nemulator_enabled=true\nemulator_device_picker='specific'\nemulator_default_device='{name}'"
        ));
        assert_eq!(select(&v, "phone\ntablet", None), Ok(Some(name)));
    }
}
#[test]
// effect-witness: SET-MOBILE-EMULATOR-DEVICE-PICKER
fn picker() {
    for (mode, expected) in [
        ("last-used", Some("phone")),
        ("ask", None),
        ("specific", Some("tablet")),
    ] {
        let v = prefs(&format!(
            "[agents.mobile]\nemulator_enabled=true\nemulator_device_picker='{mode}'\nemulator_default_device='tablet'"
        ));
        assert_eq!(select(&v, "phone\ntablet", Some("phone")), Ok(expected));
    }
}
#[test]
fn ssh_uri_and_startup_defaults() {
    let (_, args) = launch(
        "agents.ssh.target_connection_identity={host='ssh://dev@[fe80::1%eth0]:2222'}",
        Mode::Managed,
    );
    assert_eq!(args.last().unwrap(), "dev@fe80::1%eth0");
    assert!(args.windows(2).any(|w| w == ["-p", "2222"]));
    assert!(startup(""));
    assert_eq!(
        vibe_agents::remote::ssh::Reconnect::default().startup(&Value::Null),
        Some(0)
    );
}

#[test]
fn invalid_identity_never_launches() {
    for host in [
        "-oProxyCommand",
        "user@box:0",
        "box:65536",
        "ssh://dev@[::1]:bad",
        "box/command",
        "dev@host@box",
    ] {
        let settings = serde_json::json!({"ssh":{"target_connection_identity":{"host":host}}});
        assert!(
            client()
                .plan_with(
                    &settings,
                    "box",
                    Caller::Person,
                    Mode::Managed,
                    "token".into()
                )
                .is_err()
        );
    }
}
