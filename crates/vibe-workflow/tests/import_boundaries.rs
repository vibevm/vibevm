specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-KIRO-AND-SCHEMAS");
use progress_core::model::ArtifactRequirements;
use progress_core::{evidence::NoEvidence, parse::parse_document, terminal::counts_for_doc};
use serde_json::{Value, json};
use specmark::spec;
use std::{fs, path::Path};
use vibe_workflow::tracks::import_schemas::preview;
use vibe_workflow::{diagnose::diagnose, state::sha256, tracks::import_kiro};

const REQ: &str = ".kiro/specs/orders/requirements.md";
const STEER: &str = ".kiro/steering/orders.md";
const DOC: &str = "spec://org.acme/orders/common/Orders";
const RULES: &[&str] = &[
    "REQ-1: WHEN an order is empty, the service SHALL reject it.\n",
    "REQ-2: Be helpful.\n",
    "CAP-3: wHiLe inventory is locked, the service shall queue writes.\r\n",
    "REQ-4: if the café is closed, Then the client sHaLl retry.\n",
    "The client SHALL display a receipt.\n",
    "IF fuel is low then the pump SHALL stop.\n",
    "WHILE idle, SHALL rest.\n",
    "REQ-8: IF open, THEN the service SHALL   \r\n",
    "REQ-9: WHEN , a client SHALL stop.",
];
const NOTE: &str = "Prefer clear order messages.\n";

fn put(root: &Path, path: &str, data: &[u8]) {
    let dest = root.join(path);
    fs::create_dir_all(dest.parent().unwrap()).unwrap();
    fs::write(dest, data).unwrap();
}
fn diagnose_kiro(root: &Path) -> Value {
    let domain = diagnose(root)
        .unwrap()
        .domains
        .into_iter()
        .find(|r| r.level == "L4c")
        .unwrap();
    json!(domain.import_preview.unwrap())
}
fn mapping(row: &Value, id: &str) -> Value {
    json!({"locator":row["locator"],"source_id":row["source_id"],"origin_space":row["origin_space"],"source_path":row["source_path"],"target":format!("{DOC}#{id}"),"input":"","expected_output":""})
}
fn observations(root: &Path, maps: Value) {
    put(
        root,
        "observations/import.json",
        &serde_json::to_vec(&json!({"schema":1,"document":DOC,"mappings":maps,"witnesses":[]}))
            .unwrap(),
    );
}
fn is_terminal(row: &Value) -> bool {
    let status = row["status"].as_str().unwrap();
    let requires = row["requires"].as_str().unwrap();
    let text = format!("# Orders {{#orders}}\n\n@fact:Order @requires:{requires} @{status}\n");
    let counts = counts_for_doc(&parse_document("orders.md", &text), &NoEvidence);
    assert_eq!(counts.unclassified, 0);
    counts.terminal == 1
}

