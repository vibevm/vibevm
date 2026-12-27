#![deny(unsafe_code)]
use super::*;
mod launch;
use launch::run;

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
                "Trust this command · Type exact formatter command",
                "Доверять этой команде · Введите команду форматирования точно"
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
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && !path.is_symlink() => path
                .parent()
                .and_then(|p| p.canonicalize().ok())
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "{}: {}",
                        lang.tr("Cannot resolve file", "Не удалось определить путь к файлу"),
                        diagnostic(path)
                    )
                })?
                .join(
                    path.file_name()
                        .ok_or_else(|| anyhow::anyhow!("Missing filename"))?,
                ),
            Err(_) if path.is_symlink() => anyhow::bail!(
                "{}: {}",
                lang.tr(
                    "Cannot format a symlink to a missing file",
                    "Нельзя отформатировать ссылку на несуществующий файл"
                ),
                diagnostic(path)
            ),
            Err(_) => anyhow::bail!(
                "{}: {}",
                lang.tr("Cannot resolve file", "Не удалось определить путь к файлу"),
                diagnostic(path)
            ),
        };
        let relative = file.strip_prefix(&root).map_err(|_| {
            anyhow::anyhow!(
                "{}: {}",
                lang.tr(
                    "Cannot format a file linked outside the worktree",
                    "Нельзя отформатировать файл, связанный за пределами рабочего дерева"
                ),
                diagnostic(path)
            )
        })?;
        let relative = relative.to_string_lossy();
        #[cfg(windows)]
        let relative = relative.replace("\\", "/");
        if let Some(globs) = recipe.get("globs") {
            let list = globs
                .as_array()
                .filter(|v| v.len() <= 32)
                .ok_or_else(|| anyhow::anyhow!("Invalid formatter globs"))?;
            let mut matched = false;
            for pattern in list {
                let pattern = pattern
                    .as_str()
                    .filter(|v| !v.is_empty() && v.chars().count() <= 512)
                    .ok_or_else(|| anyhow::anyhow!("Invalid formatter glob"))?;
                matched |= glob(pattern, &relative);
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
            let notice = lang.tr(
                "Not formatted: command not trusted · View",
                "Не отформатировано: команда не доверена · Посмотреть",
            );
            let changed = if self.trusted.is_some() {
                lang.tr(
                    " · Command changed since last trust",
                    " · Команда изменилась после последнего доверия",
                )
            } else {
                ""
            };
            self.notice = Some(format!(
                "{notice}{changed} · {} {cmd:?} (Enter / Esc)",
                lang.tr("Trust this command", "Доверять этой команде")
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
                "`.cmd` and `.bat` files are not launched — specify `.exe`",
                "Файлы `.cmd` и `.bat` не запускаем — укажите `.exe`"
            )
        );
        for arg in &mut args[1..] {
            // Split the template, never rescan substituted filenames as templates.
            *arg = arg
                .split("${file}")
                .map(|part| part.replace("${relativeFile}", &relative))
                .collect::<Vec<_>>()
                .join(&file.to_string_lossy());
            ensure!(
                !matches!(
                    arg.split_once("=").map_or(arg.as_str(), |v| v.0),
                    "-w" | "--write"
                ),
                lang.tr(
                    "Formatter command must read `stdin` and write `stdout`",
                    "Нужна команда форматирования, читающая `stdin` и пишущая `stdout`"
                )
            );
        }
        let formatted = run(&args, &root, text, std::time::Duration::from_secs(10), lang)?;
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
#[cfg(test)]
mod prefs_effects_tests {
    use super::*;
    use crate::{
        cli::{AgentModeArg, PrefsArgs, PrefsSetArgs, PrefsSubcommand},
        commands::{prefs, workspace_tui::prefs_effects_tests::World},
        output,
    };
    use ratatui_crossterm::crossterm::event::{KeyEvent, KeyModifiers};

    // witness: SET-REPO-EDITOR-FORMATTER
    #[test]
    fn personal_recipe_requires_its_exact_command() {
        World::run(|w| {
            let ctx = output::Context::from_flags(true, false, None, false, AgentModeArg::Auto);
            let path = w.0.join("sample.rs");
            std::fs::write(&path, "sample").unwrap();
            let key = |code| Event::Key(KeyEvent::new(code, KeyModifiers::NONE));
            for command in ["fmt-alpha", "fmt-beta"] {
                let args = PrefsSetArgs {
                    key: "agents.repo.editor_formatter".into(),
                    value: format!("{{command='{command}',globs=['*.rs']}}"),
                    layer: Some("L3".into()),
                    path: w.0.clone(),
                };
                prefs::run(
                    &ctx,
                    PrefsArgs {
                        command: Some(PrefsSubcommand::Set(args)),
                    },
                    true,
                )
                .unwrap();
                let mut formatter = Options::load(&w.0).formatter;
                assert_eq!(
                    formatter
                        .format(&path, "sample", UiLang::En)
                        .unwrap()
                        .as_deref(),
                    Some("sample")
                );
                let prompt = formatter.confirm(&key(K::Enter)).unwrap();
                assert!(prompt.contains(&format!("{command:?}")), "{prompt}");
                for c in command.chars() {
                    formatter.confirm(&key(K::Char(c))).unwrap();
                }
                assert_eq!(
                    formatter.confirm(&key(K::Enter)).as_deref(),
                    Some("Formatter approved for this file. Save again to run.")
                );
                assert!(formatter.confirm(&key(K::Enter)).is_none());
            }
        });
    }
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
        if !cfg!(windows)
            && c == '\\'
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

fn diagnostic(path: &std::path::Path) -> String {
    path.to_string_lossy()
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect()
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
            Duration::from_millis(50),
            UiLang::En
        )
        .unwrap_err()
        .to_string()
        .contains("exceeded 10 seconds")
    );
    assert!(
        run(
            &["yes".into()],
            root,
            "",
            Duration::from_secs(2),
            UiLang::En
        )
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
                .contains(if cmd.contains("fmt.") {
                    "не запускаем"
                } else {
                    "читающая"
                })
        );
    }
    std::os::unix::fs::symlink(tmp.path(), root.join("outside"))?;
    assert!(
        f.format(&root.join("outside/new.rs"), "", UiLang::En)
            .is_err()
    );
    let missing = root.join("missing.rs");
    std::os::unix::fs::symlink(root.join("gone"), &missing)?;
    for (lang, dangling, escape) in [
        (UiLang::En, "missing file", "outside the worktree"),
        (
            UiLang::Ru,
            "несуществующий файл",
            "за пределами рабочего дерева",
        ),
    ] {
        assert!(
            f.format(&missing, "", lang)
                .unwrap_err()
                .to_string()
                .contains(dangling)
        );
        assert!(
            f.format(&root.join("outside/new.rs"), "", lang)
                .unwrap_err()
                .to_string()
                .contains(escape)
        );
    }
    Ok(())
}
