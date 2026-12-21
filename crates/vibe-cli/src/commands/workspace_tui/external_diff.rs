#![deny(unsafe_code)]
//! Run after terminal restoration. The child owns the terminal until it exits.
use super::{HistorySink, UiLang, editor_words, history};
use crate::commands::tree::tui::{
    settings::ui_prefs::read_external_diff_tool,
    ui::system::{
        hint_bar::HintEntry,
        modal::{ModalBlock, ModalButton, ModalKind, ModalSpec},
    },
};
use std::{
    ffi::OsString,
    fs::OpenOptions,
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
    process::Command,
};
use vibe_settings::{
    loader::{LayeredRaw, load_layer},
    resolver::resolve,
    schema::Schema,
};

#[derive(Clone, Debug)]
pub(crate) enum ExternalDiffSide {
    TempBytes {
        suggested_name: String,
        bytes: Vec<u8>,
    },
    WorktreeFile(PathBuf),
}

#[derive(Clone, Debug)]
pub(crate) struct ExternalDiffRequest {
    pub left: ExternalDiffSide,
    pub right: ExternalDiffSide,
    /// Ignored outside unit tests.
    pub command_override: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ExternalDiffOutcome {
    Completed { reloaded_right: Option<PathBuf> },
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub(crate) enum ExternalDiffError {
    #[error("Set vibe.diff.external-tool in user settings")]
    NotConfigured,
    #[error("Invalid vibe.diff.external-tool command")]
    InvalidCommand,
    #[error("External diff requires a terminal")]
    NotTerminal,
    #[error("Cannot prepare comparison files")]
    PrepareFailed,
    #[error("Cannot start the external diff tool")]
    SpawnFailed,
    #[error("External diff exited with status {0}")]
    ExitStatus(i32),
    #[error("External diff was interrupted")]
    Interrupted,
}
use ExternalDiffError as Error;

// Never use the tree loader's relative .vibe fallback when HOME is absent.
fn user_command() -> Result<Option<String>, Error> {
    let Some(dir) = vibe_core::settings::settings_dir().filter(|p| p.is_absolute()) else {
        return Ok(None);
    };
    let l1 = load_layer(&dir.join("settings.toml")).map_err(|_| Error::InvalidCommand)?;
    let prefs = resolve(
        LayeredRaw {
            l1,
            ..Default::default()
        },
        &Schema::new(),
        Default::default(),
        Default::default(),
    );
    Ok(read_external_diff_tool(&prefs))
}

impl ExternalDiffRequest {
    pub(crate) fn run(self, sink: &dyn HistorySink) -> Result<ExternalDiffOutcome, Error> {
        let cmd = if cfg!(test) && self.command_override.is_some() {
            self.command_override.clone()
        } else {
            user_command()?
        };
        let terminal = io::stdin().is_terminal() && io::stdout().is_terminal();
        #[cfg(test)]
        let terminal = terminal || self.command_override.is_some();
        self.execute(sink, cmd.as_deref(), terminal)
    }

    fn execute(
        self,
        sink: &dyn HistorySink,
        cmd: Option<&str>,
        terminal: bool,
    ) -> Result<ExternalDiffOutcome, Error> {
        let words =
            editor_words(cmd.ok_or(Error::NotConfigured)?).map_err(|_| Error::InvalidCommand)?;
        let (exe, args) = words.split_first().ok_or(Error::NotConfigured)?;
        if exe.is_empty()
            || (cfg!(windows)
                && matches!(
                    Path::new(exe)
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(str::to_ascii_lowercase)
                        .as_deref(),
                    Some("bat" | "cmd")
                ))
        {
            return Err(Error::InvalidCommand);
        }
        if !terminal {
            return Err(Error::NotTerminal);
        }
        let mut files = Session::default();
        let left = files
            .prepare("left", self.left)
            .map_err(|_| Error::PrepareFailed)?;
        let writable = matches!(self.right, ExternalDiffSide::WorktreeFile(_));
        let right = files
            .prepare("right", self.right)
            .map_err(|_| Error::PrepareFailed)?;
        let mut child = Command::new(exe);
        child.args(arguments(args, &left, &right));
        let mut launch = || match child.status().map_err(|_| Error::SpawnFailed)?.code() {
            Some(0 | 1) => Ok(()),
            Some(code) => Err(Error::ExitStatus(code)),
            None => Err(Error::Interrupted),
        };
        if writable {
            history::editor(sink, &right, || launch().map_err(Into::into))
                .map_err(|e| e.downcast::<Error>().unwrap_or(Error::PrepareFailed))?;
        } else {
            launch()?;
        }
        Ok(ExternalDiffOutcome::Completed {
            reloaded_right: writable.then_some(right),
        })
    }
}

fn arguments(args: &[String], left: &Path, right: &Path) -> Vec<OsString> {
    let mut expanded = false;
    let mut result = Vec::new();
    for arg in args {
        let mut value = OsString::new();
        let mut rest = arg.as_str();
        while let Some((prefix, suffix)) = rest.split_once('{') {
            value.push(prefix);
            if let Some(tail) = suffix.strip_prefix("left}") {
                value.push(left);
                rest = tail;
            } else if let Some(tail) = suffix.strip_prefix("right}") {
                value.push(right);
                rest = tail;
            } else {
                value.push("{");
                rest = suffix;
                continue;
            }
            expanded = true;
        }
        value.push(rest);
        result.push(value);
    }
    if !expanded {
        result.extend([left.as_os_str().to_owned(), right.as_os_str().to_owned()]);
    }
    result
}

#[derive(Default)]
struct Session(Option<tempfile::TempDir>);

impl Session {
    fn prepare(&mut self, side: &str, input: ExternalDiffSide) -> io::Result<PathBuf> {
        let (name, bytes) = match input {
            ExternalDiffSide::WorktreeFile(path) => return std::path::absolute(path),
            ExternalDiffSide::TempBytes {
                suggested_name,
                bytes,
            } => (suggested_name, bytes),
        };
        if self.0.is_none() {
            let mut builder = tempfile::Builder::new();
            builder.prefix("vwt-diff-");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                builder.permissions(std::fs::Permissions::from_mode(0o700));
            }
            self.0 = Some(builder.tempdir()?);
        }
        let basename = name.rsplit(['/', '\\']).next().unwrap_or_default();
        let safe: String = basename
            .chars()
            .rev()
            .take(160)
            .map(|c| match c {
                'a'..='z' | 'A'..='Z' | '0'..='9' | '_' | '-' | '.' => c,
                _ => '_',
            })
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let safe = safe.trim_matches('.').replace("..", "_");
        let path = self
            .0
            .as_ref()
            .unwrap()
            .path()
            .join(format!("{side}-{safe}"));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&path)?;
        file.write_all(&bytes)?;
        #[cfg(windows)]
        {
            let mut perms = file.metadata()?.permissions();
            perms.set_readonly(true);
            file.set_permissions(perms)?;
        }
        Ok(path)
    }
}

