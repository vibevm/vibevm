#![deny(unsafe_code)]
mod expression;
pub use expression::{Expression, ExpressionError};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Rank {
    #[default]
    Idle,
    Unknown,
    Working,
    Review,
    WaitingPage,
    Attention,
}
#[derive(Clone, Debug, Default)]
pub struct Agent {
    pub mark: String,
    pub quiet: bool,
    pub subagent: bool,
    pub rank: Rank,
    pub started: u64,
    pub finished: Option<u64>,
}
pub fn representative(agents: &[Agent]) -> Option<&Agent> {
    agents
        .iter()
        .filter(|a| !a.mark.trim().is_empty() && !a.quiet && !a.subagent)
        .max_by_key(|a| {
            (
                a.rank,
                a.finished.is_some(),
                a.finished.unwrap_or(a.started),
            )
        })
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Template {
    version: u8,
    facts_version: u8,
    #[serde(default)]
    variables: Vec<Variable>,
    #[serde(default)]
    definitions: BTreeMap<String, Node>,
    pub frame: Option<Frame>,
    pub root: Node,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    pub single_line: Option<bool>,
    pub status_lane: Option<bool>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Variable {
    name: String,
    value: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub element: String,
    #[serde(default)]
    pub props: BTreeMap<String, Value>,
    #[serde(default)]
    pub children: Vec<Node>,
}
fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .enumerate()
            .all(|(i, c)| c == b'_' || c.is_ascii_alphabetic() || i > 0 && c.is_ascii_digit())
}
fn element(s: &str) -> bool {
    identifier(s) && s.as_bytes()[0].is_ascii_uppercase() && !s.contains('_')
}
fn raw(n: &Node, count: &mut usize, depth: usize) -> Option<()> {
    *count += 1;
    if *count > 400 || depth > 24 || !element(&n.element) || n.props.len() > 32 {
        return None;
    }
    for (key, v) in &n.props {
        if !identifier(key) || v.is_object() || v.is_array() {
            return None;
        }
        if let Some(s) = v.as_str() {
            if s.chars().count() > 1024 {
                return None;
            }
            if let Some(expr) = s.strip_prefix('=') {
                Expression::compile(expr).ok()?;
            }
        }
    }
    for c in &n.children {
        raw(c, count, depth + 1)?;
    }
    Some(())
}
impl Template {
    /// None selects the built-in layout.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > 65536 {
            return None;
        }
        let t: Self = serde_json::from_slice(bytes).ok()?;
        if t.version != 1 || t.facts_version != 1 || t.variables.len() > 100 {
            return None;
        }
        for v in &t.variables {
            if !identifier(&v.name) || v.value.chars().count() > 1024 {
                return None;
            }
            Expression::compile(v.value.strip_prefix('=').unwrap_or(&v.value)).ok()?;
        }
        let mut count = 0;
        raw(&t.root, &mut count, 1)?;
        for (name, node) in &t.definitions {
            if !element(name) {
                return None;
            }
            raw(node, &mut count, 1)?;
            t.expand(node, &mut 0, 1, 1)?;
        }
        t.expand(&t.root, &mut 0, 1, 0)?;
        Some(t)
    }
    fn expand(&self, n: &Node, count: &mut usize, depth: usize, chain: usize) -> Option<()> {
        if depth > 24 || chain > 8 || *count >= 2000 {
            return None;
        }
        if let Some(sub) = self.definitions.get(&n.element) {
            self.expand(sub, count, depth, chain + 1)?
        } else {
            *count += 1;
        }
        for child in &n.children {
            self.expand(child, count, depth + 1, chain)?;
        }
        Some(())
    }
    /// Compact text projection for single-line hosts; unknown elements fall back to the built-in row.
    pub fn render_text(&self, facts: Value) -> Option<String> {
        fn visit(t: &Template, n: &Node, f: &Value, out: &mut String) -> Option<()> {
            if let Some(sub) = t.definitions.get(&n.element) {
                visit(t, sub, f, out)?
            } else {
                match n.element.as_str() {
                    "Text" | "Badge" => {
                        let s = n.props.get("text")?.as_str()?;
                        let value = if let Some(e) = s.strip_prefix('=') {
                            Expression::compile(e)
                                .ok()?
                                .evaluate(f)
                                .as_str()?
                                .to_owned()
                        } else {
                            s.into()
                        };
                        if !out.is_empty() {
                            out.push(' ')
                        }
                        out.push_str(&value);
                        if out.len() > 4096 {
                            return None;
                        }
                    }
                    "Row" | "Card" => (),
                    _ => return None,
                }
            }
            for child in &n.children {
                visit(t, child, f, out)?
            }
            Some(())
        }
        let mut out = String::new();
        visit(self, &self.root, &self.facts(facts)?, &mut out)?;
        (!out.trim().is_empty()).then_some(out)
    }
    pub fn facts(&self, mut facts: Value) -> Option<Value> {
        for v in &self.variables {
            let expr = Expression::compile(v.value.strip_prefix('=').unwrap_or(&v.value)).ok()?;
            let result = expr.evaluate(&facts);
            facts.as_object_mut()?.insert(v.name.clone(), result);
        }
        Some(facts)
    }
}
