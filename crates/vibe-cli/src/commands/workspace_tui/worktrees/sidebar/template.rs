#![deny(unsafe_code)]
use serde_json::Value;
use std::collections::HashMap;
use vibe_wt::cards::{Expression, Node, Template};

#[derive(Default)]
pub(super) struct Cache {
    source: Option<Vec<u8>>,
    plan: Option<Plan>,
    #[cfg(test)]
    compilations: usize,
}
impl Cache {
    pub(super) fn load(&mut self, source: Option<Vec<u8>>) {
        let source = source.filter(|s| s.len() <= 65536);
        if self.source == source {
            return;
        }
        self.source = source;
        self.plan = self.source.as_deref().and_then(|bytes| {
            #[cfg(test)]
            {
                self.compilations += 1;
            }
            Plan::compile(bytes)
        });
    }
    pub(super) fn as_ref(&self) -> Option<&Plan> {
        self.plan.as_ref()
    }
}

// The shared validator checks all structural bounds and expression syntax but
// keeps variables and definitions private. Project only validated templates.
#[derive(serde::Deserialize)]
struct Projection {
    #[serde(default)]
    variables: Vec<Variable>,
    #[serde(default)]
    definitions: HashMap<String, Node>,
}
#[derive(serde::Deserialize)]
struct Variable {
    name: String,
    value: String,
}

enum Text {
    Literal(String),
    Dynamic(usize),
}
#[derive(Default)]
pub(super) struct Plan {
    expressions: Vec<Expression>,
    variables: Vec<(String, usize)>,
    text: Vec<Text>,
}
impl Plan {
    fn compile(bytes: &[u8]) -> Option<Self> {
        let template = Template::parse(bytes)?;
        let projection: Projection = serde_json::from_slice(bytes).ok()?;
        let mut plan = Self::default();
        let mut indices = HashMap::new();
        let mut intern = |source: &str| {
            if let Some(index) = indices.get(source) {
                return Some(*index);
            }
            let index = plan.expressions.len();
            plan.expressions.push(Expression::compile(source).ok()?);
            indices.insert(source.to_owned(), index);
            Some(index)
        };
        for v in projection.variables {
            let index = intern(v.value.strip_prefix('=').unwrap_or(&v.value))?;
            plan.variables.push((v.name, index));
        }
        let mut stack = vec![&template.root];
        while let Some(node) = stack.pop() {
            stack.extend(node.children.iter().rev());
            if let Some(sub) = projection.definitions.get(&node.element) {
                stack.push(sub);
                continue;
            }
            match node.element.as_str() {
                "Text" | "Badge" => {
                    let text = node.props.get("text")?.as_str()?;
                    plan.text.push(match text.strip_prefix('=') {
                        Some(source) => Text::Dynamic(intern(source)?),
                        None => Text::Literal(text.to_owned()),
                    });
                }
                "Row" | "Card" => (),
                _ => return None,
            }
        }
        Some(plan)
    }
    pub(super) fn render_text(&self, mut facts: Value) -> Option<String> {
        for (name, index) in &self.variables {
            let value = self.expressions[*index].evaluate(&facts);
            facts.as_object_mut()?.insert(name.clone(), value);
        }
        let mut out = String::new();
        for text in &self.text {
            if !out.is_empty() {
                out.push(' ');
            }
            match text {
                Text::Literal(s) => out.push_str(s),
                Text::Dynamic(i) => out.push_str(self.expressions[*i].evaluate(&facts).as_str()?),
            }
            if out.len() > 4096 {
                return None;
            }
        }
        (!out.trim().is_empty()).then_some(out)
    }
}

#[test]
fn reuse_plan_across_frames_and_invalidate_on_change() {
    let mut cache = Cache::default();
    let source = r#"{"version":1,"facts_version":1,"variables":[{"name":"x","value":"upper(title)"}],"definitions":{"Label":{"element":"Text","props":{"text":"=x"}}},"root":{"element":"Row","children":[{"element":"Label"},{"element":"Badge","props":{"text":"=x"}}]}}"#;
    for i in 0..8 {
        cache.load(Some(source.as_bytes().to_vec()));
        let plan = cache.as_ref().unwrap();
        assert_eq!(plan.expressions.len(), 2);
        assert_eq!(
            plan.render_text(serde_json::json!({"title":format!("a{i}")}))
                .unwrap(),
            format!("A{i} A{i}")
        );
    }
    assert_eq!(cache.compilations, 1);
    cache.load(Some(source.replace("upper", "lower").into_bytes()));
    assert_eq!(cache.compilations, 2);
    assert_eq!(
        cache
            .as_ref()
            .unwrap()
            .render_text(serde_json::json!({"title":"B"}))
            .unwrap(),
        "b b"
    );
    cache.load(Some(source.replace("upper", "invalid").into_bytes()));
    assert!(cache.as_ref().is_none());
}
