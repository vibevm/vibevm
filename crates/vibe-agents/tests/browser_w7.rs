#![deny(unsafe_code)]
use serde_json::json;
use vibe_agents::{
    browser::{cdp::*, gate::*, *},
    desktop_auto as d,
};
fn agent() -> Agent {
    Agent {
        name: "a".into(),
        tree: "wt".into(),
        turn: 1,
    }
}
#[test]
fn dev_addresses() {
    for (input, url) in [
        ("my_service:3000/path", "http://my_service:3000/path"),
        ("my_app.local:3000", "http://my_app.local:3000/"),
        ("my_app.local/x", "https://my_app.local/x"),
        (
            "example@my-app.local:443/x?y=z#h",
            "https://example@my-app.local/x?y=z#h",
        ),
        ("localhost:443", "https://localhost"),
        ("[::1]:8080", "http://[::1]:8080"),
        ("intranet/path", "https://intranet/path"),
    ] {
        assert_eq!(normalize(input, true).unwrap(), url)
    }
    for invalid in ["", "javascript:alert(1)", "file:///etc", "-bad.example"] {
        assert!(normalize(invalid, true).is_err())
    }
    assert!(normalize("my_service:3000", false).is_err());
    assert!(normalize("2.5", true).unwrap().contains("search?q="))
}
#[test]
fn popup_chain() {
    let mut tabs = Tabs::default();
    let mut id = tabs.open("localhost", None, 0).unwrap().unwrap();
    for _ in 0..4 {
        id = tabs.open("localhost", Some(id), 0).unwrap().unwrap()
    }
    assert_eq!(tabs.open("localhost", Some(id), 1999), Ok(None));
    assert!(tabs.open("localhost", Some(id), 2000).unwrap().is_some());
    tabs.close(id).unwrap();
    assert_eq!(tabs.close(id), Err(Error::TabNotFound))
}
#[test]
fn keyboard_scope() {
    let mut tabs = Tabs::default();
    tabs.open("localhost", None, 0).unwrap();
    let t = tabs.page(1).unwrap();
    t.muted = true;
    t.key("F7", true, false);
    t.find.as_mut().unwrap().search("x", "x x");
    t.key("F3", true, false);
    assert_eq!(t.find.as_ref().unwrap().current, 1);
    t.key("Esc", true, false);
    assert_eq!(t.key("Esc", true, false), Route::Page);
    t.entered = true;
    assert_eq!(t.key("F8", true, false), Route::Page);
    for k in ["Ctrl+]", "Shift+F12", "Ctrl+W"] {
        t.key(k, true, true);
    }
    assert!(!t.inspector_on_stage && !t.suspended(false));
    t.key("Ctrl+Z", true, false);
    assert!(t.inspector_on_stage && t.muted)
}
#[test]
fn permissions() {
    let mut g = Gate::default();
    let a = agent();
    let c = || Caller::Automation(&a);
    assert!(
        g.admit(Caller::Viewer, "wt", Class::Interact, "goto", None)
            .is_ok()
    );
    assert_eq!(
        g.admit(c(), "wt", Class::Observe, "get", None),
        Err(Error::Disabled)
    );
    g.enable(true);
    assert_eq!(
        g.admit(c(), "other", Class::Observe, "get", None),
        Err(Error::TabNotFound)
    );
    g.entered = true;
    assert_eq!(
        g.admit(c(), "wt", Class::Interact, "click", None),
        Err(Error::Waiting)
    );
    g.entered = false;
    g.admit(c(), "wt", Class::Interact, "click", Some(Approval::Yes))
        .unwrap();
    g.admit(c(), "wt", Class::Interact, "goto", None).unwrap();
    assert_eq!(
        g.admit(
            c(),
            "wt",
            Class::Secrets,
            "cookie-import",
            Some(Approval::Always)
        ),
        Err(Error::Ask)
    );
    g.interrupt(&a);
    assert_eq!(
        g.admit(c(), "wt", Class::Observe, "get", None),
        Err(Error::Cancelled)
    )
}
fn connected() -> Gate {
    let mut g = Gate::default();
    g.enable(true);
    let url = g
        .issue(
            agent(),
            "wt",
            "p",
            "https://example.com?x=1&token=private&y=2#frag",
            "title?token=private&z=3#end",
        )
        .unwrap();
    let (host, token) = url[5..].split_once('/').unwrap();
    assert_eq!(token.len(), 64);
    let path = format!("/{token}");
    let headers = [("Host", host)];
    let p = g.proxy("p").unwrap();
    #[cfg(target_os = "linux")]
    {
        let _client = std::net::TcpStream::connect(host).unwrap();
        let _accepted = p.accept().unwrap();
    }
    assert_eq!(p.request(&headers, &path, true, true), Http::Upgrade(1));
    assert_eq!(p.request(&headers, "/wrong", true, true), Http::NotFound);
    assert_eq!(
        p.request(&[("Host", host), ("origin", "")], &path, true, true),
        Http::Forbidden
    );
    let Http::Json(v) = p.request(&headers, &format!("{path}/json"), false, true) else {
        panic!()
    };
    assert!(!v.to_string().contains("private"));
    assert_eq!(
        v[0]["url"],
        "https://example.com?x=1&token=[redacted]&y=2#frag"
    );
    assert_eq!(v[0]["title"], "title?token=[redacted]&z=3#end");
    let local = host.replace("127.0.0.1", "localhost");
    for (h, allowed) in [
        (local.as_str(), true),
        ("localhost:0", false),
        ("other", false),
    ] {
        assert_eq!(
            matches!(
                p.request(&[("Host", h)], &format!("{path}/json"), false, true),
                Http::Json(_)
            ),
            allowed
        );
    }
    g
}
#[test]
fn proxy_lifetime() {
    let mut g = connected();
    assert!(matches!(
        g.command("p", 1, br#"{"method":"Target.getTargets"}"#, None),
        Ok(Dispatch::Reply(_))
    ));
    g.enable(false);
    assert!(g.proxy("p").is_err())
}
#[test]
fn recursive_cookie_screen() {
    let mut g = connected();
    let wrap =
        |m: &str| json!({"method":"Target.sendMessageToTarget","params":{"message":m}}).to_string();
    let bad = wrap(r#"{"method":"Page.enable","method":"Network.clearBrowserCookies"}"#);
    assert_eq!(g.command("p", 1, bad.as_bytes(), None), Err(Error::Denied));
    let read = wrap(r#"{"method":"Network.getCookies"}"#);
    assert_eq!(g.command("p", 1, read.as_bytes(), None), Err(Error::Ask));
    let clear = |origin: &str| {
        json!({"method":"Storage.clearDataForOrigin","params":{"origin":origin}}).to_string()
    };
    assert_eq!(
        g.command("p", 1, clear("file:///").as_bytes(), None),
        Err(Error::Denied)
    );
    let Dispatch::Forward(v) = g
        .command(
            "p",
            1,
            clear("https://Example.com:443/x").as_bytes(),
            Some(Approval::Yes),
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(v["params"]["origin"], "https://example.com")
}
#[test]
fn masks_descendants() {
    let tree = json!({"nodes":[{"nodeId":"1","backendDOMNodeId":1,"value":{"value":"••"}},{"nodeId":"2","parentId":"1","name":{"value":"secret","sources":[{"value":"secret"}]}},{"nodeId":"3","backendDOMNodeId":3,"value":{"value":"•"}}]});
    let out = snapshot::mask(
        tree,
        "child",
        || Ok(()),
        |s, id| {
            assert_eq!(s, "child");
            if id == 1 {
                Err(Error::Retry)
            } else {
                Ok(vec!["type".into(), "text".into()])
            }
        },
    )
    .unwrap();
    assert!(!out.to_string().contains("secret"));
    assert_eq!(out["nodes"][0]["value"]["value"], "••••••••");
    assert_eq!(out["nodes"][2]["value"]["value"], "•")
}
#[test]
fn system_keys() {
    use d::Os::*;
    for (os, key) in [
        (Mac, "Cm\u{200b}d+Shift+Q"),
        (Windows, "Control+Shift+Esc"),
        (Linux, "Alt+Ctrl+F12"),
        (Linux, "XF86PowerOff"),
        (Linux, "U1234"),
    ] {
        assert!(d::shortcut(os, key).unwrap().is_some())
    }
    assert_eq!(d::shortcut(Linux, "Ctrl++"), Ok(None));
    assert_eq!(d::shortcut(Mac, "cmd+v"), Err(d::Error::Blocked))
}
#[test]
fn queue_recovery() {
    let mut q = d::Queue::default();
    let a = q.enqueue("a");
    let b = q.enqueue("b");
    q.enqueue("a");
    assert_eq!(q.start(0), Some(a));
    q.key("a", "Esc");
    assert_eq!(q.start(1), None);
    q.key("a", "F8");
    assert_eq!(q.start(2), Some(b));
    assert_eq!(q.tick(60002), Err(d::Error::Timeout));
    assert_eq!(q.start(60003), None);
    assert_eq!(q.generation(), 1)
}
#[test]
fn computer_policy() {
    use d::*;
    let mut p = Policy::default();
    assert_eq!(p.discover(|| panic!()), Err(Error::Disabled));
    p.interactive_enable(true);
    assert!(p.blocked("/usr/bin/firefox"));
    for app in [
        "1Password",
        "Bitwarden",
        "Dashlane",
        "LastPass",
        "NordPass",
        "Proton Pass",
        "KeePassXC",
        "Keeper",
        "Enpass",
        "Apple Passwords",
        "Keychain Access",
        "Windows Credential Manager",
        "GNOME Passwords and Keys",
        "KWallet",
    ] {
        assert!(p.blocked(app));
        assert!(p.configure_hidden(app, false, false).is_err());
        p.configure_hidden(app, false, true).unwrap();
        assert!(!p.blocked(app));
    }
    assert!(p.configure_hidden("Keychain prompt", false, true).is_err());
    let r = Request {
        agent: "a",
        app: "editor",
        turn: 1,
        action: Action::Input,
        activate: true,
        allow_system_shortcut: false,
    };
    p.physical_input(0);
    let probe = Target::default;
    assert_eq!(
        p.authorize(&r, 1999, Consent::default(), probe),
        Err(Error::Waiting)
    );
    assert_eq!(
        p.authorize(&r, 2000, Consent::default(), probe),
        Err(Error::BackgroundUnavailable)
    );
    assert_eq!(
        p.authorize(
            &r,
            2000,
            Consent {
                foreground: true,
                control: true,
                ..Default::default()
            },
            probe
        ),
        Ok(Mode::Foreground)
    );
    assert_eq!(
        p.authorize(&r, 2001, Consent::default(), probe),
        Err(Error::BackgroundUnavailable)
    )
}

#[cfg(target_os = "linux")]
#[test]
fn loopback_discovery_and_screened_websocket() {
    use std::{
        io::{Read, Write},
        net::TcpStream,
    };
    let mut gate = Gate::default();
    gate.enable(true);
    let endpoint = gate
        .issue(
            agent(),
            "wt",
            "p",
            "http://example.test?keep&token=private#section",
            "Page",
        )
        .unwrap();
    let (host, token) = endpoint[5..].split_once("/").unwrap();
    let localhost = host.replace("127.0.0.1", "localhost");
    let connect = |path: &str, headers: &str| {
        let mut s = TcpStream::connect(host).unwrap();
        s.set_read_timeout(Some(std::time::Duration::from_secs(3)))
            .unwrap();
        write!(
            s,
            "GET {path} HTTP/1.1\r\nHost: {localhost}\r\n{headers}\r\n"
        )
        .unwrap();
        s
    };
    let auth = format!("Authorization: Bearer {token}\r\n");
    for (path, headers, status) in [
        ("/json/list", "", "401"),
        ("/json/list", "Authorization: Bearer wrong\r\n", "401"),
        ("/json/list", "Origin: https://elsewhere.test\r\n", "403"),
        ("/json/list", "Host: localhost\r\n", "403"),
        ("/json/list", auth.as_str(), "200"),
        ("/json/version", auth.as_str(), "200"),
    ] {
        let mut socket = connect(path, headers);
        assert!(gate.accept_http("p").unwrap().is_none());
        let mut response = String::new();
        socket.read_to_string(&mut response).unwrap();
        assert!(response.starts_with(&format!("HTTP/1.1 {status}")));
        assert!(!response.contains(token));
        assert!(!response.contains("private"));
        if status == "200" && path == "/json/list" {
            let targets: serde_json::Value =
                serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap();
            assert_eq!(targets.as_array().unwrap().len(), 1);
            assert_eq!(targets[0]["type"], "page");
            assert_eq!(
                targets[0]["url"],
                "http://example.test?keep&token=[redacted]#section"
            );
        }
    }
    let mut s = connect(
        &format!("/{token}"),
        "Connection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n",
    );
    let mut client = gate.accept_http("p").unwrap().unwrap();
    let mut header = Vec::new();
    while !header.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        s.read_exact(&mut byte).unwrap();
        header.push(byte[0]);
    }
    let header = String::from_utf8(header).unwrap();
    assert!(header.contains("s3pPLMBiTxaQ9kYGzzhZRbK+xOo="));
    assert!(!header.contains(token));
    for (method, expect) in [
        ("Network.clearBrowserCookies", "Denied"),
        ("Storage.getCookies", "Ask"),
        ("Accessibility.getFullAXTree", "••••••••"),
    ] {
        let request = json!({"id":9,"method":method}).to_string();
        let mask = [1, 2, 3, 4];
        let mut data = vec![129, 128 | request.len() as u8];
        data.extend(mask);
        data.extend(request.bytes().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        s.write_all(&data).unwrap();
        assert!(client.step(&mut gate,|cmd|{assert_eq!(cmd["method"],"Accessibility.getFullAXTree");Ok(json!({"nodes":[{"nodeId":"1","protected":true,"value":{"value":"private"}}]}))}).unwrap());
        let mut h = [0; 2];
        s.read_exact(&mut h).unwrap();
        assert_eq!(h[0], 129);
        let mut reply = vec![0; h[1] as usize];
        s.read_exact(&mut reply).unwrap();
        let reply = String::from_utf8(reply).unwrap();
        assert!(reply.contains(expect));
        assert!(!reply.contains("private"));
        assert!(!reply.contains(token));
    }
    gate.enable(false);
    assert_eq!(s.read(&mut [0]).unwrap(), 0);
}

#[test]
fn forwarded_targets_and_har_headers_are_scrubbed() {
    let row = json!({"targetInfo":{"url":"https://example.test/?x=1&token=private#frag","title":"page?token=private"},"headers":[{"name":"Cookie","value":"private"},{"name":"Accept","value":"text/plain"}]});
    let wire = String::from_utf8(event(row).unwrap()).unwrap();
    assert!(!wire.contains("private"));
    assert!(wire.contains("x=1&token=[redacted]#frag"));
    assert!(wire.contains("text/plain"));
}
