use std::{
    collections::VecDeque,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use vibe_registry::templates::*;

const FIRST: &str = "https://api.github.com/repos/o/r/releases?per_page=100";
const TWO: &str = "https://api.github.com/two";
const THREE: &str = "https://api.github.com/three";
fn template(decl: &str) -> ActiveTemplate {
    let text = format!("[template.versions]\n{decl}");
    ActiveTemplate {
        group: vibe_core::Group::parse("org.example").unwrap(),
        name: "tool".into(),
        revision: "0.1.0".parse().unwrap(),
        tree: PathBuf::new(),
        section: vibe_template::template_section(&text).unwrap(),
        template_toml: text,
        published: vec![],
        revisions: vec![],
    }
}
fn github() -> ActiveTemplate {
    template("kind='github_releases'\nrepo='o/r'\ntag_prefix='v'")
}
struct Reply {
    url: &'static str,
    tag: &'static str,
    next: Option<&'static str>,
}
#[derive(Clone, Default)]
struct Mock(Arc<Mutex<VecDeque<Reply>>>);
impl Mock {
    fn layer(&self, path: &Path, mode: Posture) -> TemplateLayer {
        TemplateLayer::with_transport(path, Duration::from_secs(900), mode, Box::new(self.clone()))
            .at_time(1800000000)
    }
    fn add(&self, url: &'static str, tag: &'static str, next: Option<&'static str>) {
        self.0.lock().unwrap().push_back(Reply { url, tag, next });
    }
}
impl TemplateTransport for Mock {
    fn read(&self, _: Document, _: &str, _: &str) -> Result<Fetched, TemplateError> {
        panic!("unexpected unconditional fetch")
    }
    fn read_conditional(
        &self,
        r: &ConditionalRequest<'_>,
    ) -> Result<ConditionalOutcome, TemplateError> {
        let reply = self
            .0
            .lock()
            .unwrap()
            .pop_front()
            .expect("unexpected network contact");
        assert_eq!(reply.url, r.url);
        assert_eq!(r.accept, Some("application/vnd.github+json"));
        assert!(r.if_none_match.is_none());
        if reply.tag == "429" {
            return Err(TemplateError::Fetch {
                package: r.package.into(),
                what: "version list".into(),
                url: r.url.into(),
                reason: "HTTP 429 rate limited".into(),
            });
        }
        Ok(ConditionalOutcome::Modified(FetchedPage {
            chosen_url: r.url.into(),
            etag: Some("tag".into()),
            last_modified: None,
            next_url: reply.next.map(String::from),
            body: format!(r#"[{{"tag_name":"{}"}}]"#, reply.tag),
        }))
    }
}

#[test]
fn limited_then_all_and_offline() {
    let m = Mock::default();
    let root = tempfile::tempdir().unwrap();
    let t = github();
    let layer = m.layer(root.path(), Posture::Online);
    let only = DomainQuery {
        force_cache_only: true,
        limit: None,
    };
    assert!(matches!(
        layer.domain_with(&t, only),
        Err(TemplateError::CacheMissing { .. })
    ));
    m.add(FIRST, "sdk-v1.0.0", Some(TWO));
    m.add(TWO, "v1.6.1", Some(THREE));
    let d = layer
        .domain_with(
            &t,
            DomainQuery {
                limit: Some(1),
                force_cache_only: false,
            },
        )
        .unwrap();
    assert_eq!(d.all(), ["1.6.1".parse().unwrap()]);
    assert!(d.is_partial() && d.has_more());
    for cached in [
        layer.domain_with(&t, only).unwrap(),
        m.layer(root.path(), Posture::Offline).domain(&t).unwrap(),
    ] {
        assert!(cached.is_partial() && cached.from_cache());
    }
    m.add(FIRST, "sdk-v1.0.0", Some(TWO));
    m.add(TWO, "v1.6.1", Some(THREE));
    m.add(THREE, "v1.6.0", None);
    let all = layer.domain(&t).unwrap();
    assert_eq!(all.all().len(), 2);
    assert!(!all.is_partial() && !all.has_more());
    assert!(m.0.lock().unwrap().is_empty());
}

#[test]
fn preserve_pages_on_failure_and_cursor_loop() {
    for repeat in [false, true] {
        let r = tempfile::tempdir().unwrap();
        let m = Mock::default();
        m.add(FIRST, "v1.0.0", Some(TWO));
        if repeat {
            m.add(TWO, "v1.0.0", Some(FIRST))
        } else {
            m.add(TWO, "429", None)
        }
        let t = github();
        let layer = m.layer(r.path(), Posture::Online);
        let query = DomainQuery {
            limit: Some(2),
            force_cache_only: false,
        };
        let d = layer.domain_with(&t, query).unwrap();
        assert_eq!(d.all().len(), 1);
        assert!(d.is_partial() && d.has_more());
        assert!(d.partial_reason().unwrap().contains(if repeat {
            "cursor repeated"
        } else {
            "429"
        }));
        assert_eq!(
            m.layer(r.path(), Posture::Offline)
                .domain(&t)
                .unwrap()
                .partial_reason(),
            d.partial_reason()
        );
    }
}

#[test]
fn frozen_envelope_is_never_revalidated() {
    let r = tempfile::tempdir().unwrap();
    let m = Mock::default();
    let t = github();
    let layer = m.layer(r.path(), Posture::Online);
    let mut c = CachedVersionList::of(FIRST, r#"[{"tag_name":"v1.0.0"}]"#.into(), 1);
    c.frozen_snapshot = true;
    layer
        .cache(&t.group, &t.name)
        .write_version_list(&c)
        .unwrap();
    assert!(layer.domain(&t).unwrap().from_cache());
}

#[test]
fn loopback_validators_and_relative_link() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let url = format!("{base}/list");
    let worker = std::thread::spawn(move || {
        for i in 0..2 {
            let (mut s, _) = listener.accept().unwrap();
            let mut request = String::new();
            for line in BufReader::new(&s).lines() {
                let line = line.unwrap();
                if line.is_empty() {
                    break;
                }
                request.push_str(&line.to_ascii_lowercase());
                request.push('\n');
            }
            assert!(
                request.contains("user-agent: vibevm")
                    && request.contains("accept: application/json")
            );
            if i == 0 {
                assert!(!request.contains("if-none-match:"));
                let body = r#"[{"version":"1.0.0"}]"#;
                write!(s,"HTTP/1.1 200 OK\r\nETag: \"abc\"\r\nLast-Modified: Tue, 01 Jan 2019 12:00:00 GMT\r\nLink: </other>; rel=prev,<?page=2>; rel=\"next\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
            } else {
                assert!(
                    request.contains("if-none-match: \"abc\"")
                        && request.contains("if-modified-since: tue, 01 jan 2019")
                );
                write!(
                    s,
                    "HTTP/1.1 304 Not Modified\r\nETag: \"abc\"\r\nConnection: close\r\n\r\n"
                )
                .unwrap();
            }
        }
    });
    let r = tempfile::tempdir().unwrap();
    let mut t = template("kind='json'\nurl='https://example.org/list'\nselect=''");
    if let vibe_core::manifest::VersionSource::Json { url: target, .. } = &mut t.section.versions {
        target.clone_from(&url);
    }
    struct CheckLink;
    impl TemplateTransport for CheckLink {
        fn read(&self, _: Document, _: &str, _: &str) -> Result<Fetched, TemplateError> {
            unreachable!()
        }
        fn read_conditional(
            &self,
            r: &ConditionalRequest<'_>,
        ) -> Result<ConditionalOutcome, TemplateError> {
            let out = HttpTransport.read_conditional(r)?;
            if let ConditionalOutcome::Modified(p) = &out {
                assert_eq!(
                    p.next_url.as_deref(),
                    Some(format!("{}?page=2", r.url).as_str())
                );
            }
            Ok(out)
        }
    }
    let layer = TemplateLayer::with_transport(
        r.path(),
        Duration::ZERO,
        Posture::Online,
        Box::new(CheckLink),
    )
    .at_time(1700000000);
    let first = layer.domain(&t).unwrap();
    let after = layer.at_time(1800000000).domain(&t).unwrap();
    worker.join().unwrap();
    assert_eq!(first.all(), after.all());
    assert_ne!(first.fetched_at(), after.fetched_at());
    assert!(after.from_cache());
}
