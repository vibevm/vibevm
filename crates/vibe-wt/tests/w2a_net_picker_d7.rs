use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn hermetic(root: &Path, mut cmd: Command) -> Command {
    for (name, dir) in [
        ("HOME", "home"),
        ("VIBE_SETTINGS", "vibe_settings"),
        ("XDG_CONFIG_HOME", "xdg"),
    ] {
        let path = root.join(dir);
        fs::create_dir_all(&path).unwrap();
        cmd.env(name, path);
    }
    for key in [
        "VWT_CONFIG_PATH",
        "HTTPS_PROXY",
        "https_proxy",
        "ALL_PROXY",
        "all_proxy",
        "NO_PROXY",
        "no_proxy",
        "SSL_CERT_FILE",
        "GIT_SSL_CAINFO",
        "VWT_OFFLINE",
    ] {
        cmd.env_remove(key);
    }
    cmd
}
fn doctor(root: &Path, args: &[&str], vars: &[(&str, &str)]) -> Output {
    let out = hermetic(root, Command::new(env!("CARGO_BIN_EXE_vwt")))
        .current_dir(root.join("project"))
        .args(args)
        .arg("doctor")
        .envs(vars.iter().copied())
        .output()
        .unwrap();
    assert!(out.status.success());
    out
}
#[test]
fn doctor_reports_redacted_network_route_and_ignores_repo_vwt_toml_net_table() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let repo = root.join("project");
    fs::create_dir(&repo).unwrap();
    fs::write(
        repo.join(".vwt.toml"),
        "[net]\nhttps_proxy = \"http://evil:leak@evil.invalid:9999\"\nca_bundle = \"/evil.pem\"\n",
    )
    .unwrap();
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["add", ".vwt.toml"],
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            "initial",
        ],
    ] {
        assert!(
            hermetic(root, Command::new("git"))
                .current_dir(&repo)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    let config = root.join("xdg/vwt/config.toml");
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    fs::write(
        &config,
        "[net]\nhttps_proxy = \"http://corpuser:TopSecret99@127.0.0.1:3128/secret?sig=abc#frag\"\n",
    )
    .unwrap();
    let out = doctor(root, &["--json"], &[]);
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(json["repo_root"].is_string());
    assert!(json["hydration"].is_array());
    assert!(json["network"].is_object());
    fs::write(&config, "").unwrap();
    let direct = network(&doctor(root, &["--json"], &[]));
    assert_eq!(direct["proxy_source"], "direct");
    assert!(direct["proxy_url_redacted"].is_null());
    assert_eq!(direct["ca_source"], "system-roots");
    assert!(direct["ca_bundle"].is_null());
    let ca = root.join("pki/corp-ca.pem");
    fs::write(&config,format!("[net]\nhttps_proxy = \"http://ProxyUserAlpha901:ProxyPassAlpha902@127.0.0.1:3128/SecretPathAlpha903?SecretQueryAlpha904=1#SecretFragAlpha905\"\nca_bundle = {:?}\n",ca)).unwrap();
    let vars = [(
        "HTTPS_PROXY",
        "http://EnvUserBeta911:EnvPassBeta912@127.0.0.1:8080/EnvPathBeta913?EnvQueryBeta914=1#EnvFragBeta915",
    )];
    let machine = doctor(root, &["--json"], &vars);
    let human = doctor(root, &[], &vars);
    for out in [&machine, &human] {
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(stdout.contains("/project"));
        assert!(stdout.contains("http://<redacted>@127.0.0.1:3128"));
        for marker in [
            "ProxyUserAlpha901",
            "ProxyPassAlpha902",
            "SecretPathAlpha903",
            "SecretQueryAlpha904",
            "SecretFragAlpha905",
            "EnvUserBeta911",
            "EnvPassBeta912",
            "EnvPathBeta913",
            "EnvQueryBeta914",
            "EnvFragBeta915",
        ] {
            assert!(!stdout.contains(marker));
            assert!(!String::from_utf8_lossy(&out.stderr).contains(marker));
        }
    }
    let route = network(&machine);
    assert_eq!(route["proxy_source"], "user-config");
    assert_eq!(
        route["proxy_url_redacted"],
        "http://<redacted>@127.0.0.1:3128"
    );
    assert_eq!(route["ca_source"], "user-config");
    assert_eq!(route["ca_bundle"], ca.to_str().unwrap());
    debug_redaction();
    fs::write(
        &config,
        "[net]\nhttps_proxy = \"://bad:MalSecretGamma921@\"\n",
    )
    .unwrap();
    for out in [doctor(root, &["--json"], &[]), doctor(root, &[], &[])] {
        assert!(String::from_utf8_lossy(&out.stdout).contains("<invalid-proxy-url>"));
        for bytes in [&out.stdout, &out.stderr] {
            assert!(!String::from_utf8_lossy(bytes).contains("MalSecretGamma921"));
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let bin = root.join("fakebin");
        fs::create_dir(&bin).unwrap();
        let gh = bin.join("gh");
        let sentinel = root.join("gh-ran");
        fs::write(
            &gh,
            format!("#!/bin/sh\necho ran > \"{}\"\nexit 1\n", sentinel.display()),
        )
        .unwrap();
        fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).unwrap();
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
        let result = network(&doctor(root, &["--json"], &[("PATH", &path)]));
        assert!(
            result["available_forge_clis"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == "gh")
        );
        assert!(!sentinel.exists());
    }
    let offline = network(&doctor(root, &["--offline", "--json"], &[]));
    assert_eq!(offline["offline"], true);
    assert_eq!(offline["http_enabled"], false);
    assert_eq!(offline["proxy_source"], "disabled (offline)");
}
#[cfg(feature = "forge-http")]
use vibe_wt::forge::ConfiguredReqwestTransport;
use vibe_wt::{WtEnv, config::UserPrefs};
fn network(out: &Output) -> serde_json::Value {
    serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()["network"].clone()
}
fn debug_redaction() {
    let mut env_dbg = WtEnv::empty();
    env_dbg.https_proxy = Some(
        "http://DbgUser111:DbgPass112@127.0.0.1:8080/DbgPath113?DbgQuery114=1#DbgFrag115".into(),
    );
    env_dbg.all_proxy=Some("http://DbgAll211:DbgAllPass212@127.0.0.1:8081/DbgAllPath213?DbgAllQuery214=2#DbgAllFrag215".into());
    let prefs_dbg=UserPrefs{net_https_proxy:Some("http://DbgPref311:DbgPrefPass312@127.0.0.1:3128/DbgPrefPath313?DbgPrefQuery314=3#DbgPrefFrag315".into()),..Default::default()};
    let prefs_malformed_dbg = UserPrefs {
        net_https_proxy: Some("://DbgMalUser411:DbgMalPass412@".into()),
        ..Default::default()
    };
    let base_dbg = format!("{env_dbg:?} {prefs_dbg:?} {prefs_malformed_dbg:?}");
    #[cfg(feature = "forge-http")]
    let base_dbg = {
        let transport_valid_dbg =
            ConfiguredReqwestTransport::from_env_and_prefs(&env_dbg, &prefs_dbg, false);
        let transport_malformed_dbg =
            ConfiguredReqwestTransport::from_env_and_prefs(&env_dbg, &prefs_malformed_dbg, false);
        format!("{base_dbg} {transport_valid_dbg:?} {transport_malformed_dbg:?}")
    };
    for expected in [
        "http://<redacted>@127.0.0.1:8080",
        "http://<redacted>@127.0.0.1:8081",
        "http://<redacted>@127.0.0.1:3128",
        "<invalid-proxy-url>",
    ] {
        assert!(base_dbg.contains(expected));
    }
    for marker in [
        "DbgUser111",
        "DbgPass112",
        "DbgPath113",
        "DbgQuery114",
        "DbgFrag115",
        "DbgAll211",
        "DbgAllPass212",
        "DbgAllPath213",
        "DbgAllQuery214",
        "DbgAllFrag215",
        "DbgPref311",
        "DbgPrefPass312",
        "DbgPrefPath313",
        "DbgPrefQuery314",
        "DbgPrefFrag315",
        "DbgMalUser411",
        "DbgMalPass412",
    ] {
        assert!(!base_dbg.contains(marker));
    }
}

#[cfg(all(unix, feature = "forge-http"))]
fn start_server(root: &Path) -> (impl Drop, u16) {
    use std::{
        io::{BufRead, BufReader},
        process::{Child, Stdio},
        sync::mpsc,
        time::Duration,
    };
    struct Server(Child);
    impl Drop for Server {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    fs::write(root.join("leaf.ext"),"basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature,keyEncipherment\nextendedKeyUsage=serverAuth\nsubjectAltName=DNS:localhost,IP:127.0.0.1\n").unwrap();
    for args in [
        "req -x509 -newkey rsa:2048 -nodes -keyout ca.key -out ca.pem -days 1 -subj /CN=TestCA -addext basicConstraints=critical,CA:TRUE -addext keyUsage=critical,keyCertSign,cRLSign",
        "req -newkey rsa:2048 -nodes -keyout leaf.key -out leaf.csr -subj /CN=localhost",
        "x509 -req -in leaf.csr -CA ca.pem -CAkey ca.key -CAcreateserial -out leaf.pem -days 1 -sha256 -extfile leaf.ext",
    ] {
        assert!(
            hermetic(root, Command::new("openssl"))
                .current_dir(root)
                .args(args.split_whitespace())
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    let script = r#"
import ssl, json, http.server
class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self):
        body = json.dumps({'ok': True, 'auth': self.headers.get('Authorization', '')}).encode()
        self.send_response(200 if self.path == '/probe' else 404)
        self.send_header('Content-Length', str(len(body)))
        self.send_header('Connection', 'close')
        self.end_headers()
        self.wfile.write(body)
class Server(http.server.ThreadingHTTPServer):
    def get_request(self):
        sock, addr = super().get_request()
        try:
            return ctx.wrap_socket(sock, server_side=True), addr
        except ssl.SSLError:
            sock.close()
            raise
ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
ctx.load_cert_chain('leaf.pem','leaf.key')
server = Server(('127.0.0.1', 0), Handler)
print('READY',server.server_port,flush=True)
server.serve_forever()
"#;
    let mut server = Server(
        hermetic(root, Command::new("python3"))
            .current_dir(root)
            .args(["-I", "-c", script])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let stdout = server.0.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        BufReader::new(stdout).read_line(&mut line).unwrap();
        let _ = tx.send(line);
    });
    let ready = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let port = ready
        .trim()
        .strip_prefix("READY ")
        .unwrap()
        .parse()
        .unwrap();
    (server, port)
}

#[cfg(all(unix, feature = "forge-http"))]
#[test]
fn configured_reqwest_transport_trusts_custom_ca_bundle_and_routes_via_connect_proxy() {
    if let Ok(mode) = std::env::var("VWT_TEST_CHILD_MODE") {
        match mode.as_str() {
            "basic_auth" | "ambient_proxy" => {
                let prefs_ca = UserPrefs {
                    net_ca_bundle: Some(std::env::var_os("VWT_TEST_CA_PEM").unwrap().into()),
                    ..Default::default()
                };
                let url = url::Url::parse(&std::env::var("VWT_TEST_URL").unwrap()).unwrap();
                let transport = ConfiguredReqwestTransport::from_env_and_prefs(
                    &WtEnv::empty(),
                    &prefs_ca,
                    false,
                );
                if mode == "basic_auth" {
                    let tok =
                        vibe_wt::env::resolve_forge_token("GH_TOKEN").expect("fixture GH_TOKEN");
                    let reply = transport
                        .get_with_auth(
                            &url,
                            "application/json",
                            Some(ForgeAuth::BasicEmptyUser(&tok)),
                        )
                        .unwrap();
                    assert_eq!(reply.status, 200);
                    assert!(
                        serde_json::from_slice::<serde_json::Value>(&reply.body).unwrap()["auth"]
                            .as_str()
                            .unwrap()
                            .starts_with("Basic ")
                    );
                } else {
                    assert_eq!(
                        transport
                            .get(&url, "application/json", None)
                            .unwrap()
                            .status,
                        200
                    );
                }
                println!("VWT_CHILD_OK:{mode}");
                return;
            }
            _ => panic!("unexpected VWT_TEST_CHILD_MODE: {mode}"),
        }
    }
    use std::{
        io::{self, BufRead, BufReader},
        net::TcpListener,
        thread,
        time::{Duration, Instant},
    };
    use vibe_wt::forge::{ForgeAuth, ForgeError, HttpTransport};
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let (_server, port) = start_server(root);
    let probe_url = format!("https://localhost:{port}/probe");
    let url = url::Url::parse(&probe_url).unwrap();
    let ca_pem = root.join("ca.pem");
    let child = |mode: &str| {
        let mut cmd = hermetic(root, Command::new(std::env::current_exe().unwrap()));
        cmd.args([
            "configured_reqwest_transport_trusts_custom_ca_bundle_and_routes_via_connect_proxy",
            "--exact",
            "--nocapture",
        ])
        .env("VWT_TEST_CHILD_MODE", mode)
        .env("VWT_TEST_CA_PEM", &ca_pem)
        .env("VWT_TEST_URL", &probe_url);
        if mode == "basic_auth" {
            cmd.env("GH_TOKEN", "fixture-basic-pat");
        } else {
            cmd.env("HTTPS_PROXY", "http://127.0.0.1:1")
                .env("https_proxy", "http://127.0.0.1:1");
        }
        let child_out = cmd.output().unwrap();
        assert!(child_out.status.success());
        assert!(
            String::from_utf8_lossy(&child_out.stdout).contains(&format!("VWT_CHILD_OK:{mode}"))
        );
    };
    let mut env = WtEnv::empty();
    let mut prefs = UserPrefs::default();
    let get = |env: &WtEnv, prefs: &UserPrefs, offline| {
        ConfiguredReqwestTransport::from_env_and_prefs(env, prefs, offline).get(
            &url,
            "application/json",
            None,
        )
    };
    assert!(matches!(
        get(&env, &prefs, false),
        Err(ForgeError::Transport)
    ));
    prefs.net_ca_bundle = Some(ca_pem.clone());
    assert_eq!(get(&env, &prefs, false).unwrap().status, 200);
    child("basic_auth");
    assert!(matches!(get(&env, &prefs, true), Err(ForgeError::Offline)));
    let proxy_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    proxy_listener.set_nonblocking(true).unwrap();
    let proxy_port = proxy_listener.local_addr().unwrap().port();
    let listener_for_thread = proxy_listener.try_clone().unwrap();
    let listener = thread::spawn(move || {
        let started = Instant::now();
        loop {
            match listener_for_thread.accept() {
                Ok((stream, _)) => {
                    stream
                        .set_read_timeout(Some(Duration::from_secs(2)))
                        .unwrap();
                    let mut line = String::new();
                    BufReader::new(stream).read_line(&mut line).unwrap();
                    return line;
                }
                Err(e)
                    if e.kind() == io::ErrorKind::WouldBlock
                        && started.elapsed() < Duration::from_secs(3) =>
                {
                    thread::sleep(Duration::from_millis(20))
                }
                Err(e) => panic!("proxy accept: {e}"),
            }
        }
    });
    prefs.net_https_proxy = Some(format!("http://127.0.0.1:{proxy_port}"));
    assert!(matches!(
        get(&env, &prefs, false),
        Err(ForgeError::Transport)
    ));
    assert_eq!(
        listener.join().unwrap().trim(),
        format!("CONNECT localhost:{port} HTTP/1.1")
    );
    env.no_proxy = Some("localhost,127.0.0.1".into());
    assert_eq!(get(&env, &prefs, false).unwrap().status, 200);
    assert_eq!(
        proxy_listener.accept().unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    child("ambient_proxy");
}
