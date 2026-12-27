#![deny(unsafe_code)]
use std::collections::BTreeMap;
#[derive(Default)]
pub struct Drafts {
    pub target: String,
    pub model: String,
    pub effort: String,
    pub prompts: BTreeMap<String, String>,
}
pub struct Model<'a> {
    pub name: &'a str,
    pub default: bool,
    pub runnable: bool,
    pub efforts: &'a [&'a str],
}
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Unsupported,
    EmptyPrompt,
    NoModel,
}
pub struct Prepared {
    pub model: String,
    pub effort: Option<String>,
    pub prompt: String,
    pub fallback: bool,
}
impl Drafts {
    pub fn change_target(&mut self, new: &str) {
        if self.target != new {
            self.target = new.into();
            self.model.clear();
            self.effort.clear()
        }
    }
    pub fn prepare(
        &self,
        targets: &[&str],
        models: &[Model<'_>],
        age_hours: u64,
        kind: &str,
        variables: &[(&str, &str)],
    ) -> Result<Prepared, Error> {
        if !targets.contains(&self.target.as_str()) || self.target.is_empty() {
            return Err(Error::Unsupported);
        }
        let template = self
            .prompts
            .get(kind)
            .filter(|s| !s.trim().is_empty())
            .ok_or(Error::EmptyPrompt)?;
        let known = models.iter().find(|m| m.name == self.model);
        let selected = known
            .filter(|m| m.runnable)
            .or_else(|| models.iter().find(|m| m.default && m.runnable))
            .or_else(|| models.iter().find(|m| m.runnable));
        let name = if known.is_none() && age_hours > 24 && !self.model.is_empty() {
            self.model.as_str()
        } else {
            selected.ok_or(Error::NoModel)?.name
        };
        let mut prompt = String::new();
        let mut rest = template.as_str();
        while let Some((before, after)) = rest.split_once("{{") {
            let Some((key, tail)) = after.split_once("}}") else {
                break;
            };
            prompt += before;
            if let Some((_, value)) = variables.iter().find(|(k, _)| *k == key.trim()) {
                prompt += value
            } else {
                prompt += &format!("{{{{{key}}}}}")
            }
            rest = tail
        }
        prompt += rest;
        Ok(Prepared {
            model: name.into(),
            effort: selected
                .filter(|m| m.name == name && m.efforts.contains(&self.effort.as_str()))
                .map(|_| self.effort.clone()),
            fallback: !self.model.is_empty() && self.model != name,
            prompt,
        })
    }
}
pub fn patch(files: &[(&str, &str)], review: bool) -> String {
    let max = if review { 4000 } else { 6000 };
    let mut result = String::new();
    for (path, diff) in files {
        let lower = path.to_ascii_lowercase();
        if [
            ".env",
            "secret",
            "credential",
            ".pem",
            ".key",
            "id_rsa",
            ".p12",
            ".npmrc",
            ".git/",
        ]
        .iter()
        .any(|k| lower.contains(k))
            || diff.contains("PRIVATE KEY")
        {
            continue;
        }
        result.push_str(&format!("[path] {path}\n"));
        for line in diff.lines() {
            if result.len() >= max {
                break;
            }
            let l = line.to_ascii_lowercase();
            if [
                "token",
                "password",
                "passwd",
                "secret",
                "authorization",
                "api_key",
                "apikey",
                "api-key",
                "ghp_",
                "github_pat_",
                "glpat-",
                "sk-",
                "bearer ",
            ]
            .iter()
            .any(|k| l.contains(k))
            {
                result += "[redacted]\n"
            } else {
                result += line;
                result.push('\n')
            }
        }
        if result.len() >= max {
            break;
        }
    }
    result.truncate(result.floor_char_boundary(max.min(result.len())));
    result
}
pub fn clean(raw: &str, review: bool) -> (String, String) {
    let mut text = raw.to_owned();
    for (start, end) in [("<think>", "</think>"), ("◁think▷", "◁/think▷")] {
        while let Some(i) = text.find(start) {
            let j = text[i..]
                .find(end)
                .map_or(text.len(), |j| i + j + end.len());
            text.replace_range(i..j, "")
        }
    }
    let mut rows = text.lines().map(str::trim).filter(|s| {
        !s.starts_with("```")
            && !s.starts_with("> Auto routed to")
            && !s.starts_with("[Tokens]")
            && !s.to_ascii_lowercase().starts_with("co-authored-by:")
            && !matches!(*s, "generating" | "thinking")
    });
    let title = rows
        .find(|s| !s.is_empty())
        .unwrap_or("Update project files")
        .trim_start_matches("Title: ")
        .chars()
        .take(if review { 64 } else { 72 })
        .collect();
    let body = rows.collect::<Vec<_>>().join("\n");
    (
        title,
        body.trim()
            .trim_start_matches("Body: ")
            .chars()
            .take(8192)
            .collect(),
    )
}

// Resolve the target before applying its pinned model and effort. A target-only
// replacement must never inherit model settings from a different provider.
impl<'de> serde::Deserialize<'de> for Drafts {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Default, serde::Deserialize)]
        #[serde(default)]
        struct Settings {
            target: String,
            model: String,
            effort: String,
            prompts: BTreeMap<String, String>,
        }
        let saved = Settings::deserialize(d)?;
        let mut recipe = Self::default();
        recipe.change_target(&saved.target);
        recipe.model = saved.model;
        recipe.effort = saved.effort;
        recipe.prompts = saved.prompts;
        Ok(recipe)
    }
}

pub(super) fn preview_patch(
    repo: &crate::RepoContext,
    root: &std::path::Path,
    base: &str,
    review: bool,
) -> String {
    let range = format!("refs/heads/{base}...HEAD");
    let source = if review { range.as_str() } else { "--cached" };
    let diff = |extra: &[&str]| {
        let mut args = vec![
            "--literal-pathspecs",
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            "--no-color",
            source,
        ];
        args.extend_from_slice(extra);
        repo.git(root, &args)
            .ok()
            .filter(|o| o.success)
            .map(|o| o.stdout)
    };
    let Some(names) = diff(&["--name-only", "-z", "--"]) else {
        return String::new();
    };
    let mut out = String::new();
    let limit = if review { 4000 } else { 6000 };
    for name in names.split(|b| *b == 0).take(16) {
        let Ok(path) = std::str::from_utf8(name) else {
            continue;
        };
        if path.is_empty()
            || path.chars().any(char::is_control)
            || patch(&[(path, "")], review).is_empty()
        {
            continue;
        }
        if let Some(bytes) = diff(&["--", path]) {
            out.push_str(&patch(&[(path, &String::from_utf8_lossy(&bytes))], review));
            if out.len() >= limit {
                out.truncate(out.floor_char_boundary(limit));
                break;
            }
        }
    }
    out
}
