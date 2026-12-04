//! Collect external import evidence on separately populated, disposable consumers.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#MIG-EVAL-CORPUS");
use super::*;
use anyhow::{Context, Result, ensure};
use std::collections::BTreeMap;
pub(super) const THREE: &str = "MIG-03-openspec-staged-fold";
pub(super) const FOUR: &str = "MIG-04-speckit-feature-to-domain";
pub(super) const FIVE: &str = "MIG-05-kiro-and-schema-import";
const IMPORT: &str = "requests/import.json";
const FR: &str = "specs/003-export/spec.md";

fn tree(root: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut files = BTreeMap::new();
    for e in walkdir::WalkDir::new(root).into_iter().filter_entry(|e| {
        !matches!(
            e.file_name().to_str(),
            Some(".git" | ".vibe" | "vibevm" | "requests" | "observations")
        )
    }) {
        let e = e?;
        if e.file_type().is_file()
            && !matches!(
                e.file_name().to_str(),
                Some(
                    ".gitignore"
                        | "vibe.toml"
                        | "vibe.lock"
                        | "AGENTS.md"
                        | "CLAUDE.md"
                        | "GEMINI.md"
                )
            )
        {
            let rel = e
                .path()
                .strip_prefix(root)?
                .to_str()
                .context("foreign path")?;
            files.insert(rel.into(), fs::read(e.path())?);
        }
    }
    Ok(files)
}
fn snapshot(a: &mut Arm, role: &str) -> Result<()> {
    let map: BTreeMap<_, _> = tree(&a.consumer())?
        .into_iter()
        .map(|(p, b)| (p, hex(&b)))
        .collect();
    a.artifact(role, &serde_json::to_vec(&map)?)?;
    Ok(())
}
fn preview(d: &Value) -> Result<&Value> {
    d["domains"]
        .as_array()
        .context("domains")?
        .iter()
        .find_map(|r| r.get("import_preview"))
        .context("import preview")
}
fn rows<'a>(p: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    p.get(key).and_then(Value::as_array).into_iter().flatten()
}
fn promotion(c: &Case, a: &mut Arm, p: &Value, arm: &str) -> Result<()> {
    let root = a.consumer();
    let (source, key) = match arm {
        "live" => ("Idle_timeout", "Idle_timeout"),
        "feature" => ("FR-001", "FR-001"),
        "constitution" => ("Decision_approval", "Decision_approval"),
        "ears" => ("REQ-1", "REQ-1"),
        "steering" => ("", "Messages"),
        "schema" => ("id", "OrderId"),
        _ => anyhow::bail!("unknown promotion {arm}"),
    };
    let target = format!("{DOC}#{key}");
    let maps:Vec<_>=rows(p,if arm=="steering"{"context"}else{"candidates"}).filter(|r|r["source_id"].as_str().unwrap_or_default()==source).map(|r|{
        let mut m=json!({"source_path":r["source_path"],"source_id":r["source_id"],"locator":r["locator"],"origin_space":r["origin_space"],"target":target,"input":"","expected_output":""});
        if arm=="schema" {m["requires"]=json!("specification,external");m["ref"]=json!("owner-contract");}
        if arm=="steering" {m["requires"]=json!("decision");} m
    }).collect();
    ensure!(
        maps.len() == if arm == "live" { 2 } else { 1 },
        "mapping count: {arm}"
    );
    let mapping = if arm == "live" {
        "openspec/observations/import.json"
    } else {
        "observations/import.json"
    };
    put(
        &root,
        mapping,
        json!({"schema":1,"document":DOC,"mappings":maps,"witnesses":[]}).to_string(),
    );
    file(a, "mapping", mapping);
    // Install only in this copy. The foreign input and baseline are committed before signing.
    put(
        &root,
        "vibe.toml",
        "[project]\ngroup='org.acme'\nname='demo'\nversion='1.0.0'\nprocess='vibesdd'\n[requires.packages]\n'flow:org.vibevm.world/vibesdd'='=1.0.15'\n",
    );
    let packs = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vibevm/vibepacks")
        .canonicalize()?;
    run!(c,a,0;"install","--registry",packs.to_str().context("registry path")?);
    run!(c,a,0;"spec","new","domain.xml","--title","Domain");
    put(&root, ".gitignore", ".vibe/\nrequests/\nvibevm/vibedeps/\n");
    git(&root, &["add", "."]);
    git(&root, &["commit", "-qm", "native baseline"]);
    let rev = git(&root, &["rev-parse", "HEAD"]);
    art(a, "revision", &rev);
    file(a, "before", FILE);
    let diagnosis = run!(c,a,0;"workflow","diagnose");
    let p = preview(&diagnosis)?;
    let r = rows(p, "candidates")
        .find(|r| r["mapping"] == "proposed" && r["target"] == target)
        .context("proposed unit")?;
    let why = "Accept the selected source unit";
    let frame = json!([
        "vibe-workflow-selection-v1",
        diagnosis["project_binding"],
        "import",
        p["domain"],
        target,
        r["locator"],
        r["origin_space"],
        p["preview_sha256"],
        p["subject_revision"],
        target,
        why
    ]);
    let sig = owner_key(&root).sign(&serde_json::to_vec(&frame)?);
    put(&root,IMPORT,json!({"schema":1,"action":"promote","domain":p["domain"],"target":target,"selection":{"locator":r["locator"],"origin_space":r["origin_space"],"preview_sha256":p["preview_sha256"],"subject_revision":p["subject_revision"],"answer":target,"rationale":why,"signer_id":"owner","signature_hex":hex(sig.as_ref())}}).to_string());
    file(a, "request", IMPORT);
    let w = run!(c,a,0;"workflow","start","--track","import","--creation-key","selected","--request",IMPORT,"--control-level","yolo");
    let id = format!("import-{}", text(&w, "session_id"));
    let dir = format!("vibevm/vibespecs/changes/{id}");
    let create: Vec<String> = serde_json::from_str(text(&w["prompt"], "body"))?;
    run!(c,a,0;"change","new","--id",&id,"--title",&create[6],"--slug","selected-import");
    let stage = ack(c, a, &w, json!({"change_id":id}));
    let mut lines = text(&stage["prompt"], "body").splitn(3, '\n').skip(1);
    let op: Vec<String> = serde_json::from_str(lines.next().context("operation")?)?;
    run!(c,a,0;"change","op","add","--change",&id,"--op-id","op-import","--target",&target,"--parent",DOC,"--title",&op[13],"--body",&op[15],"--kind","req","--key",key,"--pin");
    let payload = format!("{dir}/payload/op-import.xml");
    put(&root, &payload, lines.next().context("issued payload")?);
    file(a, "payload", &payload);
    file(a, "delta", &format!("{dir}/delta.toml"));
    file(a, "staged", FILE);
    snapshot(a, "foreign-staged")?;
    art(a, "facts-payload", facts(DOC, &root, &payload).to_string());
    let observe = json!({"observe":true});
    let plan = ack(c, a, &stage, observe.clone());
    for verb in ["review", "check"] {
        run!(c,a,0;"change",verb,&id,"--against",&rev);
    }
    run!(c,a,1;"change","apply",&id);
    run!(c,a,0;"change","apply",&id,"--plan-only");
    file(a, "planned", FILE);
    snapshot(a, "foreign-planned")?;
    let apply = ack(c, a, &plan, observe.clone());
    run!(c,a,0;"change","apply",&id);
    let close = ack(c, a, &apply, observe.clone());
    run!(c,a,0;"change","close",&id);
    ack(c, a, &close, observe);
    run!(c,a,0;"units","--space","baseline","--key",key,"--address-prefix",&target);
    file(a, "after", FILE);
    art(a, "facts-after", facts(DOC, &root, FILE).to_string());
    snapshot(a, "foreign-after")
}
pub(super) fn collect(c: &mut Case, dir: &Path, corrupt: bool) -> Result<()> {
    let arms: &[&str] = match c.id {
        THREE => &["live"],
        FOUR => &["preview", "feature", "constitution"],
        FIVE => &["forward", "reverse", "ears", "steering", "schema"],
        _ => anyhow::bail!("unsupported {}", c.id),
    };
    for &arm in arms {
        let mut a = c.arm(arm)?;
        let root = a.consumer();
        let mut files: Vec<_> = tree(&dir.join("input"))?.into_iter().collect();
        if arm == "reverse" {
            files.reverse();
        }
        for (p, b) in files {
            if corrupt && arm == "preview" && p == FR {
                put(&root, &p, String::from_utf8(b)?.replace("FR-001", "FR-999"));
            } else {
                put(&root, &p, b);
            }
        }
        git(&root, &["init", "-q"]);
        git(&root, &["add", "."]);
        git(&root, &["commit", "-qm", "tracked foreign input"]);
        image(&mut a, "initial");
        snapshot(&mut a, "foreign-before")?;
        let d = run!(c,&mut a,0;"workflow","diagnose");
        image(&mut a, "previewed");
        snapshot(&mut a, "foreign-previewed")?;
        art(&mut a, "facts-before", facts(DOC, &root, FILE).to_string());
        if !matches!(arm, "preview" | "forward" | "reverse") {
            promotion(c, &mut a, preview(&d)?, arm)?;
        }
        c.finish_arm(a)?;
    }
    Ok(())
}
