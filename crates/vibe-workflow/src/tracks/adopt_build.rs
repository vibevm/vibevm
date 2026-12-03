//! Local, isolated single-file characterization adapter. No command comes from an ACK.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-R-BROWNFIELD-RECOVERY");
use super::{Error, Import, InvalidState, Result, invalid, sha256};
use crate::{
    model::StepOutcome,
    portable::Bundle,
    state::Workflow,
    tracks::import_dialect::promotion::{blob, read},
};
use serde_json::{Value, json};
use vibe_safefs::Project;

impl Import {
    pub(crate) fn build_area(&self) -> Result<Vec<String>> {
        Ok(if self.row["requires"] == "implementation,verification" {
            vec![
                self.row["sidecar"]["claims"][0]["run_witness"]["implementation_path"]
                    .as_str()
                    .ok_or(Error::PrerequisiteMissing)?
                    .into(),
            ]
        } else {
            vec![]
        })
    }
}
// Executing repository code in the consumer would expose the owner trust store and
// unrelated cohorts. Feed only the one reviewed source to a networkless, read-only VM.
fn run(source: &[u8], input: &str) -> Result<Value> {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    if source.len() > 128 * 1024 {
        return Err(InvalidState);
    }
    let mut child = Command::new("/usr/bin/timeout")
        .current_dir("/")
        .env_clear()
        .args([
            "-k",
            "1",
            "8",
            "/usr/bin/prlimit",
            "--as=134217728",
            "--cpu=3",
            "--",
            "/usr/bin/bwrap",
            "--unshare-all",
            "--unshare-user",
            "--disable-userns",
            "--die-with-parent",
            "--new-session",
            "--cap-drop",
            "ALL",
            "--ro-bind",
            "/usr",
            "/usr",
            "--symlink",
            "usr/lib",
            "/lib",
            "--symlink",
            "usr/lib64",
            "/lib64",
            "--dev",
            "/dev",
            "--proc",
            "/proc",
            "--",
            "/usr/bin/prlimit",
            "--nproc=1",
            "--",
            "/usr/bin/python3",
            "-I",
            "-S",
            "-",
            input,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(invalid)?;
    let mut stdin = child.stdin.take().ok_or(InvalidState)?;
    let mut stdout = child.stdout.take().ok_or(InvalidState)?;
    let (output, status) = std::thread::scope(|s| -> Result<_> {
        let writer = s.spawn(move || stdin.write_all(source));
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut std::io::Read::take(&mut stdout, 65537), &mut bytes)
            .map_err(invalid)?;
        drop(stdout);
        let status = child.wait().map_err(invalid)?;
        let _ = writer.join().map_err(invalid)?;
        Ok((bytes, status))
    })?;
    if output.len() > 65536 {
        return Err(InvalidState);
    }
    Ok(
        json!({"exit":status.code(),"stdout":std::str::from_utf8(&output).map_err(invalid)?,"source_sha256":sha256(source),"stdout_sha256":sha256(&output)}),
    )
}
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-R-BROWNFIELD-RECOVERY"
)]
pub(crate) fn build(
    choice: &Import,
    p: &Project,
    w: &mut Workflow,
    b: &mut Bundle,
) -> Result<bool> {
    let claim = &choice.row["sidecar"]["claims"][0];
    let mut record = json!({"selection":choice.request_hash,"subject_revision":choice.base,"witnesses":[],"passed":true});
    if let Some(path) = choice.build_area()?.first() {
        let input = claim["observation"]["input"].as_str().ok_or(InvalidState)?;
        let original = run(&blob(p, &choice.base, path)?, input)?;
        let selected = run(&read(p, path)?, input)?;
        let actual = |v: &Value| {
            v["stdout"]
                .as_str()
                .map(|s| s.strip_suffix('\n').unwrap_or(s).to_owned())
        };
        let passed = original["exit"] == 0
            && selected["exit"] == 0
            && original["stdout"] == claim["run_witness"]["stdout"]
            && actual(&selected).as_deref() == choice.row["answer"].as_str();
        record["witnesses"] = json!([original, selected]);
        record["path"] = json!(path);
        record["input"] = json!(input);
        record["passed"] = json!(passed);
    }
    let bytes = serde_json::to_vec(&record).map_err(invalid)?;
    b.insert("evidence/adopt-build.json".into(), bytes.clone());
    if record["passed"] != true {
        let failure = sha256(&bytes);
        let repeat =
            w.repair_history.contains(&failure) || w.repair_history.len() >= w.max_retries as usize;
        w.outcome = if repeat {
            StepOutcome::HaltedRepeat
        } else {
            w.repair_history.push(failure);
            StepOutcome::RepairNeeded
        };
        w.prompt.as_mut().ok_or(InvalidState)?.body="Repair the selected implementation and rerun. The characterization or acceptance output did not match; the fold is blocked.".into();
        return Ok(false);
    }
    Ok(true)
}
pub(crate) fn verify_build(choice: &Import, p: &Project, r: &Value) -> Result<()> {
    if r["subject_revision"] != choice.base
        || r["selection"] != choice.request_hash
        || r["passed"] != true
    {
        return Err(Error::StaleApproval);
    }
    if let Some(path) = choice.build_area()?.first()
        && (r["path"] != *path || r["witnesses"][1]["source_sha256"] != sha256(&read(p, path)?))
    {
        return Err(Error::StaleApproval);
    }
    Ok(())
}
