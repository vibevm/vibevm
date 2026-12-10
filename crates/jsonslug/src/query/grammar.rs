//! Parse only complete expressions; the rest belong to the isolated evaluator.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use super::lexer::Cursor;
use serde_json::Value;
pub(super) enum Ast {
    Path(Vec<String>),
    Summary(String, bool),
    Select(String, Vec<String>, Op, Value),
    Search(String, String, i64),
    Change(Vec<String>, Change),
}
pub(super) enum Change {
    Set(Value),
    Patch(Value),
    Del,
}
#[derive(Copy, Clone)]
pub(super) enum Op {
    Eq,
    Ne,
    Lt,
    Gt,
    Contains,
    Starts,
}
impl Op {
    pub fn word(self) -> &'static str {
        match self {
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Lt => "<",
            Self::Gt => ">",
            Self::Contains => "contains",
            Self::Starts => "startswith",
        }
    }
}
pub(super) fn parse(text: &str) -> Option<Ast> {
    let mut c = Cursor(text);
    let ast = if c.0.trim_start().starts_with('.') {
        let path = c.path()?;
        if c.eat("[]") {
            let [col] = path.as_slice() else { return None };
            for t in ["|", "select", "("] {
                c.eat(t).then_some(())?;
            }
            let field = c.path()?;
            if field.is_empty() {
                return None;
            }
            let pipe = c.eat("|");
            let op = [Op::Eq, Op::Ne, Op::Lt, Op::Gt, Op::Contains, Op::Starts]
                .into_iter()
                .find(|o| c.eat(o.word()))?;
            if pipe && !matches!(op, Op::Contains | Op::Starts) {
                return None;
            }
            let par = c.eat("(");
            let lit = c.json()?;
            if par {
                c.eat(")").then_some(())?;
            }
            c.eat(")").then_some(())?;
            Ast::Select(col.clone(), field, op, lit)
        } else if c.eat("|") {
            let [col] = path.as_slice() else { return None };
            Ast::Summary(
                col.clone(),
                match c.ident()? {
                    "keys" => true,
                    "length" => false,
                    _ => return None,
                },
            )
        } else {
            Ast::Path(path)
        }
    } else {
        let fun = c.ident()?;
        c.eat("(").then_some(())?;
        let a = if fun == "search" {
            let name = c.key()?;
            c.eat(",").then_some(())?;
            let q = c.json()?.as_str()?.to_owned();
            c.eat(",").then_some(())?;
            Ast::Search(name, q, c.json()?.as_i64()?)
        } else {
            let p = c.path()?;
            let change = match fun {
                "del" => Change::Del,
                "set" | "patch" => {
                    c.eat(",").then_some(())?;
                    let v = c.json()?;
                    if fun == "set" {
                        Change::Set(v)
                    } else {
                        Change::Patch(v)
                    }
                }
                _ => return None,
            };
            Ast::Change(p, change)
        };
        c.eat(")").then_some(())?;
        a
    };
    c.0.trim().is_empty().then_some(ast)
}
