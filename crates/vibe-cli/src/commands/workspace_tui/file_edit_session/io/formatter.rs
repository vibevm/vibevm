#![deny(unsafe_code)]
use super::*;
use std::process::{Command, Stdio};

#[derive(Default)]
pub(in super::super) struct Formatter {
    pub(super) root: PathBuf,
    pub(super) recipe: Option<toml::Value>,
    trusted: Option<String>,
    confirmation: Option<(String, String)>,
}
impl Formatter {
    pub(in super::super) fn confirm(&mut self, event: &Event) -> Option<String> {
        let (command, input) = self.confirmation.as_mut()?;
        if let Event::Key(k) = event
            && k.kind == ratatui_crossterm::crossterm::event::KeyEventKind::Press
        {
            match k.code {
                K::Esc => {
                    self.confirmation = None;
                    return Some("Formatter cancelled".into());
                }
                K::Enter if input == command => {
                    self.trusted = Some(command.clone());
                    self.confirmation = None;
                    return Some("Formatter approved for this file. Save again to run.".into());
                }
                K::Backspace => {
                    input.pop();
                }
                K::Char(c) if input.len() < command.len() => input.push(c),
                _ => {}
            }
        }
        Some(format!(
            "Type exact formatter command {command:?} then Enter (Esc cancels): {input:?}"
        ))
    }
    pub(super) fn format(&mut self, path: &std::path::Path, text: &str) -> Result<Option<String>> {
        let Some(recipe) = &self.recipe else {
            return Ok(None);
        };
        let Some(cmd) = recipe
            .get("command")
            .and_then(toml::Value::as_str)
            .filter(|s| !s.trim().is_empty())
        else {
            return Ok(None);
        };
        ensure!(
            cmd.chars().count() <= 4096 && !cmd.chars().any(char::is_control),
            "Invalid formatter command"
        );
        let args = arguments(cmd).ok_or_else(|| anyhow::anyhow!("Invalid formatter arguments"))?;
        ensure!(
            !args.is_empty()
                && !args
                    .iter()
                    .any(|a| matches!(a.split('=').next(), Some("-w" | "--write"))),
            "In-place formatting is not allowed"
        );
        let relative = path.strip_prefix(&self.root)?;
        if let Some(globs) = recipe.get("globs") {
            let list = globs
                .as_array()
                .filter(|v| v.len() <= 32)
                .ok_or_else(|| anyhow::anyhow!("Invalid formatter globs"))?;
            let mut matched = false;
            for pattern in list {
                let pattern = pattern
                    .as_str()
                    .filter(|v| v.chars().count() <= 512)
                    .ok_or_else(|| anyhow::anyhow!("Invalid formatter glob"))?;
                matched |= glob(pattern, &relative.to_string_lossy().replace("\\", "/"));
            }
            if !matched {
                return Ok(None);
            }
        } else if !matches!(
            path.extension().and_then(|v| v.to_str()),
            Some(
                "rs" | "json"
                    | "js"
                    | "jsx"
                    | "ts"
                    | "tsx"
                    | "html"
                    | "css"
                    | "xml"
                    | "yaml"
                    | "yml"
                    | "py"
                    | "go"
                    | "c"
                    | "cpp"
                    | "h"
                    | "java"
                    | "toml"
                    | "md"
            )
        ) {
            return Ok(None);
        }
        if self.trusted.as_deref() != Some(cmd) {
            self.confirmation = Some((cmd.into(), String::new()));
            anyhow::bail!("Type exact formatter command {cmd:?} then Enter (Esc cancels)");
        }
        let mut child = Command::new(&args[0])
            .args(&args[1..])
            .current_dir(&self.root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut input = child.stdin.take().unwrap();
        let output = std::thread::scope(|scope| -> Result<_> {
            let write = scope.spawn(move || input.write_all(text.as_bytes()));
            let result = child.wait_with_output()?;
            write
                .join()
                .map_err(|_| anyhow::anyhow!("Formatter input failed"))??;
            Ok(result)
        })?;
        ensure!(
            output.status.success(),
            "Formatter failed: {}",
            output.status
        );
        let formatted = String::from_utf8(output.stdout)?;
        ensure!(
            text.trim().is_empty() || !formatted.trim().is_empty(),
            "Formatter discarded input"
        );
        Ok(Some(formatted.replace("\r\n", "\n")))
    }
}

// Match path segments without recursive backtracking; ** spans directories.
fn glob(pattern: &str, path: &str) -> bool {
    fn matches<T: PartialEq>(
        pattern: &[T],
        text: &[T],
        star: T,
        single: impl Fn(&T, &T) -> bool,
    ) -> bool {
        let mut row = vec![false; text.len() + 1];
        row[0] = true;
        for p in pattern {
            if *p == star {
                for i in 1..row.len() {
                    row[i] |= row[i - 1];
                }
            } else {
                for i in (1..row.len()).rev() {
                    row[i] = row[i - 1] && single(p, &text[i - 1]);
                }
                row[0] = false;
            }
        }
        row[text.len()]
    }
    let parts = path.split("/").collect::<Vec<_>>();
    let patterns = pattern.split("/").collect::<Vec<_>>();
    matches(&patterns, &parts, "**", |pattern, part| {
        matches(
            &pattern.chars().collect::<Vec<_>>(),
            &part.chars().collect::<Vec<_>>(),
            '*',
            |p, c| *p == '?' || p == c,
        )
    })
}
#[test]
fn matching() {
    assert!(glob("**/*.rs", "src/main.rs"));
    assert!(glob("**/*.rs", "main.rs"));
    assert!(!glob("*.rs", "main.js"));
}

// Direct argv only: no shell expansion, redirects or interpolation.
fn arguments(cmd: &str) -> Option<Vec<String>> {
    let mut args = Vec::new();
    let mut arg = None::<String>;
    let mut quote = None;
    let mut chars = cmd.chars().peekable();
    while let Some(c) = chars.next() {
        if quote == Some(c) {
            quote = None;
            continue;
        }
        if quote.is_none() && c.is_whitespace() {
            if let Some(v) = arg.take() {
                args.push(v);
            }
            continue;
        }
        let word = arg.get_or_insert_with(String::new);
        if quote.is_none() && matches!(c, '"' | '\'') {
            quote = Some(c);
            continue;
        }
        if c == '\\'
            && quote != Some('\'')
            && chars.peek().is_some_and(|c| matches!(c, '"' | '\\' | ' '))
        {
            word.push(chars.next()?);
        } else {
            word.push(c);
        }
    }
    if let Some(v) = arg {
        args.push(v);
    }
    quote.is_none().then_some(args)
}
