//! `vibe prompt flags` — flags only, never a program.
//!
//! That is the whole property: the output is appended to whatever wrapper,
//! alias or launcher a developer already has, which is why the argument may
//! be either a harness **kind** or a **launcher name** and why no program
//! ever appears in the answer (`#SYS-HARNESS-EXECUTABLE`).
//!
//! It also writes nothing. Decision D4 allowed `vibe prompt flags` to write
//! Codex's launch-time profile file beside `vibe agent`; it does not, by the
//! narrower rule that a command whose job is to print is a command that
//! prints. The note in the answer says which command writes the file.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-076#SYS-HARNESS-EXECUTABLE");

use std::path::PathBuf;

use crate::commands::agent::prefix_flags::{Policy, PrefixFlags};
use anyhow::{Result, bail};
use specmark::spec;
use vibe_app::{AgentsConfig, AppError};
use vibe_wire::generated::prompt_flags as wire;
use vibe_workspace::system_prompt::agy::{AgyCarrierPlan, plan_agy_carrier};
use vibe_workspace::system_prompt::{
    HarnessKind, LaunchFlags, LaunchInputs, check_node_prompt, launch_flags, worker_prefix_flags,
};

use crate::commands::agent::launchers;
use crate::commands::app::global;
use crate::output::{self, language};

use super::Selected;

