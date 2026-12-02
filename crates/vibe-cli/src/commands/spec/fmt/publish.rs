specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-CANONICAL");

use super::{preflight::Input, refusal};
use anyhow::{Result, ensure};
use vibe_dialect::Diagnostic;
use vibe_safefs::{CommitFailure, CommittedFile, PreparedFile};

struct Change<'a> {
    input: &'a Input,
    output: PreparedFile,
    backup: Option<PreparedFile>,
    receipt: Option<CommittedFile>,
}

impl Change<'_> {
    fn commit(&mut self) -> Result<()> {
        match self.output.commit_replace() {
            Ok(receipt) => self.receipt = Some(receipt),
            Err(CommitFailure::Published { receipt, source }) => {
                self.receipt = Some(*receipt);
                return Err(source.context("verifying replacement"));
            }
            Err(e) => return Err(e.into()),
        }
        Ok(())
    }

    fn restore(&mut self, receipt: CommittedFile) -> Result<()> {
        self.input.recheck_location()?;
        // A later backup's cleanup can fail after this one's successful discard.
        let backup = match &mut self.backup {
            Some(backup) => backup,
            None => self.backup.insert(self.input.backup()?),
        };
        // Bounded cooperative check before held rename, not an atomic compare-and-swap.
        ensure!(
            receipt.matches_current()?,
            "replacement no longer matches; left untouched"
        );
        backup.commit_replace()?;
        Ok(())
    }
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-CANONICAL")]
pub(super) fn write(inputs: &[Input]) -> Vec<Diagnostic> {
    publish_batch(inputs, |_| Ok(()))
}

fn publish_batch(
    inputs: &[Input],
    mut before_publish: impl FnMut(usize) -> Result<()>,
) -> Vec<Diagnostic> {
    let mut changes = Vec::new();
    let mut errors = Vec::new();
    for input in inputs {
        match input.stages() {
            Ok(Some((output, backup))) => changes.push(Change {
                input,
                output,
                backup: Some(backup),
                receipt: None,
            }),
            Ok(None) => (),
            Err(e) => {
                errors.push(refusal(input.path(), format!("preparing batch: {e:#}")));
                break;
            }
        }
    }
    if errors.is_empty() {
        for (index, change) in changes.iter_mut().enumerate() {
            let verify = before_publish(index).and_then(|_| {
                if index == 0 {
                    // Include unchanged inputs in the last whole-batch selection and byte check.
                    for input in inputs {
                        if let Err(e) = input.recheck() {
                            anyhow::bail!("rechecking {}: {e:#}", input.path());
                        }
                    }
                } else {
                    change.input.recheck()?;
                }
                change.commit()
            });
            if let Err(e) = verify {
                errors.push(refusal(change.input.path(), format!("publishing: {e:#}")));
                break;
            }
        }
    }
    if errors.is_empty() {
        for change in &mut changes {
            if let Some(backup) = &mut change.backup
                && let Err(e) = backup.discard()
            {
                errors.push(refusal(
                    change.input.path(),
                    format!("discarding backup: {e:#}"),
                ));
                break;
            }
            change.backup = None;
        }
    }
    if !errors.is_empty() {
        for change in changes.iter_mut().rev() {
            if let Some(receipt) = change.receipt.take()
                && let Err(e) = change.restore(receipt)
            {
                errors.push(refusal(
                    change.input.path(),
                    format!("restoration unresolved: {e:#}"),
                ));
            }
            for stage in std::iter::once(&mut change.output).chain(&mut change.backup) {
                if let Err(e) = stage.discard() {
                    errors.push(refusal(
                        change.input.path(),
                        format!("discarding stage: {e:#}"),
                    ));
                }
            }
        }
    }
    errors
}

#[cfg(test)]
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-CANONICAL")]
fn foundation_fmt_batch_publish_rollback() -> Result<()> {
    use std::fs;
    for foreign in [false, true] {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().canonicalize()?;
        let dir = root.join("vibevm/vibespecs");
        fs::create_dir_all(&dir)?;
        fs::write(
            root.join("vibe.toml"),
            "[project]\ngroup='local.demo'\nname='demo'\nversion='1.0.0'\n",
        )?;
        let old = "<spec xmlns=\"https://vibevm.org/spec/1\"><title id=\"root\">A</title></spec>";
        let paths: Vec<_> = (0..33).map(|i| format!("{i:02}.xml")).collect();
        for path in &paths {
            fs::write(dir.join(path), old)?;
        }
        let mut errors = Vec::new();
        let inputs = super::preflight::batch(&root, paths, &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        let first = dir.join("00.xml");
        let mut foreign_stage = None;
        let errors = publish_batch(&inputs, |i| {
            if i == 0 {
                assert_eq!(fs::read_dir(&dir)?.count(), 33 + 66);
                return Ok(());
            }
            assert_eq!(i, 1);
            if foreign {
                let other = dir.join("foreign");
                fs::copy(&first, &other)?;
                fs::rename(other, &first)?;
                // Substitute a foreign staging name as well: cleanup must report it.
                let stage = fs::read_dir(&dir)?
                    .flatten()
                    .find(|e| e.file_name().to_string_lossy().starts_with(".vibe-stage-"))
                    .unwrap()
                    .path();
                fs::rename(&stage, root.join("moved-stage"))?;
                fs::write(&stage, "foreign stage")?;
                foreign_stage = Some(stage);
            }
            anyhow::bail!("injected failure before second replacement")
        });
        assert_eq!(errors[0].file.as_deref(), Some("01.xml"));
        assert!(errors[0].message.contains("injected failure"));
        if let Some(stage) = foreign_stage {
            assert!(errors.iter().any(|e| e.file.as_deref() == Some("00.xml")
                && e.message.contains("restoration unresolved")));
            assert!(errors.iter().any(|e| e.message.contains("discarding stage")
                && e.message.contains(stage.to_str().unwrap())));
            assert_eq!(fs::read_to_string(stage)?, "foreign stage");
            assert_eq!(
                fs::read_to_string(first)?,
                vibe_specdoc::xml_format_observation(old)?.0
            );
        } else {
            assert_eq!(errors.len(), 1);
            assert_eq!(fs::read_to_string(first)?, old);
            assert_eq!(fs::read_dir(&dir)?.count(), 33);
        }
        assert_eq!(fs::read_to_string(dir.join("01.xml"))?, old);
    }
    Ok(())
}
