#![deny(unsafe_code)]
use super::*;
use std::process::{Command, Stdio};

#[derive(Default)]
pub(in super::super) struct Formatter {
    pub(super) root: PathBuf,
    pub(super) recipe: Option<toml::Value>,
    trusted: Option<String>,
    pub(super) notice: Option<String>,
    confirmation: Option<(String, String, UiLang)>,
}
impl Formatter {
    pub(in super::super) fn confirm(&mut self, event: &Event) -> Option<String> {
        let (command, input, lang) = self.confirmation.as_mut()?;
        if let Event::Key(k) = event
            && k.kind == ratatui_crossterm::crossterm::event::KeyEventKind::Press
        {
            match k.code {
                K::Esc => {
                    let message = lang.tr("Formatter cancelled", "Форматирование отменено");
                    self.confirmation = None;
                    return Some(message.into());
                }
                K::Enter if input == command => {
                    let message = lang.tr(
                        "Formatter approved for this file. Save again to run.",
                        "Команда разрешена для файла. Сохраните ещё раз для запуска.",
                    );
                    self.trusted = Some(command.clone());
                    self.confirmation = None;
                    return Some(message.into());
                }
                K::Backspace => {
                    input.pop();
                }
                K::Char(c) if input.len() < command.len() => input.push(c),
                _ => {}
            }
        }
        Some(format!(
            "{} {command:?} (Enter / Esc): {input:?}",
            lang.tr(
                "Type exact formatter command",
                "Введите команду форматирования точно"
            )
        ))
    }
    pub(super) fn format(
        &mut self,
        path: &std::path::Path,
        text: &str,
        lang: UiLang,
    ) -> Result<Option<String>> {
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
        if cmd.chars().count() > 4096 || cmd.chars().any(char::is_control) {
            self.notice = Some(
                lang.tr(
                    "Untrusted formatter skipped: invalid command",
                    "Недоверенная команда пропущена: неверный формат",
                )
                .into(),
            );
            return Ok(Some(text.to_owned()));
        }
        let root = self.root.canonicalize()?;
        let file = match path.canonicalize() {
            Ok(p) => p,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && !path.is_symlink() => {
                parent(path)?.canonicalize()?.join(
                    path.file_name()
                        .ok_or_else(|| anyhow::anyhow!("Missing filename"))?,
                )
            }
            Err(e) => return Err(e.into()),
        };
        let relative = file.strip_prefix(&root)?;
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
            self.confirmation = Some((cmd.into(), String::new(), lang));
            self.notice = Some(format!(
                "{} {cmd:?} (Enter / Esc)",
                lang.tr(
                    "Untrusted formatter skipped. Type exact command:",
                    "Недоверенная команда пропущена. Введите команду точно:"
                )
            ));
            // A matched but unapproved recipe also suppresses built-in JSON formatting.
            return Ok(Some(text.to_owned()));
        }
        let mut args = arguments(cmd)
            .filter(|a| !a.is_empty())
            .ok_or_else(|| anyhow::anyhow!("Invalid formatter arguments"))?;
        let program = std::path::Path::new(&args[0]);
        ensure!(!args[0].contains("${"), "Invalid formatter executable");
        if program.components().count() > 1
            && (!program.is_absolute() || program.starts_with(&root))
        {
            let resolved = root.join(program).canonicalize()?;
            ensure!(resolved.starts_with(&root), "Formatter outside workspace");
            args[0] = resolved
                .to_str()
                .ok_or_else(|| anyhow::anyhow!("Invalid formatter path"))?
                .to_owned();
        }
        let executable = args[0].trim_end_matches(['.', ' ']).to_ascii_lowercase();
        ensure!(
            !executable.ends_with(".cmd") && !executable.ends_with(".bat"),
            lang.tr(
                "Batch formatters are not allowed",
                "Пакетные команды запрещены"
            )
        );
        for arg in &mut args[1..] {
            // Split the template, never rescan substituted filenames as templates.
            *arg = arg
                .split("${file}")
                .map(|part| part.replace("${relativeFile}", &relative.to_string_lossy()))
                .collect::<Vec<_>>()
                .join(&file.to_string_lossy());
            ensure!(
                !matches!(
                    arg.split_once("=").map_or(arg.as_str(), |v| v.0),
                    "-w" | "--write"
                ),
                lang.tr(
                    "In-place formatting (--write) is not allowed",
                    "Форматирование с записью в файл (--write) запрещено"
                )
            );
        }
        let formatted = run(&args, &root, text, std::time::Duration::from_secs(10))?;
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

fn run(
    args: &[String],
    root: &std::path::Path,
    text: &str,
    timeout: std::time::Duration,
) -> Result<String> {
    use std::{
        io::Read,
        thread,
        time::{Duration, Instant},
    };
    const CAP: usize = 512 * 1024;
    let mut child = Command::new(&args[0])
        .args(&args[1..])
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let start = Instant::now();
    let mut input = child.stdin.take().unwrap();
    let output = child.stdout.take().unwrap();
    let bytes = text.as_bytes().to_vec();
    let writer = thread::spawn(move || input.write_all(&bytes));
    let reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        output
            .take((CAP + 1) as u64)
            .read_to_end(&mut bytes)
            .map(|_| bytes)
    });
    // A descendant can inherit the pipes: never join a blocked thread on timeout.
    let result = (|| -> Result<_> {
        let mut reader = Some(reader);
        let mut out = None;
        loop {
            ensure!(start.elapsed() < timeout, "Formatter timed out");
            if reader.as_ref().is_some_and(|r| r.is_finished()) {
                let bytes = reader
                    .take()
                    .unwrap()
                    .join()
                    .map_err(|_| anyhow::anyhow!("Formatter output failed"))??;
                ensure!(bytes.len() <= CAP, "Formatter output exceeds 512 KiB");
                out = Some(bytes);
            }
            if let Some(status) = child.try_wait()?
                && writer.is_finished()
                && let Some(bytes) = out.take()
            {
                ensure!(status.success(), "Formatter failed: {status}");
                writer
                    .join()
                    .map_err(|_| anyhow::anyhow!("Formatter input failed"))??;
                return Ok(String::from_utf8(bytes)?);
            }
            thread::sleep(Duration::from_millis(5));
        }
    })();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}