/// The protocol tag `vibe-prompt-flags/1`.
pub(crate) const PROTOCOL: &str = "vibe-prompt-flags/1";

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-076#SYS-HARNESS-EXECUTABLE")]
pub(crate) fn run(
    ctx: &output::Context,
    selected: &Selected,
    harness: &str,
    workers: bool,
    options: PrefixFlags,
) -> Result<()> {
    let (kind, launcher) = resolve_kind(selected, harness)?;
    // **No launch arguments, because there is no launch.** A kind whose
    // base depends on the model then learns it from the harness's own
    // configuration, which is what a launch with no `-m` of its own would
    // do too; the note below says so, because a reader who goes on to pass
    // `-m` is being shown an assignment for a different model.
    let policy = options.resolve(kind, Some(&selected.manifest))?;
    let composed = compose_with_personal(selected, kind, launcher.as_ref(), &[], None, policy)?;
    let lane = composed.lane.clone();
    // **A command whose job is to print refuses what it may not print.**
    // `vibe agent` starts the harness anyway on exactly these reasons, with
    // no slot flag and one loud warning; here there is no session to save,
    // and flags pointing at a lane that is not there — or at a carrier this
    // harness may not read — are the one answer a shell alias turns
    // silently into a session with no lane in it (`#SYS-SOFT-LAUNCH`).
    let composed = match composed.undeliverable {
        Some(undeliverable) if !undeliverable.printable => {
            bail!("{}", refusal_text(&undeliverable));
        }
        Some(undeliverable) => {
            let mut flags = composed.flags;
            flags.notes.push(format!(
                "{} — these flags point at the bytes on disk now",
                undeliverable.sentence()
            ));
            flags
        }
        None => composed.flags,
    };
    // **The one answer whose correctness depends on the session the reader
    // goes on to start.** Qwen Code's carrier holds the identity sentence
    // for one session shape, and this command classified the shape of
    // *itself* — its own arguments and its own terminal — because there is
    // no launch here to classify. `vibe agent qwen` classifies the session
    // it is about to start, so the one thing a reader must know is that
    // these two can differ (`#SYS-QWEN`).
    let mut composed = composed;
    if kind == HarnessKind::Qwen && !composed.env.is_empty() {
        composed.notes.push(
            "this assignment names the file composed for the session shape THIS command has \
             — its own arguments and its own terminal — because printing starts no session \
             to classify. `vibe agent qwen` classifies the session it is about to start and \
             composes the matching file; pairing this one with a differently shaped session \
             hands Qwen Code an identity sentence that misdescribes it, which is why the \
             launcher exists"
                .to_owned(),
        );
    }
    if workers {
        match lane.as_deref().map(|lane| worker_prefix_flags(kind, lane)) {
            Some(extra) if !extra.is_empty() => {
                composed.flags.extend(extra);
                composed.notes.push(
                    "`--append-subagent-system-prompt-file` appends this same lane file to every \
                     subagent of the session, and Claude Code reads it only in print mode (`-p`)"
                        .to_owned(),
                );
            }
            Some(_) => composed.notes.push(format!(
                "`--workers`: kind `{}` has no flag that appends a file to its subagents' system \
                 prompt, so no worker flag is printed",
                kind.as_str()
            )),
            None => composed.notes.push(
                "`--workers`: this launch passes no lane, so no worker flag is printed".to_owned(),
            ),
        }
    }
    let report = wire::PromptFlagsReport {
        protocol: PROTOCOL.to_owned(),
        node: selected.node_rel.clone(),
        launcher: launcher.map(|launcher| launcher.name),
        kind: kind.as_str().to_owned(),
        delivery: if policy.read_note().is_some() {
            "read"
        } else {
            "launch"
        }
        .to_owned(),
        flags: composed.flags.clone(),
        env: composed
            .env
            .iter()
            .map(|assignment| wire::Assignment {
                name: assignment.name.clone(),
                value: assignment.value.clone(),
            })
            .collect(),
        notes: composed.notes.clone(),
    };
    if ctx.is_json() {
        return ctx.emit_json(&report);
    }
    // **One line of flags on stdout**, so `claude $(vibe prompt flags
    // --harness claude)` is the whole integration; everything else is
    // stderr.
    //
    // **A harness whose carrier is an environment variable gets its
    // assignments first, one per line, and the flags last.** It cannot be
    // one line: `NAME=value` only works as a shell *prefix* and the program
    // has to sit between it and the flags, so no single line can be both.
    // The kinds whose carrier is a flag or a file emit no assignment at
    // all, which is why this costs the established one-line contract
    // nothing.
    for assignment in &composed.env {
        println!("{}={}", assignment.name, assignment.value);
    }
    let nothing_to_pass = composed.flags.is_empty() && composed.env.is_empty();
    if !nothing_to_pass {
        println!("{}", shell_line(&composed.flags));
    }
    let text = if let Some(note) = policy.read_note() {
        let note = if policy.delivery
            == vibe_workspace::system_prompt::agy::EffectiveDelivery::ReadProject
        {
            format!(
                "{} reads its boot files itself · delivery read · no flags to pass · {note}",
                kind.as_str()
            )
        } else {
            note
        };
        format!("  {}", language::hint(&note))
    } else {
        hints(
            &composed.notes,
            kind.as_str(),
            &report.delivery,
            nothing_to_pass,
        )
    };
    if !text.is_empty() {
        ctx.block_err(&text);
    }
    Ok(())
}

/// Either a kind or a launcher name. A kind is tried first, so `--harness
/// claude` means the dialect even on a machine with a launcher of another
/// name bound to it.
fn resolve_kind(
    selected: &Selected,
    harness: &str,
) -> Result<(HarnessKind, Option<launchers::Launcher>)> {
    if let Some(kind) = HarnessKind::parse(harness) {
        return Ok((kind, None));
    }
    launchers::refuse_project_launchers(&selected.workspace.root)?;
    let settings = global::settings_root()?;
    let config = AgentsConfig::load(&settings).map_err(AppError::from)?;
    let launcher = launchers::resolve(&settings, &config, harness)?;
    Ok((launcher.kind, Some(launcher)))
}

/// Whether this node has opted in to a system prompt at all.
///
/// `vibe agent` asks this before composing: a node with no authored template
/// has no lane, and the launch then starts the harness unchanged, which is
/// exactly the classic boot the block's router already handles. Printing
/// flags for such a node stays a refusal in [`compose`] — there is nothing
/// to print.
pub(crate) fn opted_in(selected: &Selected) -> Result<bool> {
    let tracked = selected.tracked();
    let request = selected.request(&tracked, None);
    Ok(check_node_prompt(&request)?.opted_in)
}

