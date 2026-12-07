//! Fresh sandbox per evaluation: no loaders, callbacks into git, or ambient data.
use super::{diagnostic, filters};
use crate::{cli::EvalContext, error::WtResult};
use minijinja::{Environment, Error, ErrorKind, UndefinedBehavior, value::Serde};
use serde_json::{Map, Value};
use std::io::{self, Write};
struct Buffer(Vec<u8>);
impl Write for Buffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > 65536 - self.0.len() {
            return Err(io::Error::other("64 KiB output budget exceeded"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
pub(super) fn render(
    source: &str,
    context: EvalContext,
    vars: &Map<String, Value>,
    layer: &str,
    key: &str,
) -> WtResult<String> {
    let fail = |range, msg: &str| diagnostic::error(layer, key, range, vars, msg);
    if source.len() > 16384 {
        return Err(fail(
            Some(0..source.len()),
            "16 KiB template budget exceeded",
        ));
    }
    let mut budget = Buffer(Vec::new());
    serde_json::to_writer(&mut budget, vars)
        .map_err(|_| fail(None, "64 KiB input budget exceeded"))?;
    let mut env = Environment::new();
    env.set_debug(true);
    env.set_undefined_behavior(UndefinedBehavior::Strict);
    env.set_fuel(Some(50000));
    env.set_recursion_limit(32);
    filters::install(&mut env);
    if context == EvalContext::Hook {
        // A formatter cannot infer the shell quoting state surrounding an expression.
        // Reject shell syntax in data rather than inserting a quoted fragment into an
        // already-quoted template (or trusting the engine's HTML `safe` marker).
        env.set_formatter(|out,state,v|{let s=v.to_string(); if !s.bytes().all(|c|c.is_ascii_alphanumeric()||b"_./:-".contains(&c)){return Err(Error::new(ErrorKind::InvalidOperation,"nonliteral hook value: pass it through a quoted VWT_* environment variable instead"));}minijinja::escape_formatter(out,state,v)});
    }
    let err = |e: Error| {
        fail(
            e.range(),
            &format!(
                "{}: {}",
                e.kind(),
                e.detail().unwrap_or("template evaluation failed")
            ),
        )
    };
    let template = env.template_from_str(source).map_err(err)?;
    let mut result = Buffer(Vec::new());
    template
        .render_captured_to(Serde(vars), &mut result)
        .map_err(err)?;
    String::from_utf8(result.0).map_err(|_| fail(None, "invalid UTF-8 output"))
}
