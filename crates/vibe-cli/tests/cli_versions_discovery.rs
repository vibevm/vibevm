//! Version listing over a directory registry and a remapped HTTP release feed.
mod common;
use common::app_registry::{AppRegistry, failed, json, ok};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[test]
fn paginated_listing_cache_platforms_and_freshness() {
    let f = AppRegistry::new();
    let package = f.registry().join("org.example/tool/v0.1.0");
    fs::create_dir_all(&package).unwrap();
    fs::write(package.join("vibe.toml"),format!("[package]\nname='tool'\ngroup='org.example'\nkind='app'\nversion='0.1.0'\ntemplate=true\n[application]\nid='tool'\n[template.versions]\nkind='github_releases'\nrepo='org/tool'\ntag_prefix='v'\nplatform_assets={{ {}-{}='tool.zip' }}\n[[installer_options]]\nid='main'\nname='Main'\nplatform='linux'\nplatform_name='Linux'\narch='x86_64'\n[[installer_options.steps]]\nid='copy'\ntitle='Copy'\nkind='copy'\nfrom='payload'\n", std::env::consts::OS,std::env::consts::ARCH)).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let calls = Arc::new(Mutex::new(Vec::<String>::new()));
    let mode = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let (c, m, s) = (calls.clone(), mode.clone(), stop.clone());
    let server = thread::spawn(move || {
        while !s.load(Ordering::SeqCst) {
            let (mut stream, _) = match listener.accept() {
                Ok(pair) => pair,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(2));
                    continue;
                }
                Err(e) => panic!("{e}"),
            };
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            let path = line.split_whitespace().nth(1).unwrap();
            c.lock().unwrap().push(path.into());
            let mode = m.load(Ordering::SeqCst);
            let (status, body, next) = match (mode, path) {
                (1, "/two") => (429, "[]", None),
                (_, "/two") => (
                    200,
                    r#"[{"tag_name":"v1.6.1","assets":[]}]"#,
                    Some("/three"),
                ),
                (_, "/three") => (
                    200,
                    r#"[{"tag_name":"v1.5.0","assets":[{"name":"tool.zip"}]}]"#,
                    None,
                ),
                (0, _) => (200, r#"[{"tag_name":"sdk-v1.0.0"}]"#, Some("/two")),
                (_, _) => (200, r#"[{"tag_name":"v2.0.0","assets":[]}]"#, Some("/two")),
            };
            let link = next.map_or(String::new(), |n| format!("Link: <{n}>; rel=next\r\n"));
            write!(stream,"HTTP/1.1 {status} Reply\r\n{link}ETag: \"{mode}\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
        }
    });
    let remap = f.root.path().join("remap.toml");
    fs::write(
        &remap,
        format!("[[remap]]\nprefix='https://api.github.com/'\nurl='http://{address}/'\n"),
    )
    .unwrap();
    let run = |flags: &[&str]| {
        let mut args = vec!["--remap", remap.to_str().unwrap()];
        args.extend_from_slice(flags);
        f.app(&["app", "versions"], "org.example/tool", &args)
    };
    assert!(failed(&run(&["--no-refresh"])).contains("cache"));
    assert!(calls.lock().unwrap().is_empty());
    let first = json(&run(&["--limit", "1", "--json"]));
    let pkg = &first["packages"][0];
    assert_eq!(pkg["partial"], true);
    assert_eq!(pkg["has_more"], true);
    assert_eq!(pkg["versions"][0]["version"], "1.6.1");
    assert_eq!(pkg["versions"][0]["platform_available"], false);
    assert_eq!(calls.lock().unwrap().len(), 2);
    let cached = ok(&run(&["--no-refresh"]));
    assert!(
        cached.contains("no artifact for") && cached.contains("--all"),
        "{cached}"
    );
    let cold = json(&run(&["--offline", "--all", "--json"]));
    assert_eq!(cold["packages"][0]["partial"], true);
    ok(&run(&["--installed"]));
    assert_eq!(calls.lock().unwrap().len(), 2);
    let all = json(&run(&["--all", "--json"]));
    let pkg = &all["packages"][0];
    assert_ne!(pkg["partial"], true);
    assert_eq!(pkg["versions"][1]["platform_available"], true);
    let count = calls.lock().unwrap().len();
    fs::write(
        f.settings().join("config.toml"),
        "[template]\nrefresh='cache'\n",
    )
    .unwrap();
    ok(&run(&["--all"]));
    assert_eq!(calls.lock().unwrap().len(), count);
    fs::write(f.settings().join("config.toml"), "").unwrap();
    mode.store(1, Ordering::SeqCst);
    let fresh = json(&run(&["--all", "--json"]));
    let pkg = &fresh["packages"][0];
    assert_eq!(pkg["versions"][0]["version"], "2.0.0");
    assert_eq!(pkg["partial"], true);
    assert!(pkg["partial_reason"].as_str().unwrap().contains("429"));
    let text = ok(&run(&["--no-refresh"]));
    assert!(
        text.contains("1+") && text.contains("partial result:"),
        "{text}"
    );
    stop.store(true, Ordering::SeqCst);
    server.join().unwrap();
}