/// Why one kind's lane must not be put in the slot, and the command that
/// fixes it.
///
/// **The same facts serve two different answers**, which is why this is a
/// value and not a refusal. `vibe prompt flags` prints or refuses; `vibe
/// agent` starts the harness without the carrier and warns. One cell
/// deciding both would have to know which caller it is in
/// (`#SYS-SOFT-LAUNCH`).
pub(crate) struct Undeliverable {
    /// What is wrong, as one clause.
    pub(crate) reason: String,
    /// The stable refusal code, when this reason has one.
    pub(crate) code: Option<&'static str>,
    /// What the reader does about it, as one imperative clause naming the
    /// exact command.
    pub(crate) fix: String,
    /// Whether `vibe prompt flags` still prints the flags beside a note.
    ///
    /// True only for a lane that **exists** and is merely out of date: the
    /// flags then point at real bytes, and a human reading them can decide
    /// for themselves. False is a refusal there — flags pointing at a file
    /// that is not there, or at a carrier this harness may not read, are
    /// the one answer a shell alias turns silently into a session with no
    /// lane in it. A *launch* never delivers either case.
    pub(crate) printable: bool,
}

impl Undeliverable {
    /// A reason no surface may print flags for.
    pub(crate) fn hard(reason: String, fix: String) -> Self {
        Self {
            reason,
            code: None,
            fix,
            printable: false,
        }
    }

    /// A reason `vibe prompt flags` prints beside a note, and a launch
    /// still refuses to deliver.
    fn printable(reason: String, fix: String) -> Self {
        Self {
            reason,
            code: None,
            fix,
            printable: true,
        }
    }

    /// Attach the stable code for a missing supplied base.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-076#SYS-SUPPLIED-BASE")]
    pub(crate) fn with_code(mut self, code: &'static str) -> Self {
        self.code = Some(code);
        self
    }

    /// The one sentence both surfaces say it with.
    pub(crate) fn sentence(&self) -> String {
        format!("{} — {}", self.reason, self.fix)
    }
}

/// What one kind's launch would carry for this node.
pub(crate) struct Composed {
    pub(crate) agy: Option<(AgyCarrierPlan, String)>,
    /// The flags, notes and carrier as composed over the artifacts that are
    /// on disk now. Present even when the lane must not be delivered,
    /// because `vibe prompt flags` prints what is there for the one reason
    /// it may; a launch reads [`Composed::undeliverable`] first.
    pub(crate) flags: LaunchFlags,
    /// Why the lane must not be delivered, when it must not. `None` is a
    /// lane this build is willing to put in the slot.
    pub(crate) undeliverable: Option<Undeliverable>,
    /// The lane file the flags name, when they name one. `vibe prompt flags
    /// --workers` and `vibe agent --worker-prefix` hand this same path to a
    /// harness's subagents, so the workers' prefix is never a second
    /// composition (`#SYS-WORKER-PREFIX-DELIVERY`).
    pub(crate) lane: Option<PathBuf>,
}

