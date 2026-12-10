specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-NEW-COMMAND");

use super::target::{SpecTarget, admit};
use crate::{cli::SpecNewArgs, output::Context};
use anyhow::{Context as _, Result, ensure};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{io::Write, path::Path};
use vibe_dialect::{
    Diagnostic, Severity,
    diagnostic::{TARGET_EXISTS, UNSUPPORTED_CONSTRUCT, sort_diagnostics},
};
use vibe_requirements::change::DocumentForm;
use vibe_safefs::{CommitFailure, CommittedFile, Pinned, PreparedFile};
use vibe_specdoc::{
    UnitKind,
    doc::{Section, SpecDoc, Title},
    from_markdown, from_xml, to_markdown, to_xml,
};

const FIX: &str = "use an unoccupied editable native spec path";
#[derive(Serialize)]
struct SpecNewReport {
    protocol: &'static str,
    state: &'static str,
    path: Option<String>,
    address: Option<String>,
    diagnostics: Vec<Diagnostic>,
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-NEW-CONTENT")]
fn document(args: &SpecNewArgs, form: DocumentForm) -> Result<String> {
    type Codec = (
        &'static str,
        fn(&SpecDoc) -> String,
        fn(&str) -> vibe_specdoc::Result<SpecDoc>,
    );
    let (ext, emit, parse): Codec = match form {
        DocumentForm::Xml => ("xml", to_xml, from_xml),
        DocumentForm::Markdown => ("md", to_markdown, from_markdown),
    };
    ensure!(
        args.format.as_deref().is_none_or(|f| f == ext),
        "format disagrees with .{ext} extension"
    );
    ensure!(!args.title.trim().is_empty(), "empty title");
    let mut doc = SpecDoc {
        title: Some(Title {
            text: args.title.clone(),
            id: Some("root".into()),
        }),
        ..Default::default()
    };
    ensure!(
        args.id.is_some() || args.kind.is_none(),
        "--kind requires --id"
    );
    if let Some(id) = &args.id {
        ensure!(
            id != "root"
                && id.starts_with(|c: char| c.is_ascii_alphabetic())
                && id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')),
            "invalid or reserved section id: {id}"
        );
        let kind = args
            .kind
            .as_deref()
            .map(|k| {
                UnitKind::parse(k)
                    .filter(|k| *k != UnitKind::Scenario)
                    .with_context(|| format!("unsupported section kind: {k}"))
            })
            .transpose()?;
        doc.sections.push(Section {
            id: Some(id.clone()),
            title: args.title.clone(),
            kind,
            ..Default::default()
        });
    }
    let output = emit(&doc);
    ensure!(
        parse(&output)? == doc,
        "document cannot round-trip as {ext}"
    );
    Ok(output)
}

type Publish = fn(&mut PreparedFile) -> Result<CommittedFile, CommitFailure>;

fn write_file(
    target: &SpecTarget,
    dir: &Pinned,
    name: &str,
    bytes: &[u8],
    publish: Publish,
) -> Result<()> {
    let mut stage = target.project.prepare_in(dir, name, bytes, None)?;
    match publish(&mut stage) {
        Ok(_) => Ok(()),
        Err(CommitFailure::BeforePublication(e)) => match stage.discard() {
            Ok(()) => Err(e),
            Err(cleanup) => Err(e.context(format!("stage cleanup refused: {cleanup:#}"))),
        },
        Err(CommitFailure::Published {
            mut receipt,
            source,
        }) => match receipt.remove_if_owned() {
            Ok(()) => Err(source),
            Err(cleanup) => {
                let mut residue = receipt.path().display().to_string();
                if let Some(stage) = receipt.stage_path() {
                    residue.push_str(&format!(", {}", stage.display()));
                }
                Err(source.context(format!("residual paths: {residue}: {cleanup}")))
            }
        },
    }
}

fn install(target: &SpecTarget, bytes: &[u8], publish: Publish) -> Result<()> {
    let (name, dirs) = target.components.split_last().context("missing filename")?;
    let mut dir = target.project.root_dir()?;
    let mut created = Vec::new();
    let result = (|| {
        for part in dirs {
            let (child, fresh) = dir.ensure_child_recording(part)?;
            if fresh {
                let capture = (|| -> Result<_> {
                    let proof = child.proof()?;
                    let state = dir
                        .inspect_child_state(part)?
                        .context("directory disappeared")?;
                    ensure!(dir.open_child(part)?.proof()? == proof, "directory changed");
                    Ok((proof, state))
                })()
                .with_context(|| {
                    format!("unproved directory left at {}", child.path().display())
                })?;
                created.push((dir, part, capture));
            }
            dir = child;
        }
        write_file(target, &dir, name, bytes, publish)
    })();
    // The leaf handle (and every intermediate parent) must close before removing its name.
    result.map_err(|mut err| {
        for (parent, part, (proof, state)) in created.into_iter().rev() {
            let cleanup = (|| -> Result<()> {
                ensure!(
                    parent.open_child(part)?.proof()? == proof,
                    "directory changed"
                );
                parent.remove_child_expected(part, &state)?;
                Ok(())
            })();
            if let Err(c) = cleanup {
                let path = parent.join(part);
                err = err.context(format!("residual directory {}: {c:#}", path.display()));
            }
        }
        err
    })
}

#[derive(Debug)]
struct Failure(&'static str, String);
impl From<Diagnostic> for Failure {
    fn from(d: Diagnostic) -> Self {
        Self(d.code, d.message)
    }
}
impl From<anyhow::Error> for Failure {
    fn from(e: anyhow::Error) -> Self {
        let code = if e
            .downcast_ref::<std::io::Error>()
            .is_some_and(|e| e.kind() == std::io::ErrorKind::AlreadyExists)
        {
            TARGET_EXISTS
        } else {
            UNSUPPORTED_CONSTRUCT
        };
        Self(code, format!("{e:#}"))
    }
}

fn create<A, B>(
    args: &SpecNewArgs,
    before_lock: impl FnOnce() -> A,
    admitted: impl FnOnce() -> B,
    publish: Publish,
) -> Result<String, Failure> {
    let first = admit(&args.path, &args.relative_path, true)?;
    let output = document(args, first.form)?;
    before_lock();
    let digest = Sha256::digest(first.address.as_bytes());
    let lock = format!("spec-new-{digest:x}.lock");
    let _guard = first.project.lock(&lock)?;
    first.recheck_root()?;
    let current = admit(&args.path, &args.relative_path, true)?;
    ensure_same(&first, &current)?;
    admitted();
    install(&current, output.as_bytes(), publish)?;
    Ok(current.address)
}

fn ensure_same(first: &SpecTarget, current: &SpecTarget) -> Result<()> {
    ensure!(
        first.root.identity()? == current.root.identity()?
            && first.address == current.address
            && first.source == current.source,
        "target changed during admission"
    );
    Ok(())
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-NEW-CREATE-ONLY")]
pub(super) fn run(ctx: &Context, args: &SpecNewArgs) -> Result<Option<u8>> {
    let p = &args.relative_path;
    let ext = Path::new(p).extension().and_then(|e| e.to_str());
    let valid = !p.contains('#')
        && matches!(ext, Some("xml" | "md"))
        && vibe_safefs::split_relative(p).is_ok();
    let mut report = SpecNewReport {
        protocol: "vibe-spec-new/1",
        state: "created",
        path: valid.then(|| p.clone()),
        address: None,
        diagnostics: vec![],
    };
    match create(args, || {}, || {}, PreparedFile::commit_new) {
        Ok(address) => report.address = Some(address),
        Err(Failure(code, reason)) => {
            report.state = "refused";
            report.diagnostics.push(Diagnostic {
                severity: Severity::Error,
                code,
                message: format!("cannot create {p}: {reason}"),
                file: None,
                start_line: None,
                end_line: None,
                address: None,
                fix: Some(FIX.into()),
            });
            sort_diagnostics(&mut report.diagnostics);
        }
    }
    if ctx.is_json() {
        let mut json = serde_json::to_string_pretty(&report)?;
        json.push('\n');
        std::io::stdout().lock().write_all(json.as_bytes())?;
    } else if let Some(address) = &report.address {
        println!("{address}");
    } else {
        for d in &report.diagnostics {
            eprintln!("{}\n{FIX}", d.message);
        }
    }
    Ok(report.address.is_none().then_some(1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, sync::Barrier, thread};

    use super::super::tests::root as fixture;
    fn args(root: &Path, path: &str) -> SpecNewArgs {
        SpecNewArgs {
            target_pair: Default::default(),
            path: root.into(),
            relative_path: path.into(),
            title: "Title".into(),
            ..Default::default()
        }
    }
    #[test]
    #[specmark::spec(
        verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-NEW-CREATE-ONLY"
    )]
    fn foundation_new_transaction_aliases() {
        for alias in ["common/PROP-017-b.xml", "common/PROP-017-b.md"] {
            let root = fixture();
            let first = args(root.path(), "common/PROP-017-a.xml");
            let second = args(root.path(), alias);
            // Both pass initial admission before the winner publishes under the address lock.
            let locked = Barrier::new(2);
            let meet = || locked.wait();
            let publish = PreparedFile::commit_new;
            thread::scope(|s| {
                let winner = s.spawn(|| create(&first, || {}, meet, publish));
                let loser = create(&second, meet, || panic!("alias admitted twice"), publish);
                assert_eq!(
                    winner.join().unwrap().unwrap(),
                    "spec://local.demo/demo/common/PROP-017"
                );
                assert_eq!(loser.unwrap_err().0, TARGET_EXISTS);
            });
            let dir = root.path().join("vibevm/vibespecs/common");
            assert!(dir.join("PROP-017-a.xml").is_file());
            assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
        }
    }

    fn late<const REPLACE: bool>(stage: &mut PreparedFile) -> Result<CommittedFile, CommitFailure> {
        let receipt = stage.commit_new()?;
        if REPLACE {
            let p = receipt.path();
            let bytes = fs::read(&p).unwrap();
            fs::remove_file(&p).unwrap();
            fs::write(&p, bytes).unwrap();
            assert!(!receipt.matches_current().unwrap());
        }
        Err(CommitFailure::Published {
            receipt: Box::new(receipt),
            source: anyhow::anyhow!("downstream failure"),
        })
    }
    #[test]
    #[specmark::spec(
        verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-NEW-CREATE-ONLY"
    )]
    fn foundation_new_transaction_late_failure() {
        for (foreign, publish) in [(false, late::<false> as Publish), (true, late::<true>)] {
            let root = fixture();
            let base = root.path().join("vibevm");
            fs::create_dir(&base).unwrap();
            let a = args(root.path(), "new/a.xml");
            let p = base.join("vibespecs/new/a.xml");
            let err = create(&a, || {}, || {}, publish).unwrap_err().1;
            assert!(err.contains("downstream failure"));
            if cfg!(windows) && !foreign {
                assert!(!base.join("vibespecs").exists());
            } else {
                assert_eq!(
                    fs::read_to_string(&p).unwrap(),
                    document(&a, DocumentForm::Xml).unwrap()
                );
                for path in p.ancestors().take(3) {
                    assert!(err.contains(&path.display().to_string()), "{err}");
                }
            }
            assert!(base.is_dir());
        }
    }
}