#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-KIRO-AND-SCHEMAS")]
fn kiro_preserves_ears_and_unknowns() {
    let text = RULES.concat();
    let mut files = vec![
        (REQ.into(), text.as_bytes().to_vec()),
        (STEER.into(), NOTE.as_bytes().to_vec()),
        (".kiro/specs/orders/design.md".into(), vec![0xff]),
        (".kiro/steering/cache/ignored.md".into(), vec![0xff]),
    ];
    let preview = json!(import_kiro::preview(&files).unwrap());
    files.reverse();
    assert_eq!(preview, json!(import_kiro::preview(&files).unwrap()));
    let rows = preview["candidates"].as_array().unwrap();
    assert_eq!(rows.len(), 4);
    for (row, (n, id, trigger, condition, subject, response)) in rows.iter().zip([
        (
            1,
            Some("REQ-1"),
            Some("WHEN"),
            Some("an order is empty"),
            "the service",
            "reject it.",
        ),
        (
            3,
            Some("CAP-3"),
            Some("WHILE"),
            Some("inventory is locked"),
            "the service",
            "queue writes.",
        ),
        (
            4,
            Some("REQ-4"),
            Some("IF"),
            Some("the café is closed"),
            "the client",
            "retry.",
        ),
        (5, None, None, None, "The client", "display a receipt."),
    ]) {
        assert_eq!(row["source_path"], REQ);
        assert_eq!(row["source_sha256"], sha256(text.as_bytes()));
        assert_eq!(row["locator"], format!("{REQ}:L{n}-L{n}"));
        assert_eq!(row["body"], RULES[n - 1]);
        assert_eq!(row["source_id"], json!(id));
        assert_eq!(row["trigger"], json!(trigger));
        assert_eq!(row["condition"], json!(condition));
        assert_eq!(row["subject"], subject);
        assert_eq!(row["response"], response);
        assert_eq!(row["requires"], "implementation,verification");
        assert_eq!(row["status"], "spec/done");
        assert!(!is_terminal(row));
    }
    let errors = preview["diagnostics"].as_array().unwrap();
    assert_eq!(errors.len(), 5);
    for (d, n) in errors.iter().zip([2, 6, 7, 8, 9]) {
        assert_eq!(d["code"], "unknown");
        assert_eq!(d["body"], RULES[n - 1]);
        assert_eq!(d["locator"], format!("{REQ}:L{n}-L{n}"));
    }
    assert_eq!(errors[0]["source_id"], "REQ-2");
    let notes = preview["context"].as_array().unwrap();
    assert_eq!(notes.len(), 1);
    let note = &notes[0];
    assert_eq!(note["body"], NOTE);
    assert_eq!(note["locator"], format!("{STEER}:L1-L1"));
    assert_eq!(note["source_sha256"], sha256(NOTE.as_bytes()));
    assert!(note.get("status").is_none());

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    for (name, bytes) in &files {
        put(root, name, bytes);
    }
    let mut diagnosed = diagnose_kiro(root);
    assert!(!diagnosed["setup_actions"].as_array().unwrap().is_empty());
    diagnosed["setup_actions"] = json!([]);
    assert_eq!(diagnosed, preview);
    observations(root, json!([mapping(&rows[0], "Reject")]));
    let req_only = diagnose_kiro(root);
    assert_eq!(req_only["candidates"].as_array().unwrap().len(), 4);
    assert_eq!(req_only["candidates"][0]["mapping"], "proposed");
    observations(
        root,
        json!([mapping(&rows[0], "Reject"), mapping(note, "Messages")]),
    );
    let mapped = diagnose_kiro(root);
    let all = mapped["candidates"].as_array().unwrap();
    assert_eq!(all.len(), 5);
    let norm = &all[4];
    assert_eq!(norm["mapping"], "proposed");
    assert_eq!(norm["locator"], note["locator"]);
    assert_eq!(norm["body"], NOTE);
    assert_eq!(norm["requires"], "specification");
    assert_eq!(norm["audience"], "agent");
    assert_eq!(norm["status"], "spec/done");
    assert!(is_terminal(norm));
    observations(root, json!([mapping(&errors[0], "Helpful")]));
    let refused = diagnose(root).unwrap().domains.remove(0);
    assert!(refused.import_preview.is_none() && !refused.missing.is_empty());
    assert!(!root.join("vibevm").exists());
    for (path, bytes) in &files {
        assert_eq!(fs::read(root.join(path)).unwrap(), *bytes);
    }
}

