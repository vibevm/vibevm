//! Bounded diagnosis presentation; the kernel and legacy transports retain all evidence.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE");
use serde_json::{Value, json};
use vibe_workflow::diagnose::Diagnosis;

fn label(s: &str) -> String {
    s.chars()
        .take(80)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

pub(super) fn view(d: &Diagnosis) -> Value {
    let mut rows = Vec::new();
    let mut size = 0;
    for r in &d.domains {
        let absent = || json!("not_scanned");
        let row = json!({"domain":label(&r.domain),"coverage":r.level,
            "active_changes":r.active_changes.as_ref().map(|ids| json!(ids.iter().take(3).map(|v| label(v)).collect::<Vec<_>>())).unwrap_or_else(absent),
            "active_change_count":r.active_changes.as_ref().map(|ids|json!(ids.len())).unwrap_or_else(absent),
            "import_candidates_count":r.import_preview.as_ref().map(|p|json!(p.candidates.len())).unwrap_or_else(absent),
            "blocker_count":r.missing.len(),"top_blockers":r.missing.iter().take(2).map(|v|label(v)).collect::<Vec<_>>()});
        size += row.to_string().len() + 1;
        if size > 4400 {
            break;
        }
        rows.push(row);
    }
    json!({"schema":1,"domain_count":d.domains.len(),"truncated":rows.len()!=d.domains.len(),"domains":rows,"next_command":"vibe workflow list"})
}