#[cfg(unix)]
#[test]
fn bounded_formatter() {
    use std::time::Duration;
    let root = std::path::Path::new(".");
    assert!(
        run(
            &["sleep".into(), "2".into()],
            root,
            "",
            Duration::from_millis(50)
        )
        .unwrap_err()
        .to_string()
        .contains("timed out")
    );
    assert!(
        run(&["yes".into()], root, "", Duration::from_secs(2))
            .unwrap_err()
            .to_string()
            .contains("512 KiB")
    );
}

#[cfg(unix)]
#[test]
fn workspace_arguments_and_refusals() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("project");
    std::fs::create_dir(&root)?;
    let path = root.join("test file.rs");
    std::fs::write(&path, "old")?;
    let recipe = |cmd: &str| {
        let mut f = Formatter {
            root: root.clone(),
            trusted: Some(cmd.into()),
            ..Default::default()
        };
        f.recipe = Some(toml::Value::Table(toml::Table::from_iter([(
            "command".into(),
            cmd.into(),
        )])));
        f
    };
    let mut f = recipe("printf %s:%s ${file} ${relativeFile}");
    assert_eq!(
        f.format(&path, "", UiLang::En)?.unwrap(),
        format!("{}:test file.rs", path.canonicalize()?.display())
    );
    for cmd in ["fmt --write=true", "fmt -w", "fmt.BAT", "fmt.CmD"] {
        assert!(
            recipe(cmd)
                .format(&path, "", UiLang::Ru)
                .unwrap_err()
                .to_string()
                .contains("запрещен")
        );
    }
    std::os::unix::fs::symlink(tmp.path(), root.join("outside"))?;
    assert!(
        f.format(&root.join("outside/new.rs"), "", UiLang::En)
            .is_err()
    );
    Ok(())
}