macro_rules! samples { ($($path:literal => $text:literal),* $(,)?) => { [$(($path, $text)),*] }; }

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-KIRO-AND-SCHEMAS"
)]
fn structured_schema_declarations_are_data() {
    let samples = samples![
        "orders.openapi.json" => "{\"openapi\":\"3.0.3\",\"paths\":{\"/orders\":{\"get\":{\"operationId\":\"listOrders\"}}}}\n",
        "orders.schema.json" => "{\"type\":\"object\",\"properties\":{\"id\":{\"type\":\"string\"},\"other\":{\"$ref\":\"remote.json\"}},\"required\":[\"id\"]}\n",
        "orders.openapi.yaml" => "openapi: 3.0.3\npaths:\n  \"/returns\": # independent YAML-only operation\n    post:\n      operationId: createReturn\n",
        "indent.openapi.yaml" => "openapi: 3.0.3\npaths:\n   /a:\n     get:\n    post:\n",
        "alias.openapi.yaml" => "openapi: 3.0.3\npaths:\n  /a: *foreign\n",
        "sequence.openapi.yaml" => "openapi: 3.0.3\npaths:\n  /a:\n    get:\n      operationId: [one, two]\n",
        "comment.openapi.yaml" => "'openapi': 3.0.3\npaths:\n  '/a#b':\n    get:\n      operationId: 'it''s #data' # a comment\n",
    ];
    let files: Vec<_> = samples
        .iter()
        .map(|(p, s)| (p.to_string(), s.as_bytes().to_vec()))
        .collect();
    let original = files.clone();
    let p = preview(&files);
    let mut reversed = files.clone();
    reversed.reverse();
    let again = preview(&reversed);
    let encode = |v| serde_json::to_vec(v).unwrap();
    assert_eq!(encode(&p), encode(&again));
    reversed.reverse();
    assert_eq!(reversed, original);
    assert_eq!(files, original);
    let rows = &p.candidates;
    assert_eq!(rows.len(), 5);
    let ids = ["GET /a#b", "GET /orders", "POST /returns", "id", "other"];
    for (row, id) in rows.iter().zip(ids) {
        assert_eq!(row["source_id"], id);
    }
    assert_eq!(rows[0]["declaration"]["operationId"], "it's #data");
    assert_eq!(rows[1]["declaration"]["operationId"], "listOrders");
    assert_eq!(rows[2]["declaration"]["operationId"], "createReturn");
    for (r, loc) in rows[1..].iter().zip([
        "orders.openapi.json:B39-B73",
        "orders.openapi.yaml:B70-B112",
        "orders.schema.json:B31-B53",
        "orders.schema.json:B54-B84",
    ]) {
        assert_eq!(r["locator"], loc);
    }
    assert_eq!(rows[3]["declaration"]["required"], true);
    assert_eq!(rows[3]["declaration"]["type"], "string");
    assert_eq!(rows[4]["declaration"]["required"], false);
    assert_eq!(rows[4]["declaration"]["constraints"]["$ref"], "remote.json");
    assert_eq!(p.diagnostics.len(), 4);
    for i in [3, 4, 5] {
        let (path, raw) = samples[i];
        assert!(
            p.diagnostics
                .iter()
                .any(|d| d["body"] == raw && d["locator"] == format!("{path}:B0-B{}", raw.len()))
        );
    }
    assert!(
        p.diagnostics
            .iter()
            .any(|d| d["locator"] == "orders.schema.json:B63-B83"
                && d["body"] == r#""$ref":"remote.json""#)
    );
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    for (path, bytes) in &files {
        fs::write(root.join(path), bytes).unwrap();
    }
    fs::create_dir(root.join("observations")).unwrap();
    let document = "spec://org.acme/demo/domain";
    let choices = [
        "specification,implementation,verification",
        "specification,external",
        "specification",
    ];
    validate_mappings(root, rows, document, choices);
    for (path, bytes) in files {
        assert_eq!(fs::read(root.join(path)).unwrap(), bytes);
    }
    assert!(!root.join("vibe.toml").exists());
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-KIRO-AND-SCHEMAS"
)]
fn kiro_and_four_schemas_are_deterministic_data() {
    let samples = samples![
        "orders.proto" => "syntax = \"proto3\"; message Order { string id = 1; } service Orders { rpc Get (Order) returns (Order); }\n",
        "orders.sql" => "CREATE TABLE orders (id INTEGER PRIMARY KEY, label TEXT NOT NULL);\n",
        "orders.openapi.json" => "{\"openapi\":\"3.0.3\",\"paths\":{\"/orders\":{\"get\":{\"operationId\":\"listOrders\"}}}}\n",
        "orders.schema.json" => "{\"type\":\"object\",\"properties\":{\"id\":{\"type\":\"string\"},\"other\":{\"$ref\":\"remote.json\"}},\"required\":[\"id\"]}\n",
        "orders.openapi.yaml" => "openapi: 3.0.3\npaths:\n  /returns:\n    post:\n      operationId: createReturn\n",
        ".kiro/specs/orders/requirements.md" => "REQ-1: WHEN an order is empty, the service SHALL reject it.\nREQ-2: Be helpful.\n",
        ".kiro/steering/orders.md" => "Prefer clear order messages.\n",
        "broken.proto" => "// message Pretend {}\nmessage Mixed { Missing other = 2; string zero = 0; string ok = 3; }\nmessage Broken { string swallowed = 4;\n",
        "mixed.sql" => "ALTER TABLE foo DROP COLUMN bar;\nCREATE TABLE broken (bad TEXT;\n-- CREATE TABLE pretend(id INT);\nCREATE TABLE notes (\"a,b\" TEXT UNIQUE, parent INT NULL, FOREIGN KEY (parent) REFERENCES orders(id), CHECK ((\"a,b\" <> 'it''s -- /*,;)')));\n",
    ];
    let mut files: Vec<_> = samples
        .iter()
        .map(|(p, s)| (p.to_string(), s.as_bytes().to_vec()))
        .collect();
    use vibe_workflow::tracks::import_dialect::preview_boundaries;
    let p = preview_boundaries(&files).unwrap();
    assert!(p.candidates.iter().any(|r| r["source_id"] == "REQ-1"));
    assert_eq!(p.context[0]["body"], NOTE);
    files.reverse();
    assert_eq!(
        serde_json::to_vec(&p).unwrap(),
        serde_json::to_vec(&preview_boundaries(&files).unwrap()).unwrap()
    );
    for rows in [&p.candidates, &p.diagnostics] {
        assert!(
            rows.iter()
                .map(|r| (
                    r["source_path"].as_str().unwrap(),
                    r["locator"].as_str().unwrap()
                ))
                .is_sorted()
        );
        for r in rows {
            let (path, text) = samples
                .iter()
                .find(|(path, _)| r["source_path"] == *path)
                .unwrap();
            let raw = r["body"].as_str().unwrap();
            if path.starts_with(".kiro/") {
                let n = text
                    .lines()
                    .position(|line| line == raw.trim_end())
                    .unwrap()
                    + 1;
                assert_eq!(r["locator"], format!("{path}:L{n}-L{n}"));
                continue;
            }
            assert!(
                text.match_indices(raw)
                    .any(|(i, _)| r["locator"] == format!("{path}:B{i}-B{}", i + raw.len())),
                "{r}"
            );
        }
    }
    let row = |id: &str| p.candidates.iter().find(|r| r["source_id"] == id).unwrap();
    assert_eq!(
        row("Order.id")["declaration"],
        json!({"message":"Order","field":"id","type":"string","number":1})
    );
    assert_eq!(
        row("Orders.Get")["declaration"],
        json!({"service":"Orders","rpc":"Get","request":"Order","return":"Order"})
    );
    for (id, kind) in [
        ("orders.id", "primary key"),
        ("orders.label", "not null"),
        ("notes.\"a,b\"", "unique"),
        ("notes.parent", "null"),
    ] {
        assert_eq!(row(id)["declaration"]["constraints"][0]["kind"], kind);
    }
    for (kind, raw) in [
        ("foreign key", "FOREIGN KEY (parent) REFERENCES orders(id)"),
        ("check", "CHECK ((\"a,b\" <> 'it''s -- /*,;)'))"),
    ] {
        assert!(
            p.candidates
                .iter()
                .any(|r| r["body"] == raw && r["declaration"]["constraints"][0]["kind"] == kind)
        );
    }
    for raw in [
        "Missing",
        "string zero = 0;",
        "message Broken { string swallowed = 4;\n",
        "ALTER TABLE foo DROP COLUMN bar;",
        "CREATE TABLE broken (bad TEXT;",
        "REFERENCES orders(id)",
        "\"$ref\":\"remote.json\"",
    ] {
        assert!(
            p.diagnostics
                .iter()
                .any(|d| d["code"] == "unknown" && d["body"] == raw),
            "missing {raw}"
        );
    }
    assert_eq!(row("Mixed.ok")["declaration"]["number"], 3);
    assert!(p.candidates.iter().all(|r| r["evidence_for"] == "unknown"
        && r["evidence_against"] == "unknown"
        && r["reflexion"] == "unknown"));
    let tmp = tempfile::tempdir().unwrap();
    for (path, text) in samples {
        put(tmp.path(), path, text.as_bytes());
    }
    fs::create_dir(tmp.path().join("observations")).unwrap();
    let selected: Vec<_> = [
        "Orders.Get",
        "orders.id",
        "GET /orders",
        "POST /returns",
        "id",
    ]
    .map(|id| row(id).clone())
    .into();
    validate_mappings(
        tmp.path(),
        &selected,
        "spec://org.acme/demo/domain",
        [
            "specification,implementation,verification",
            "specification,external",
            "specification",
        ],
    );
}