#[cfg(windows)]
impl Drop for Session {
    fn drop(&mut self) {
        if let Some(dir) = &self.0
            && let Ok(entries) = dir.path().read_dir()
        {
            for entry in entries.flatten() {
                if let Ok(meta) = entry.metadata()
                    && meta.is_file()
                    && meta.permissions().readonly()
                {
                    let mut perms = meta.permissions();
                    perms.set_readonly(false);
                    let _ = std::fs::set_permissions(entry.path(), perms);
                }
            }
        }
    }
}

#[derive(Debug)]
pub(crate) struct ErrorModal {
    pub error: ExternalDiffError,
    pub close_selected: bool,
}
impl From<ExternalDiffError> for ErrorModal {
    fn from(error: ExternalDiffError) -> Self {
        Self {
            error,
            close_selected: false,
        }
    }
}
impl ErrorModal {
    /// None keeps the dialog open; dismissal returns whether to open Settings.
    pub(crate) fn handle(
        &mut self,
        event: &ratatui_crossterm::crossterm::event::Event,
    ) -> Option<bool> {
        use ratatui_crossterm::crossterm::event::{Event, KeyCode, KeyEventKind};
        let Event::Key(k) = event else { return None };
        if k.kind != KeyEventKind::Press {
            return None;
        }
        let configure = self.error == Error::NotConfigured;
        match k.code {
            KeyCode::Tab | KeyCode::BackTab | KeyCode::Left | KeyCode::Right if configure => {
                self.close_selected = !self.close_selected;
                None
            }
            KeyCode::Enter => Some(configure && !self.close_selected),
            KeyCode::Esc => Some(false),
            _ => None,
        }
    }
}
impl ExternalDiffError {
    pub(crate) fn to_message_modal(&self, l: UiLang, ascii: bool) -> ModalSpec<'static> {
        let configure = l.tr(
            "Open Settings (0) → Editor → External diff tool (e.g. meld {left} {right}).",
            "Откройте Настройки (0) → Редактор → Программа сравнения (например: meld {left} {right}).",
        );
        let (why, fix) = match self {
            Self::NotConfigured => (
                l.tr(
                    "No external diff tool is configured.",
                    "Программа сравнения не настроена.",
                ),
                configure,
            ),
            Self::InvalidCommand => (
                l.tr(
                    "The command or settings file is invalid.",
                    "Ошибка в команде или файле настроек.",
                ),
                configure,
            ),
            Self::NotTerminal => (
                l.tr(
                    "No interactive terminal is available.",
                    "Нет интерактивного терминала.",
                ),
                l.tr("Run Vibe in a terminal.", "Запустите Vibe в терминале."),
            ),
            Self::PrepareFailed => (
                l.tr(
                    "Cannot prepare the comparison files.",
                    "Не удалось подготовить файлы.",
                ),
                l.tr(
                    "Check temporary directory permissions and free space.",
                    "Проверьте права на временную папку и свободное место.",
                ),
            ),
            Self::SpawnFailed => (
                l.tr(
                    "The program could not start.",
                    "Не удалось запустить программу.",
                ),
                l.tr(
                    "Check the executable path and permissions.",
                    "Проверьте путь к программе и права на запуск.",
                ),
            ),
            Self::ExitStatus(_) => (
                l.tr(
                    "The program reported an error.",
                    "Программа завершилась с ошибкой.",
                ),
                l.tr(
                    "Check the arguments and file permissions.",
                    "Проверьте аргументы и права доступа к файлам.",
                ),
            ),
            Self::Interrupted => (
                l.tr("The program was interrupted.", "Работа программы прервана."),
                l.tr("Retry the comparison.", "Повторите сравнение."),
            ),
        };
        let mut buttons = vec![];
        let mut hints = vec![];
        let configure = *self == Self::NotConfigured;
        if configure {
            buttons.push(ModalButton {
                label: l.tr("Open settings", "Открыть настройки"),
                destructive: false,
                enabled: true,
            });
            hints.push(HintEntry {
                key: if ascii { "Left/Right" } else { "←/→" },
                label: l.tr("select", "выбор"),
                priority: 1,
                is_help: false,
            });
            hints.push(HintEntry {
                key: "Enter",
                label: l.tr("confirm", "подтвердить"),
                priority: 0,
                is_help: false,
            });
        }
        buttons.push(ModalButton {
            label: l.tr("Close", "Закрыть"),
            destructive: false,
            enabled: true,
        });
        hints.push(HintEntry {
            key: if configure { "Esc" } else { "Enter, Esc" },
            label: l.tr("close", "закрыть"),
            priority: 0,
            is_help: false,
        });
        ModalSpec {
            kind: ModalKind::Message,
            title: l.tr("External diff", "Внешнее сравнение"),
            blocks: vec![
                ModalBlock::Paragraph(
                    l.tr("External comparison failed.", "Не удалось сравнить файлы."),
                ),
                ModalBlock::Paragraph(why),
                ModalBlock::Note(fix),
            ],
            buttons,
            focused_button: 0,
            max_width: 104,
            max_height: u16::MAX,
            hint_entries: hints,
        }
    }
}

