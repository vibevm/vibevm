#![deny(unsafe_code)]
//! Invocation-wide output policy. Progress owns stderr only; stdout remains the result channel.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use crate::{WtCli, WtEnv};
use std::io::{self, IsTerminal};

/// Human, machine, or suppressed output for this invocation.
///
/// ```
/// use vibe_wt::display::DisplayPolicy;
/// assert!(!DisplayPolicy::Json.allows_prompt());
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DisplayPolicy {
    Rich,
    Ascii,
    Plain,
    Json,
    Quiet,
}

/// Semantic state of a single work item.
///
/// ```
/// use vibe_wt::display::{DisplayPolicy, State};
/// assert_eq!(DisplayPolicy::Ascii.mark(State::Failed), "x");
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    Running,
    Done,
    Failed,
    Skipped,
}

impl DisplayPolicy {
    /// Resolve once from explicit inputs. Both output streams must be attended for decoration.
    ///
    /// ```
    /// use clap::Parser;
    /// use vibe_wt::{WtCli, WtEnv, display::DisplayPolicy};
    /// let cli = WtCli::try_parse_from(["vwt", "--plain", "list"])?;
    /// assert_eq!(DisplayPolicy::resolve(&cli, &WtEnv::empty(), true, true, true), DisplayPolicy::Plain);
    /// # Ok::<(), clap::Error>(())
    /// ```
    pub fn resolve(
        cli: &WtCli,
        env: &WtEnv,
        stdout_tty: bool,
        stderr_tty: bool,
        unicode: bool,
    ) -> Self {
        if cli.json {
            Self::Json
        } else if cli.quiet {
            Self::Quiet
        } else if cli.plain
            || env.plain
            || env.no_color
            || !stdout_tty
            || !stderr_tty
            || !cfg!(feature = "tui")
        {
            Self::Plain
        } else if !unicode || env.term.as_deref() == Some("dumb") {
            Self::Ascii
        } else {
            Self::Rich
        }
    }

    pub(crate) fn detect(cli: &WtCli, env: &WtEnv) -> Self {
        #[cfg(feature = "tui")]
        let unicode = console::Term::stderr().features().wants_emoji();
        #[cfg(not(feature = "tui"))]
        let unicode = false;
        Self::resolve(
            cli,
            env,
            io::stdout().is_terminal(),
            io::stderr().is_terminal(),
            unicode,
        )
    }

    /// Human modes may ask for input if stdin is also a terminal. This is not consent.
    ///
    /// ```
    /// assert!(!vibe_wt::display::DisplayPolicy::Plain.allows_prompt());
    /// ```
    pub fn allows_prompt(self) -> bool {
        matches!(self, Self::Rich | Self::Ascii)
    }

    /// State mark, independent of color.
    ///
    /// ```
    /// use vibe_wt::display::{DisplayPolicy, State};
    /// assert_eq!(DisplayPolicy::Rich.mark(State::Done), "✓");
    /// ```
    pub fn mark(self, state: State) -> &'static str {
        match (self == Self::Rich, state) {
            (true, State::Running) => "●",
            (true, State::Done) => "✓",
            (true, State::Failed) => "✗",
            (true, State::Skipped) => "○",
            (false, State::Running) => "*",
            (false, State::Done) => "+",
            (false, State::Failed) => "x",
            (false, State::Skipped) => "-",
        }
    }

    /// Start a progress row. Without motion support, emit deterministic text; machine modes stay silent.
    ///
    /// ```
    /// use vibe_wt::display::{DisplayPolicy, State};
    /// let row = DisplayPolicy::Json.progress("copying", Some(10));
    /// row.set_position(10);
    /// row.finish(State::Done);
    /// ```
    pub fn progress(self, message: &str, total: Option<u64>) -> ProgressRow {
        let message = safe_text(message);
        #[cfg(feature = "tui")]
        let bar = if self.allows_prompt() {
            use indicatif::{ProgressBar, ProgressDrawTarget, ProgressStyle};
            let rich = self == Self::Rich;
            let template = match (total.is_some(), rich) {
                (true, true) => "{spinner:.blue} {msg} {bar:16.blue} {pos}/{len} {elapsed:.dim}",
                (false, true) => "{spinner:.blue} {msg} {elapsed:.dim}",
                (true, false) => "{spinner} {msg} {bar:16} {pos}/{len} {elapsed}",
                (false, false) => "{spinner} {msg} {elapsed}",
            };
            let bar = ProgressBar::with_draw_target(total, ProgressDrawTarget::stderr());
            if let Ok(style) = ProgressStyle::with_template(template) {
                bar.set_style(
                    style
                        .tick_chars(if rich {
                            "⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏●"
                        } else {
                            "|/-\\*"
                        })
                        .progress_chars(if rich { "━╸ " } else { "=> " }),
                );
            }
            bar.set_message(message.clone());
            bar.enable_steady_tick(std::time::Duration::from_millis(120));
            Some(bar)
        } else {
            None
        };
        #[cfg(not(feature = "tui"))]
        let _ = total;
        if self == Self::Plain {
            eprintln!("running: {message}");
        }
        ProgressRow {
            policy: self,
            message,
            #[cfg(feature = "tui")]
            bar,
        }
    }
}