fn validate_mappings(root: &std::path::Path, rows: &[Value], document: &str, choices: [&str; 3]) {
    for row in rows {
        assert_eq!(row["status"], "spec/done");
        assert_eq!(row["requires_choices"], json!(choices));
        assert!(row["requires"].is_null() && row["ref"].is_null());
        assert_eq!(row["reflexion"], "unknown");
        let map = json!({"source_path":row["source_path"],"locator":row["locator"],"source_id":row["source_id"],"origin_space":"boundary","target":format!("{document}#Selected"),"input":"","expected_output":""});
        let observe = |map: &Value| {
            let data = json!({"schema":1,"document":document,"mappings":[map],"witnesses":[]});
            fs::write(root.join("observations/import.json"), data.to_string()).unwrap();
            diagnose(root).unwrap().domains.remove(0).import_preview
        };
        for csv in choices {
            let mut selected = map.clone();
            selected["requires"] = json!(csv);
            if csv == "specification,external" {
                selected["ref"] = json!("owner-selected-contract");
            }
            let view = observe(&selected).unwrap();
            let proposed = |r: &&Value| r["mapping"] == "proposed";
            let mapped = view.candidates.iter().find(proposed).unwrap();
            assert_eq!(mapped["source_id"], row["source_id"]);
            assert_eq!(mapped["ref"], selected["ref"]);
            let parsed =
                ArtifactRequirements::parse_csv(mapped["requires"].as_str().unwrap()).unwrap();
            assert_eq!(parsed.to_csv(), csv);
            let status = mapped["status"].as_str().unwrap();
            let (stage, state) = status.split_once('/').unwrap();
            let reference = mapped["ref"]
                .as_str()
                .map_or_else(String::new, |r| format!(" ref=\"{r}\""));
            let fact = format!(
                "@fact:S boundary @requires:{csv} <status stage=\"{stage}\" state=\"{state}\"{reference}/>\n"
            );
            let checked = parse_document("selected.md", &fact);
            assert_eq!(checked.error_count(), 0, "{:?}", checked.issues);
            assert_eq!(
                checked.blocks[0].facts[0]
                    .requirements
                    .as_ref()
                    .unwrap()
                    .to_csv(),
                csv
            );
        }
        let absent = observe(&map).unwrap();
        assert!(absent.candidates.iter().all(|r| r["mapping"] != "proposed"));
        for (csv, reference) in [
            ("external,specification", Some("owner")),
            ("specification,external", Some(" ")),
            ("specification,external", None),
        ] {
            let mut invalid = map.clone();
            invalid["requires"] = json!(csv);
            invalid["ref"] = json!(reference);
            assert!(observe(&invalid).is_none());
        }
    }
}