use super::{
    AppEvent, Control, ForegroundRequest, Screen, WorkspaceApp,
    file_manager::{DiffSideSpec, PairViewer},
};
use crate::commands::tree::tui::ui::diff::HARD_DIFF_MAX_BYTES;

impl ExternalDiffSide {
    fn from_spec(spec: DiffSideSpec) -> Result<Self, Error> {
        let suggested_name = match &spec {
            DiffSideSpec::File(path) => return Ok(Self::WorktreeFile(path.clone())),
            DiffSideSpec::Snapshot { .. } => return Err(Error::PrepareFailed),
            DiffSideSpec::Empty { label } => label,
            DiffSideSpec::Revision { rel_path, .. } => rel_path,
        };
        let blob = spec
            .read(HARD_DIFF_MAX_BYTES)
            .map_err(|_| Error::PrepareFailed)?;
        if blob.truncated {
            return Err(Error::PrepareFailed);
        }
        Ok(Self::TempBytes {
            suggested_name: suggested_name.clone(),
            bytes: blob.bytes,
        })
    }
}
impl WorkspaceApp {
    pub(in crate::commands::workspace_tui) fn diff_focused(&self) -> bool {
        !self.file_edit_open()
            && match self.active {
                Screen::Commit => {
                    !self.commit.captures()
                        && self.commit.focus() == super::super::commit::CommitFocus::Diff
                }
                Screen::Files => self.files.pair_open(),
                Screen::Branches => self.branches.comparison.diff(),
                Screen::Log => self.log.comparison.diff() || self.log.diff_open(),
                _ => false,
            }
    }
    pub(in crate::commands::workspace_tui) fn active_pair(&mut self) -> Option<&mut PairViewer> {
        match self.active {
            Screen::Files => self.files.pair_mut(),
            Screen::Branches => self.branches.comparison.pair_mut(),
            Screen::Log => self.log.comparison.pair_mut(),
            _ => None,
        }
    }
    fn external_sides(&mut self) -> Option<Result<[ExternalDiffSide; 2], Error>> {
        if self.active == Screen::Commit {
            return self.commit.external_sides().map(Ok);
        }
        let specs = if let Some(pair) = self.active_pair() {
            pair.external_spec()?
        } else if self.active == Screen::Log {
            self.log.active_diff_external_spec()?
        } else {
            return None;
        };
        let [left, right] = specs.map(ExternalDiffSide::from_spec);
        Some(left.and_then(|l| right.map(|r| [l, r])))
    }
    pub(in crate::commands::workspace_tui) fn open_external_diff(&mut self) -> Control<AppEvent> {
        if self.is_selector() {
            return self.inspection_only();
        }
        match self.external_sides() {
            Some(Ok([left, right])) => {
                self.request_foreground(ForegroundRequest::ExternalDiff(ExternalDiffRequest {
                    left,
                    right,
                    command_override: None,
                }))
            }
            Some(Err(e)) => {
                self.external_error = Some(e.into());
                Control::Changed
            }
            None => Control::Continue,
        }
    }
    pub(super) fn reload_external_diff(&mut self) {
        if let Some(pair) = self.active_pair() {
            pair.reload();
        } else if self.active == Screen::Log {
            self.log.reload_diff();
        } else if self.active == Screen::Commit {
            self.commit.reload_diff();
        }
    }
}

#[cfg(test)]
#[path = "external_diff_tests.rs"]
mod tests;