/// Compose the flags for one kind over this node's current artifacts.
///
/// The lane is read from disk rather than recomposed, and a lane that is not
/// there is **undeliverable** naming the build: flags pointing at a file
/// that does not exist are the one answer a launch turns silently into a
/// session with no boot lane at all. For the same reason the kind's carrier
/// is gated against the installed harness's version here, in the **one**
/// code path both `vibe prompt flags` and `vibe agent` take — a carrier
/// whose failure is silent must not be printed as a working answer either.
///
/// **Both of those apply only to a `launch` delivery**, which is constraint
/// C2 of `HARNESS-DELIVERY.md` §4: a `read` harness receives nothing, so a
/// lane it does not need and a carrier version it does not use are not its
/// to be refused over. It answers with no flags and the one line saying why.
///
/// **The one refusal left here is "nothing to compose".** A node that never
/// opted in has no lane, which is not a delivery failure but an absence of
/// anything to deliver; `vibe agent` asks [`opted_in`] before calling this
/// and starts the harness unchanged, so the refusal is reached only by the
/// surface that prints (`#SYS-SOFT-LAUNCH`).
pub(crate) fn compose_for_launch(
    ctx: &output::Context,
    selected: &Selected,
    kind: HarnessKind,
    launcher: Option<&launchers::Launcher>,
    launch_args: &[String],
    policy: Policy,
) -> Result<Composed> {
    compose_with_personal(selected, kind, launcher, launch_args, Some(ctx), policy)
}

fn compose_with_personal(
    selected: &Selected,
    kind: HarnessKind,
    launcher: Option<&launchers::Launcher>,
    launch_args: &[String],
    personal: Option<&output::Context>,
    policy: Policy,
) -> Result<Composed> {
    if let Some(note) = policy.read_note() {
        return Ok(Composed {
            agy: None,
            flags: LaunchFlags {
                notes: vec![note],
                ..Default::default()
            },
            undeliverable: None,
            lane: None,
        });
    }
    let tracked = selected.tracked();
    let request = selected.request(&tracked, None);
    let answer = check_node_prompt(&request)?;
    if !answer.opted_in {
        bail!(
            "`{}` has not opted in to a system prompt (no authored `{}`), so there is no lane to \
             deliver and no flag to pass; run `vibe prompt init` to opt in",
            selected.node_rel,
            vibe_workspace::path_to_slash(&vibe_core::layout::current_boot_system_template())
        );
    }
    let delivery = kind.delivery(&selected.manifest);
    if matches!(kind, HarnessKind::Hermes | HarnessKind::Pi) {
        bail!(
            "{} native launch carrier has not yet been admitted; use explicit read delivery until the native bootstrap is available",
            kind.as_str()
        );
    }
    if !answer.lane.present {
        return Ok(Composed {
            agy: None,
            flags: LaunchFlags::default(),
            undeliverable: Some(Undeliverable::hard(
                format!("`{}` has not been generated", answer.lane.path.display()),
                format!("run `{}`", answer.remedy()),
            )),
            lane: None,
        });
    }
    let local = if answer.verdict.is_equal() {
        personal.and_then(|ctx| {
            match super::personal_launch::compose(ctx, selected, &answer) {
                Ok(local) => local,
                Err(_) => {
                    ctx.diagnostic("personal launch boot skipped: local composition is unavailable; project boot remains active");
                    None
                }
            }
        })
    } else {
        None
    };
    let (lane_path, bytes) = match local {
        Some(local) => local,
        None => (
            answer.lane.path.clone(),
            if kind == HarnessKind::Agy {
                super::read_agy_lane(&answer.lane.path)?
            } else {
                std::fs::read_to_string(&answer.lane.path)?
            },
        ),
    };
    let limit = selected.manifest.system_prompt.as_ref().map_or(
        vibe_workspace::boot_artifacts::PROJECT_DOC_MAX_BYTES,
        |section| section.codex_doc_max_bytes(),
    );
    let node_id = vibe_workspace::boot_artifacts::router_node_id(
        Some(&selected.manifest),
        &vibe_spec::SelfCoordinate::new(None, String::new()),
    );
    // **The carrier gate first, because it is the harder answer.** A
    // carrier this harness may not read makes the lane's own freshness
    // beside the point, and reporting the weaker reason over the stronger
    // one is how a reader comes to run the wrong command. It also composes
    // a supplied base when the kind needs one, which is why it runs before
    // the flags rather than beside them.
    let settings = global::settings_root()?;
    let gate = if kind == HarnessKind::Agy && personal.is_none() {
        super::harness_version::Gate::deliver()
    } else {
        super::harness_version::gate(
            kind,
            launcher,
            &super::harness_version::GateRequest {
                settings: &settings,
                project_root: &selected.workspace.root,
                lane: &lane_path,
                launch_args,
            },
        )?
    };
    let (notes, supplied, qwen) = match gate {
        super::harness_version::Gate::Deliver {
            notes,
            supplied,
            qwen,
        } => (notes, supplied, qwen),
        super::harness_version::Gate::Undeliverable(undeliverable) => {
            return Ok(Composed {
                agy: None,
                flags: LaunchFlags::default(),
                undeliverable: Some(undeliverable),
                lane: None,
            });
        }
    };
    let agy = if kind == HarnessKind::Agy {
        let path = crate::commands::agent::paths::agent_path;
        Some(plan_agy_carrier(
            &path(settings.path().into()),
            policy.carrier,
            &path(std::env::current_exe()?),
            &path(lane_path.clone()),
            Some(&bytes),
        )?)
    } else {
        None
    };
    let mut flags = launch_flags(
        kind,
        delivery,
        &LaunchInputs {
            agy: agy.as_ref(),
            node_id: &node_id,
            lane: &lane_path,
            lane_bytes: &bytes,
            codex_limit: limit,
            supplied: supplied.as_ref().map(|composed| &composed.document),
            qwen: qwen.as_ref().map(|composed| &composed.carrier),
        },
    );
    if agy.is_some() && personal.is_none() {
        flags
            .notes
            .push("vibe agent agy materializes this runtime carrier at launch".into());
    }
    flags.notes.extend(notes);
    let undeliverable = (!answer.verdict.is_equal()).then(|| {
        Undeliverable::printable(
            format!(
                "the lane is {} ({}), so the bytes on disk are not this node's current lane",
                answer.verdict.as_str(),
                answer.verdict.reasons().join("; ")
            ),
            format!("run `{}`", answer.remedy()),
        )
    });
    Ok(Composed {
        agy: agy.map(|plan| (plan, bytes)),
        flags,
        undeliverable,
        lane: Some(lane_path),
    })
}

