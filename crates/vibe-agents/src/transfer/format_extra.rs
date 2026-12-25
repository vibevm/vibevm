#![deny(unsafe_code)]
use super::{
    format::{bounded, fence, quote},
    presets::prefix,
};
use std::collections::{BTreeMap, BTreeSet};
fn join(parts: &[&str], sep: &str) -> String {
    parts
        .iter()
        .copied()
        .filter(|s| !s.trim().is_empty())
        .collect::<Vec<_>>()
        .join(sep)
}
pub fn check_output(title: &str, summary: &str, body: &str) -> Option<String> {
    bounded(join(&[title, summary, body], "\n\n"))
}
pub struct Annotation<'a> {
    pub path: &'a str,
    pub line: Option<u32>,
    pub level: &'a str,
    pub title: &'a str,
    pub message: &'a str,
    pub details: &'a str,
}
pub fn annotations(items: &[Annotation<'_>]) -> Option<String> {
    bounded(
        items
            .iter()
            .map(|a| {
                let path = if a.path.is_empty() { "unknown" } else { a.path };
                let loc = a
                    .line
                    .map_or_else(|| path.into(), |l| format!("{path}:{l}"));
                join(&[&loc, a.level, a.title, a.message, a.details], "\n")
            })
            .collect::<Vec<_>>()
            .join("\n\n"),
    )
}
pub struct Check<'a> {
    pub name: &'a str,
    pub conclusion: &'a str,
    pub status: &'a str,
}
impl Check<'_> {
    fn line(&self) -> String {
        let state = [self.conclusion, self.status, "unknown"]
            .into_iter()
            .find(|s| !s.is_empty())
            .unwrap();
        format!("{}: {state}", self.name)
    }
}
pub struct Job<'a> {
    pub job: Check<'a>,
    pub steps: Vec<Check<'a>>,
    pub tail: &'a str,
}
pub fn jobs(items: &[Job<'_>]) -> Option<String> {
    bounded(
        items
            .iter()
            .map(|j| {
                join(
                    &[
                        &j.job.line(),
                        &j.steps
                            .iter()
                            .map(Check::line)
                            .collect::<Vec<_>>()
                            .join("\n"),
                        j.tail,
                    ],
                    "\n",
                )
            })
            .collect::<Vec<_>>()
            .join("\n\n"),
    )
}
pub struct Review<'a> {
    pub path: &'a str,
    pub start: u32,
    pub end: u32,
    pub markdown: Option<&'a str>,
    pub comment: &'a str,
}
pub fn review(items: &[Review<'_>]) -> Option<String> {
    bounded(
        items
            .iter()
            .map(|r| {
                let loc = match r.start {
                    0 => "file".into(),
                    n if n < r.end => format!("{n}-{}", r.end),
                    n => n.to_string(),
                };
                let md = r
                    .markdown
                    .map(|s| format!("\nMarkdown source:\n{}", quote(s)))
                    .unwrap_or_default();
                let comment = serde_json::to_string(r.comment).unwrap();
                format!("{}:{loc}{md}\n{comment}", r.path)
            })
            .collect::<Vec<_>>()
            .join("\n\n"),
    )
}
fn inline(s: &str, n: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if prefix(&s, n).len() == s.len() {
        s
    } else {
        format!("{}...", prefix(&s, n - 3))
    }
}
fn page(url: &str) -> String {
    let url = url.split(['?', '#']).next().unwrap_or("");
    let Some((scheme, rest)) = url.split_once("://") else {
        return "/".into();
    };
    if !matches!(scheme, "http" | "https") {
        return "/".into();
    }
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    format!(
        "{scheme}://{}/{path}",
        host.rsplit('@').next().unwrap_or("")
    )
}
#[derive(Default)]
pub struct Element<'a> {
    pub url: &'a str,
    pub tag: &'a str,
    pub name: &'a str,
    pub role: &'a str,
    pub selector: &'a str,
    pub source: &'a str,
    pub text: &'a str,
    pub html: &'a str,
    pub viewport: Option<(f64, f64)>,
    pub styles: Vec<(&'a str, &'a str)>,
    /// Tab, bounds, classes, component stack, nearby elements and DOM paths.
    pub diagnostics: Vec<(&'a str, &'a str)>,
    pub intent: &'a str,
    pub comment: &'a str,
    pub screenshots: Vec<&'a str>,
}
impl Element<'_> {
    fn block(&self, i: usize, feedback: bool, multi: bool) -> String {
        let label = inline(
            if self.name.is_empty() {
                self.text
            } else {
                self.name
            },
            60,
        );
        let title = format!("{}. {} {label}", i + 1, self.tag);
        let mut lines = vec![if feedback {
            format!("### {title}")
        } else {
            title
        }];
        for (key, value) in [
            ("Intent", self.intent),
            ("Name", self.name),
            ("Role", self.role),
            ("Source", self.source),
            ("Text", self.text),
        ]
        .into_iter()
        .chain(self.diagnostics.iter().copied())
        {
            if !value.is_empty() {
                lines.push(format!(
                    "{key}: {}",
                    inline(value, if feedback { 2048 } else { 160 })
                ))
            }
        }
        if !self.selector.is_empty() {
            lines.push(format!("Selector: `{}`", self.selector))
        }
        if let Some((w, h)) = self.viewport {
            lines.push(format!("Viewport: {w:.0}x{h:.0}"))
        }
        for &(k, v) in &self.styles {
            if !matches!(
                (k, v),
                ("display", "inline")
                    | ("position", "static")
                    | (
                        "background" | "background-color",
                        "transparent" | "rgba(0, 0, 0, 0)"
                    )
            ) {
                lines.push(format!("{k}: {v}"))
            }
        }
        if !self.html.is_empty() {
            lines.push(if feedback {
                fence(self.html, "html")
            } else {
                inline(self.html, if multi { 400 } else { 160 })
            })
        }
        if !self.comment.is_empty() {
            lines.push(format!("Feedback: {}", self.comment))
        }
        for s in &self.screenshots {
            lines.push(format!("Screenshot: {s}"))
        }
        lines.join("\n")
    }
}
pub fn design_feedback(items: &[Element<'_>]) -> Option<String> {
    let mut pages = BTreeMap::new();
    for e in items {
        pages.entry(page(e.url)).or_insert_with(Vec::new).push(e)
    }
    let mut parts = vec![if pages.len() == 1 {
        format!(
            "# Design Feedback: {}",
            pages
                .keys()
                .next()?
                .splitn(4, '/')
                .nth(3)
                .map(|p| format!("/{p}"))
                .unwrap_or("/".into())
        )
    } else {
        "# Design Feedback: multiple pages".into()
    }];
    for (url, group) in pages {
        parts.push(format!("## {url}"));
        for (i, e) in group.iter().enumerate() {
            parts.push(e.block(i, true, false))
        }
    }
    bounded(parts.join("\n\n"))
}
pub fn element_grab(items: &[Element<'_>]) -> Option<String> {
    let url = page(items.first()?.url);
    let mut parts = vec![format!(
        "Attached browser context: {} elements on {url}",
        items.len()
    )];
    for (i, e) in items.iter().enumerate() {
        parts.push(e.block(i, false, items.len() > 1))
    }
    bounded(parts.join("\n\n"))
}

pub struct Mark<'a> {
    pub x: f64,
    pub y: f64,
    pub extent: Option<(f64, f64)>,
    pub frame_ms: Option<u64>,
    pub note: &'a str,
}
fn seconds(ms: u64) -> String {
    format!("{}.{:03}", ms / 1000, ms % 1000)
        .trim_end_matches('0')
        .trim_end_matches('.')
        .into()
}
pub fn frame_name(stem: &str, ms: Option<u64>, collision: u32) -> String {
    let time = ms.map(|n| format!("-{}s", seconds(n))).unwrap_or_default();
    let suffix = if collision == 0 {
        String::new()
    } else {
        format!("-{collision}")
    };
    let end = format!("{time}-notes{suffix}.png");
    let clean = stem.replace(|c: char| c.is_control() || "\\/:*?\"<>|".contains(c), "_");
    let mut name = clean.trim_matches(['.', ' ']).to_owned();
    while name.len() + end.len() > 200 {
        name.pop();
    }
    format!("{name}{end}")
}
pub fn media(name: &str, items: &[Mark<'_>], attachment: bool) -> Option<String> {
    let mut frames = BTreeSet::new();
    let mut lines = vec![if attachment {
        format!("Notes on {name} (numbered marks in the attached image):")
    } else {
        format!("Notes on {name}:")
    }];
    let pct = |x: f64| format!("{}%", (x * 1000.).round() / 10.);
    for (i, m) in items.iter().enumerate() {
        let (w, h) = m.extent.unwrap_or_default();
        if [m.x, m.y, w, h].iter().any(|v| !(0.0..=1.0).contains(v))
            || m.x + w > 1.
            || m.y + h > 1.
            || m.note.chars().count() > 2000
        {
            return None;
        }
        let pos = if let Some(ms) = m.frame_ms {
            frames.insert(ms);
            if frames.len() > 8 {
                return None;
            }
            format!("[{}s] ", seconds(ms))
        } else if attachment {
            String::new()
        } else if m.extent.is_some() {
            format!(
                "[box x={}, y={}, width={}, height={}] ",
                pct(m.x),
                pct(m.y),
                pct(w),
                pct(h)
            )
        } else {
            format!("[pin x={}, y={}] ", pct(m.x), pct(m.y))
        };
        lines.push(format!(
            "{}. {pos}{}",
            i + 1,
            m.note.replace("\r\n", " ").replace(['\r', '\n'], " ")
        ))
    }
    bounded(lines.join("\n"))
}
#[test]
fn feedback() {
    let e = [Element {
        url: "https://a:b@host/p?q",
        tag: "b",
        html: "```",
        ..Default::default()
    }];
    assert!(design_feedback(&e).unwrap().contains("````html"));
    assert!(!element_grab(&e).unwrap().contains("a:b"));
    for n in [60, 160, 400] {
        assert_eq!(inline(&"😀".repeat(n), n).encode_utf16().count(), n - 1)
    }
}
#[test]
fn notes() {
    assert_eq!(check_output("a", "", "b").unwrap(), "a\n\nb");
    assert_eq!(
        annotations(&[Annotation {
            path: "f",
            line: Some(2),
            level: "warn",
            title: "",
            message: "m",
            details: ""
        }])
        .unwrap(),
        "f:2\nwarn\nm"
    );
    assert_eq!(
        jobs(&[Job {
            job: Check {
                name: "j",
                status: "",
                conclusion: ""
            },
            steps: vec![],
            tail: "log"
        }])
        .unwrap(),
        "j: unknown\nlog"
    );
    assert_eq!(
        review(&[Review {
            path: "f",
            start: 0,
            end: 0,
            markdown: Some("x"),
            comment: "a\n\""
        }])
        .unwrap(),
        "f:file\nMarkdown source:\n> x\n\"a\\n\\\"\""
    );
    assert!(
        media(
            "a",
            &[Mark {
                x: 0.125,
                y: 0.2,
                extent: None,
                frame_ms: None,
                note: "a\nb"
            }],
            false
        )
        .unwrap()
        .contains("[pin x=12.5%, y=20%] a b")
    );
    assert!(frame_name(&"😀".repeat(80), Some(1001), 2).len() <= 200);
}
