//! Exact source and destination snapshots binding standalone skill consent.
#![deny(unsafe_code)]
use super::*;
impl DeclaredSkillProjection {
    /// Bind consent to selected sources, current target bytes and ownership receipts.
    pub fn consent_snapshot(&self, remove: bool) -> Result<serde_json::Value> {
        let mut rows = Vec::new();
        for task in &self.tasks {
            let Some(root) = task
                .agent
                .skills_root(task.scope, Some(&self.project_root))?
            else {
                continue;
            };
            let target = root.join(&task.name);
            let current = crate::pkgskill::snapshot_dir(&target)?;
            let desired = if remove {
                None
            } else {
                Some(crate::pkgskill::snapshot_source(
                    &task.source,
                    &task.include,
                )?)
            };
            let receipt = crate::pkgskill::standalone_receipt_path(&root, &task.name);
            let receipt = match fs::read(&receipt) {
                Ok(bytes) => Some(bytes),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(e.into()),
            };
            rows.push(serde_json::json!({"provider":task.provider,"agent":task.agent.as_str(),
                "scope":task.scope.as_str(),"path":target,"before":current,"desired":desired,"receipt":receipt}));
        }
        let project_receipt = match fs::read(self.project_root.join(".vibe/package-skills.toml")) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        Ok(serde_json::json!({"remove":remove,"targets":rows,"project_receipt":project_receipt}))
    }
}