/// One pasteable line. Only an argument that needs quoting gets it, so the
/// common case stays copy-pasteable without a shell's help.
fn shell_line(flags: &[String]) -> String {
    flags
        .iter()
        .map(|flag| {
            if flag.is_empty() || flag.contains([' ', '\t', '"', '\'', '$', '`', '\\']) {
                format!("'{}'", flag.replace('\'', "'\\''"))
            } else {
                flag.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn refusal_text(u: &Undeliverable) -> String {
    let Some(code) = u.code else {
        return u.sentence();
    };
    let mut text = format!(
        "{code}: {} (violates spec://org.vibevm.core/vibevm/common/PROP-076#SYS-SUPPLIED-BASE; fix: {})",
        u.reason, u.fix
    );
    if code == "prompt_base_missing" {
        // A separate cause retains the repair sentence beside the outer fix's commands.
        text.push_str(&format!(
            ": an OpenCode agent's system replaces the harness's own prompt, so vibe needs that version's base (violates spec://org.vibevm.core/vibevm/common/PROP-076#SYS-SUPPLIED-BASE; fix: {})",
            u.fix.replace('`', "")
        ));
    }
    text
}

fn hints(notes: &[String], kind: &str, delivery: &str, nothing_to_pass: bool) -> String {
    let mut lines: Vec<String> = notes.iter().map(|note| note.replace('`', "")).collect();
    if nothing_to_pass {
        lines.push(if delivery == "read" {
            format!("{kind} reads its boot files itself · delivery read · no flags to pass")
        } else {
            format!("{kind} takes no flags here · delivery {delivery}")
        });
    }
    lines
        .iter()
        .map(|line| format!("  {}", language::hint(line)))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
#[path = "flags/tests.rs"]
mod tests;
