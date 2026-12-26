#![deny(unsafe_code)]
use serde_json::{Value, json};
use std::collections::BTreeSet;
#[derive(Debug, PartialEq, Eq)]
pub struct ExpressionError(pub String);
#[derive(Debug)]
pub struct Expression {
    pub domains: BTreeSet<String>,
    root: Term,
}
#[derive(Debug)]
enum Term {
    Literal(Value),
    Path(Vec<String>),
    Call(String, Vec<Term>),
}
struct Parser<'a> {
    s: &'a str,
    roots: BTreeSet<String>,
}
impl Expression {
    pub fn compile(s: &str) -> Result<Self, ExpressionError> {
        let bad = || ExpressionError(s.chars().take(40).collect());
        if s.chars().count() > 2048 {
            return Err(bad());
        }
        let mut p = Parser {
            s,
            roots: BTreeSet::new(),
        };
        let root = p.expr(0, 0).ok_or_else(bad)?;
        if !p.s.trim().is_empty() {
            return Err(bad());
        }
        Ok(Self {
            root,
            domains: p.roots,
        })
    }
    pub fn evaluate(&self, facts: &Value) -> Value {
        self.root.eval(facts)
    }
}
impl Parser<'_> {
    fn take(&mut self, v: &str) -> bool {
        self.s = self.s.trim_start();
        if let Some(rest) = self.s.strip_prefix(v) {
            self.s = rest;
            true
        } else {
            false
        }
    }
    fn name(&mut self) -> Option<String> {
        self.s = self.s.trim_start();
        let n = self
            .s
            .bytes()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == b'_')
            .count();
        let name = &self.s[..n];
        self.s = &self.s[n..];
        super::identifier(name).then(|| name.into())
    }
    fn expr(&mut self, min: usize, d: usize) -> Option<Term> {
        if d > 32 {
            return None;
        }
        let mut lhs = if self.take("(") {
            let t = self.expr(0, d + 1)?;
            self.take(")").then_some(t)?
        } else if self.take("!") {
            Term::Call("!".into(), vec![self.expr(8, d + 1)?])
        } else if self.take("-") {
            Term::Call("neg".into(), vec![self.expr(8, d + 1)?])
        } else {
            self.atom(d)?
        };
        let mut chain = 0;
        loop {
            self.s = self.s.trim_start();
            let Some((op, prec)) = [
                ("??", 2),
                ("||", 3),
                ("&&", 4),
                ("==", 5),
                ("!=", 5),
                ("<=", 6),
                (">=", 6),
                ("<", 6),
                (">", 6),
                ("+", 7),
                ("-", 7),
                ("?", 1),
            ]
            .into_iter()
            .find(|(op, _)| self.s.starts_with(op)) else {
                break;
            };
            if prec < min {
                break;
            }
            chain += 1;
            if chain > 128 {
                return None;
            }
            self.take(op);
            let mut args = vec![lhs];
            if op == "?" {
                args.push(self.expr(0, d + 1)?);
                if !self.take(":") {
                    return None;
                }
                args.push(self.expr(0, d + 1)?)
            } else {
                args.push(self.expr(prec + 1, d)?)
            }
            lhs = Term::Call(op.into(), args);
        }
        Some(lhs)
    }
    fn atom(&mut self, d: usize) -> Option<Term> {
        let c = self.s.chars().next()?;
        if c == '\'' || c == '"' {
            self.s = &self.s[1..];
            let mut text = String::new();
            let mut escaped = false;
            for (i, ch) in self.s.char_indices() {
                if escaped {
                    text.push(ch);
                    escaped = false
                } else if ch == '\\' {
                    escaped = true
                } else if ch == c {
                    self.s = &self.s[i + 1..];
                    return Some(Term::Literal(text.into()));
                } else {
                    text.push(ch)
                }
            }
            return None;
        }
        if c.is_ascii_digit() {
            let i = self
                .s
                .bytes()
                .take_while(|b| b.is_ascii_digit() || *b == b'.')
                .count();
            let n = serde_json::from_str(&self.s[..i]).ok()?;
            self.s = &self.s[i..];
            return Some(Term::Literal(n));
        }
        let name = self.name()?;
        if matches!(name.as_str(), "true" | "false" | "null") {
            return Some(Term::Literal(serde_json::from_str(&name).ok()?));
        }
        if self.take("(") {
            let mut args = vec![self.expr(0, d + 1)?];
            match name.as_str() {
                "len" | "trim" | "lower" | "upper" => (),
                "contains" if self.take(",") => args.push(self.expr(0, d + 1)?),
                _ => return None,
            }
            return self.take(")").then_some(Term::Call(name, args));
        }
        self.roots.insert(name.clone());
        let mut parts = vec![name];
        while self.take(".") {
            parts.push(self.name()?)
        }
        Some(Term::Path(parts))
    }
}
fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(_) | Value::Object(_) => String::new(),
        _ => v.to_string(),
    }
}
fn truth(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}
impl Term {
    fn eval(&self, facts: &Value) -> Value {
        let (op, args) = match self {
            Self::Literal(v) => return v.clone(),
            Self::Path(path) => {
                return path
                    .iter()
                    .try_fold(facts, |f, k| {
                        if matches!(k.as_str(), "__proto__" | "prototype" | "constructor") {
                            None
                        } else {
                            f.as_object()?.get(k)
                        }
                    })
                    .cloned()
                    .unwrap_or_default();
            }
            Self::Call(op, args) => (op.as_str(), args),
        };
        let a = args[0].eval(facts);
        let b = || args[1].eval(facts);
        let result = match op {
            "!" => (!truth(&a)).into(),
            "neg" => a.as_f64().map(|n| json!(-n)).unwrap_or_default(),
            "?" => args[if truth(&a) { 1 } else { 2 }].eval(facts),
            "??" if !a.is_null() => a,
            "||" if truth(&a) => a,
            "&&" if !truth(&a) => a,
            "??" | "||" | "&&" => b(),
            "trim" => text(&a).trim().into(),
            "lower" => text(&a).to_lowercase().into(),
            "upper" => text(&a).to_uppercase().into(),
            "len" => json!(match &a {
                Value::Array(v) => v.len(),
                Value::Object(v) => v.len(),
                Value::String(s) => s.chars().count(),
                _ => 0,
            }),
            "contains" => match &a {
                Value::Array(v) => v.contains(&b()).into(),
                _ => text(&a).contains(&text(&b())).into(),
            },
            _ => {
                let b = b();
                match (a.as_f64(), b.as_f64()) {
                    (Some(x), Some(y)) => match op {
                        "+" => json!(x + y),
                        "-" => json!(x - y),
                        "<" => json!(x < y),
                        ">" => json!(x > y),
                        "<=" => json!(x <= y),
                        ">=" => json!(x >= y),
                        "==" => json!(x == y),
                        _ => json!(x != y),
                    },
                    _ => match op {
                        "+" => Value::String(text(&a) + &text(&b)),
                        "==" => json!(a == b),
                        "!=" => json!(a != b),
                        _ => Value::Null,
                    },
                }
            }
        };
        if result.as_str().is_some_and(|s| s.len() > 65536) {
            Value::Null
        } else {
            result
        }
    }
}