/// One stderr progress row; dropping it stops animation.
///
/// ```
/// let _row = vibe_wt::display::DisplayPolicy::Quiet.progress("copy", None);
/// ```
pub struct ProgressRow {
    policy: DisplayPolicy,
    message: String,
    #[cfg(feature = "tui")]
    bar: Option<indicatif::ProgressBar>,
}
impl ProgressRow {
    /// Update completed units without emitting additional plain or JSON lines.
    ///
    /// ```
    /// vibe_wt::display::DisplayPolicy::Quiet.progress("copy", Some(2)).set_position(1);
    /// ```
    pub fn set_position(&self, position: u64) {
        #[cfg(feature = "tui")]
        if let Some(bar) = &self.bar {
            bar.set_position(position);
        }
        #[cfg(not(feature = "tui"))]
        let _ = position;
    }
    /// Clear the animation and emit a final status on stderr for human modes only.
    ///
    /// ```
    /// use vibe_wt::display::{DisplayPolicy, State};
    /// DisplayPolicy::Quiet.progress("copy", None).finish(State::Skipped);
    /// ```
    pub fn finish(self, state: State) {
        #[cfg(feature = "tui")]
        if let Some(bar) = &self.bar {
            bar.finish_and_clear();
        }
        let label = match state {
            State::Running => "running",
            State::Done => "done",
            State::Failed => "failed",
            State::Skipped => "skipped",
        };
        match self.policy {
            DisplayPolicy::Json | DisplayPolicy::Quiet => (),
            DisplayPolicy::Plain => eprintln!("{label}: {}", self.message),
            policy => {
                let mark = policy.mark(state);
                #[cfg(feature = "tui")]
                if policy == DisplayPolicy::Rich {
                    let style = console::Style::new().for_stderr();
                    let style = match state {
                        State::Running => style.blue(),
                        State::Done => style.green(),
                        State::Failed => style.red(),
                        State::Skipped => style.yellow(),
                    };
                    eprintln!("{} {}", style.apply_to(mark), self.message);
                    return;
                }
                eprintln!("{mark} {}", self.message);
            }
        }
    }
}

pub(crate) fn safe_text(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch.is_control() {
            result.extend(ch.escape_default());
        } else {
            result.push(ch);
        }
    }
    result
}

mod errors;
pub use errors::*;

/// Format an English count, including zero and irregular plurals.
/// ```
/// use vibe_wt::display::count_noun;
/// assert_eq!(count_noun(0,"child","children"),"0 children");
/// assert_eq!(count_noun(1,"branch","branches"),"1 branch");
/// assert_eq!(count_noun(2,"entry","entries"),"2 entries");
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn count_noun(n: usize, singular: &str, plural: &str) -> String {
    let noun = if n == 1 { singular } else { plural };
    format!("{n} {noun}")
}

mod human;
pub(crate) use human::{HumanPrinter, Role, human};
mod interactive;
pub use interactive::*;
