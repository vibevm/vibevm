//! Best-effort shared output. An optional history capture is independent of
//! the client stream, and never changes the bytes delivered to the client.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-073#OPERATION-CLIENT-EXIT");

use serde_json::Value;
use std::{io::Write, sync::Mutex};
use vibe_publish::git_publish::redact_credentials;

pub(crate) fn out_line(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{text}").and_then(|()| out.flush());
}

pub(crate) fn err_line(text: &str) {
    let mut err = std::io::stderr().lock();
    let _ = writeln!(err, "{text}").and_then(|()| err.flush());
}

pub(crate) fn document(text: &str) {
    capture(text, false);
    out_line(text);
}

pub(crate) fn envelope(text: &str) {
    capture(text, true);
    err_line(text);
}

#[derive(Default)]
pub(crate) struct Scrubber {
    secrets: Vec<String>,
    omit: bool,
}

impl Scrubber {
    /// Classify every setter before scrubbing any argument: a value may also
    /// occur in an earlier positional argument, option, or setter name.
    pub(crate) fn argv(args: impl Iterator<Item = String>) -> (Self, Vec<String>) {
        let mut scrub = Self::default();
        let mut next = false;
        let mut argv = Vec::new();
        for arg in args {
            let setter = if next {
                Some(("", arg.as_str()))
            } else {
                arg.strip_prefix("--set=").map(|v| ("--set=", v))
            };
            if let Some((prefix, assignment)) = setter {
                let (name, value) = assignment.split_once('=').unwrap_or(("", assignment));
                scrub.omit |= name.is_empty() || value.chars().count() < 4;
                if !value.is_empty() {
                    scrub.secrets.push(value.to_owned());
                }
                argv.push(if name.is_empty() {
                    format!("{prefix}***")
                } else {
                    format!("{prefix}{name}=***")
                });
                next = false;
            } else {
                next = arg == "--set";
                argv.push(arg);
            }
        }
        scrub.omit |= next;
        scrub.secrets.sort_by_key(|s| std::cmp::Reverse(s.len()));
        scrub.secrets.dedup();
        for arg in &mut argv {
            *arg = scrub.text(arg);
        }
        (scrub, argv)
    }

    pub(crate) fn text(&self, input: &str) -> String {
        let mut safe = redact_credentials(input);
        for secret in &self.secrets {
            safe = safe.replace(secret, "***");
        }
        safe
    }

    fn json(&self, value: Value) -> Option<Value> {
        Some(match value {
            Value::String(s) => Value::String(self.text(&s)),
            Value::Array(values) => Value::Array(
                values
                    .into_iter()
                    .map(|v| self.json(v))
                    .collect::<Option<_>>()?,
            ),
            Value::Object(map) => {
                let mut out = serde_json::Map::new();
                for (key, v) in map {
                    if out.insert(self.text(&key), self.json(v)?).is_some() {
                        return None;
                    }
                }
                Value::Object(out)
            }
            scalar => {
                let rendered = scalar.to_string();
                if self.text(&rendered) != rendered {
                    return None;
                }
                scalar
            }
        })
    }
}

#[derive(Default)]
pub(crate) struct Captured {
    pub(crate) documents: Vec<Option<Value>>,
    pub(crate) error: Option<Value>,
}

static CAPTURE: Mutex<Option<(Scrubber, Captured)>> = Mutex::new(None);

pub(crate) fn start_capture(scrubber: Scrubber) {
    *CAPTURE.lock().unwrap_or_else(|p| p.into_inner()) = Some((scrubber, Captured::default()));
}

pub(crate) fn take_capture() -> Captured {
    CAPTURE
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take()
        .map(|(_, c)| c)
        .unwrap_or_default()
}

fn capture(text: &str, error: bool) {
    let mut state = CAPTURE.lock().unwrap_or_else(|p| p.into_inner());
    let Some((scrub, captured)) = state.as_mut() else {
        return;
    };
    if scrub.omit {
        return;
    }
    let Some(value) = serde_json::from_str(text).ok().and_then(|v| scrub.json(v)) else {
        return;
    };
    if error {
        captured.error = Some(value);
    } else {
        captured.documents.push(Some(value));
    }
}
