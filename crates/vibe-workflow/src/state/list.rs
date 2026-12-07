//! Inventory only this project's locator namespace. Never initialize a store on read.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER");
use super::*;
use serde_json::json;

impl Store<'_> {
    pub fn list(&self) -> Result<Value> {
        ProjectPolicy::load(self.project)?;
        let mut rows = Vec::new();
        if let Some(dir) = safe(self.project.dir_if_present(&[".vibe", "workflow-local"]))? {
            self.private_paths(&[".vibe/workflow-local/"])?;
            let mut ids = safe(self.project.child_names(&dir))?;
            ids.sort();
            for id in ids.into_iter().filter(|id| wire::valid_id(id)) {
                let selected = self.local(&id).and_then(|local| self.selected(&id, &local));
                rows.push(match selected {
                    Ok(Some(s)) => json!({"id":id,"track":s.workflow.track,"status":s.workflow.outcome,"generation":s.commit.generation,"storage":s.locator.storage}),
                    other => json!({"id":id,"track":null,"generation":null,"storage":null,"status": if other.is_err() {"unavailable"} else {"incomplete"}}),
                });
            }
        }
        Ok(json!({"schema":1,"sessions":rows}))
    }
}
