#![deny(unsafe_code)]
//! Command-facing projection operations over the shared receipt owners.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-018#vibe-skill");
use super::*;
use specmark::spec;

impl DeclaredSkillProjection {
    fn partition_project_aliases(
        &self,
        provider: &str,
        name: &str,
    ) -> Result<(Vec<Agent>, Vec<Agent>)> {
        let mut capable = Vec::new();
        let mut skipped = Vec::new();
        for task in self.tasks.iter().filter(|task| {
            task.scope == Scope::Project && task.provider == provider && task.name == name
        }) {
            if task
                .agent
                .skills_root(Scope::Project, Some(&self.project_root))?
                .is_some()
            {
                capable.push(task.agent);
            } else {
                skipped.push(task.agent);
            }
        }
        Ok((capable, skipped))
    }

    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-018#CMD-SKILL-INSTALL")]
    pub fn install(&self, dry_run: bool) -> Result<Vec<PackageSkillReport>> {
        self.install_with_policy(false, dry_run)
    }
    pub fn install_with_policy(
        &self,
        discard: bool,
        dry_run: bool,
    ) -> Result<Vec<PackageSkillReport>> {
        let mut reports = Vec::new();
        let mut processed = std::collections::BTreeSet::new();
        for task in &self.tasks {
            if task.scope != Scope::Project
                && task
                    .agent
                    .skills_root(task.scope, Some(&self.project_root))?
                    .is_none()
            {
                reports.push(crate::pkgskill::skipped(
                    &task.name,
                    task.agent,
                    task.scope.as_str(),
                ));
                continue;
            }
            if task.scope == Scope::Project {
                if !processed.insert((task.provider.clone(), task.name.clone())) {
                    continue;
                }
                let (aliases, skipped) =
                    self.partition_project_aliases(&task.provider, &task.name)?;
                reports.extend(
                    skipped.into_iter().map(|agent| {
                        crate::pkgskill::skipped(&task.name, agent, task.scope.as_str())
                    }),
                );
                if aliases.is_empty() {
                    continue;
                }
                let binding = collect_project_skill_bindings(&self.project_root)?
                    .into_iter()
                    .find(|b| {
                        b.skill.provider.identity() == task.provider
                            && b.skill.decl.name == task.name
                    })
                    .ok_or_else(|| anyhow::anyhow!("selected project skill vanished"))?;
                reports.extend(crate::pkgskill::receipt::project_subset(
                    &self.project_root,
                    &binding,
                    &aliases,
                    self.adopt_matching,
                    dry_run,
                )?);
                continue;
            }
            let desired = crate::pkgskill::snapshot_source(&task.source, &task.include)?;
            reports.push(crate::pkgskill::activation::install_policy(
                crate::pkgskill::SkillProjectionTarget {
                    agent: task.agent,
                    scope: task.scope,
                    project: Some(&self.project_root),
                    dirs: &crate::agents::AgentUserDirectories::ambient(),
                },
                Some(&task.provider),
                &task.name,
                &desired,
                dry_run,
                discard,
            )?);
        }
        Ok(reports)
    }

    #[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-073#MANAGED-ACTIVATION")]
    pub fn activation_intent(
        &self,
        intent: &crate::activation::ActivationIntent,
        retain: bool,
    ) -> Result<()> {
        let mut groups = std::collections::BTreeMap::new();
        for task in &self.tasks {
            if task.scope == Scope::Project {
                let std::collections::btree_map::Entry::Vacant(group) =
                    groups.entry((task.provider.as_str(), task.name.as_str()))
                else {
                    continue;
                };
                let (aliases, _) = self.partition_project_aliases(&task.provider, &task.name)?;
                let aliases = group.insert(aliases);
                if aliases.is_empty() {
                    continue;
                }
                crate::pkgskill::receipt::project_group_intent(
                    &self.project_root,
                    &task.provider,
                    &task.name,
                    aliases,
                    intent,
                    false,
                )?;
            } else {
                crate::pkgskill::admit_managed_skill_activation(
                    task.agent,
                    task.scope,
                    Some(&self.project_root),
                    &task.provider,
                    &task.name,
                    intent,
                )?;
            }
        }
        if retain {
            let mut retained = Vec::new();
            for task in &self.tasks {
                let result = if task.scope == Scope::Project {
                    let Some(aliases) =
                        groups.remove(&(task.provider.as_str(), task.name.as_str()))
                    else {
                        continue;
                    };
                    if aliases.is_empty() {
                        continue;
                    }
                    crate::pkgskill::receipt::project_group_intent(
                        &self.project_root,
                        &task.provider,
                        &task.name,
                        &aliases,
                        intent,
                        true,
                    )
                } else {
                    crate::pkgskill::retain_managed_skill_activation(
                        task.agent,
                        task.scope,
                        Some(&self.project_root),
                        &task.provider,
                        &task.name,
                        intent,
                    )
                };
                result.map_err(|e|e.context(format!("retained intents [{}]; current retention unconfirmed; projection not attempted",retained.join(", "))))?;
                retained.push(format!(
                    "{}/{}:{}:{}",
                    task.provider,
                    task.name,
                    task.agent.as_str(),
                    task.scope.as_str()
                ));
            }
        }
        Ok(())
    }

    #[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-073#MANAGED-ACTIVATION")]
    pub fn activation(
        &self,
        request: Option<&crate::activation::ActivationIntent>,
        dry_run: bool,
    ) -> Result<Vec<crate::pkgskill::SkillActivationStatus>> {
        let mut rows = Vec::new();
        let mut processed = std::collections::BTreeSet::new();
        for task in &self.tasks {
            if task.scope == Scope::Project {
                let binding = collect_project_skill_bindings(&self.project_root)?
                    .into_iter()
                    .find(|b| {
                        b.skill.provider.identity() == task.provider
                            && b.skill.decl.name == task.name
                    })
                    .ok_or_else(|| anyhow::anyhow!("selected project skill vanished"))?;
                if let Some(request) = request {
                    if !processed.insert((task.provider.clone(), task.name.clone())) {
                        continue;
                    }
                    let aliases = self
                        .tasks
                        .iter()
                        .filter(|candidate| {
                            candidate.scope == Scope::Project
                                && candidate.provider == task.provider
                                && candidate.name == task.name
                        })
                        .map(|candidate| candidate.agent)
                        .collect::<Vec<_>>();
                    rows.extend(crate::pkgskill::receipt::project_group_activation(
                        &self.project_root,
                        &binding,
                        &aliases,
                        request,
                        dry_run,
                    )?);
                } else {
                    rows.push(crate::pkgskill::receipt::project_status(
                        &self.project_root,
                        &binding,
                        task.agent,
                    )?);
                }
                continue;
            }
            let row = if let Some(request) = request {
                let desired = crate::pkgskill::snapshot_source(&task.source, &task.include)?;
                crate::pkgskill::change_managed_skill_activation(
                    crate::pkgskill::SkillActivationTarget {
                        agent: task.agent,
                        scope: task.scope,
                        project: Some(&self.project_root),
                        provider: &task.provider,
                        name: &task.name,
                    },
                    &desired,
                    request,
                    dry_run,
                )?
            } else {
                crate::pkgskill::managed_skill_status(
                    task.agent,
                    task.scope,
                    Some(&self.project_root),
                    &task.provider,
                    &task.name,
                )?
            };
            rows.push(row);
        }
        Ok(rows)
    }

    /// Never silently apply only the resolvable subset of an explicit batch.
    pub fn validate_uninstall_selection(&self, names: &[String]) -> Result<()> {
        crate::skills::validate_uninstall(names)?;
        for name in names {
            if !self.tasks.iter().any(|t| &t.name == name) {
                bail!("missing uninstall target: {name}");
            }
        }
        Ok(())
    }

    fn validate_placements(&self) -> Result<()> {
        let mut names = BTreeMap::new();
        for task in &self.tasks {
            if names
                .insert(&task.name, &task.provider)
                .is_some_and(|p| p != &task.provider)
            {
                bail!("ambiguous skill provider for {}", task.name);
            }
        }
        crate::skills::validate_uninstall(&names.into_keys().cloned().collect::<Vec<_>>())?;
        Ok(())
    }

    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-018#CMD-SKILL-UNINSTALL")]
    pub fn uninstall(&self, dry_run: bool) -> Result<Vec<PackageSkillReport>> {
        self.validate_placements()?;
        let placements = || {
            let dirs = crate::agents::AgentUserDirectories::ambient();
            let mut paths = BTreeMap::new();
            for task in &self.tasks {
                let Some(root) = task.agent.skills_root_with_dirs(
                    task.scope,
                    Some(&self.project_root),
                    &dirs,
                )?
                else {
                    continue;
                };
                let anchor = if task.scope == Scope::Project {
                    &self.project_root
                } else {
                    dirs.home.as_ref().context("missing user home")?
                };
                let real = crate::skills::uninstall_placement(anchor, &root, &task.name)?;
                let display = vibe_core::machine_json_path(&root.join(&task.name));
                if paths
                    .insert(display, real.clone())
                    .is_some_and(|prior| prior != real)
                {
                    bail!("ambiguous skill placement spelling");
                }
            }
            Ok(paths)
        };
        let paths = placements()?;
        if dry_run {
            return self.preview_uninstall();
        }
        crate::pkgskill::receipt::remove_batch(&self.project_root, &paths, || {
            if placements()? != paths {
                bail!("skill placement changed since preview");
            }
            self.preview_uninstall()
        })
    }

    fn preview_uninstall(&self) -> Result<Vec<PackageSkillReport>> {
        let mut bindings = None;
        let mut reports = Vec::with_capacity(self.tasks.len());
        let mut processed = std::collections::BTreeSet::new();
        for task in &self.tasks {
            if task.scope != Scope::Project
                && task
                    .agent
                    .skills_root(task.scope, Some(&self.project_root))?
                    .is_none()
            {
                reports.push(crate::pkgskill::skipped(
                    &task.name,
                    task.agent,
                    task.scope.as_str(),
                ));
                continue;
            }
            if task.scope == Scope::Project {
                if !processed.insert((task.provider.clone(), task.name.clone())) {
                    continue;
                }
                let (aliases, skipped) =
                    self.partition_project_aliases(&task.provider, &task.name)?;
                reports.extend(
                    skipped.into_iter().map(|agent| {
                        crate::pkgskill::skipped(&task.name, agent, task.scope.as_str())
                    }),
                );
                if aliases.is_empty() {
                    continue;
                }
                if bindings.is_none() {
                    bindings = Some(collect_project_skill_bindings(&self.project_root)?);
                }
                let binding = bindings
                    .as_ref()
                    .unwrap()
                    .iter()
                    .find(|b| {
                        b.skill.provider.identity() == task.provider
                            && b.skill.decl.name == task.name
                    })
                    .ok_or_else(|| anyhow::anyhow!("selected project skill vanished"))?;
                reports.extend(crate::pkgskill::receipt::project_remove(
                    &self.project_root,
                    binding,
                    &aliases,
                    true,
                )?);
                continue;
            }
            reports.push(uninstall_package_skill(
                task.agent,
                task.scope,
                Some(&self.project_root),
                &task.name,
                true,
            )?);
        }
        Ok(reports)
    }

    #[cfg(test)]
    pub(super) fn install_with<F>(
        &self,
        dry_run: bool,
        mut project_one: F,
    ) -> Result<Vec<PackageSkillReport>>
    where
        F: FnMut(
            Agent,
            Scope,
            Option<&Path>,
            &str,
            &Path,
            &[String],
            bool,
        ) -> Result<PackageSkillReport, PackageSkillError>,
    {
        let mut reports = Vec::with_capacity(self.tasks.len());
        for task in &self.tasks {
            reports.push(project_one(
                task.agent,
                task.scope,
                Some(&self.project_root),
                &task.name,
                &task.source,
                &task.include,
                dry_run,
            )?);
        }
        Ok(reports)
    }
}

/// Inspect activation from inventory and receipts only; never hydrate or fetch skill sources.
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-073#MANAGED-ACTIVATION")]
pub fn declared_skill_activation_status(
    project_root: &Path,
    filter: &DeclaredSkillFilter<'_>,
    scope: Scope,
) -> Result<Vec<crate::pkgskill::SkillActivationStatus>> {
    let agents = filter.requested_agents()?;
    let mut rows = Vec::new();
    for skill in collect_declared_skills(project_root)? {
        if filter
            .provider
            .is_some_and(|p| p != skill.provider.identity())
            || (!filter.names.is_empty() && !filter.names.contains(&skill.decl.name))
        {
            continue;
        }
        for agent in skill_agents(&skill.decl, &agents)? {
            for concrete in scope.expand() {
                if concrete == Scope::Project {
                    let binding = ProjectSkillBinding {
                        activation: Default::default(),
                        skill: skill.clone(),
                        targets: Vec::new(),
                        source_snapshot: "missing".into(),
                        selected_files: None,
                    };
                    rows.push(crate::pkgskill::receipt::project_status(
                        project_root,
                        &binding,
                        agent,
                    )?);
                } else {
                    rows.push(crate::pkgskill::managed_skill_status(
                        agent,
                        concrete,
                        Some(project_root),
                        &skill.provider.identity(),
                        &skill.decl.name,
                    )?);
                }
            }
        }
    }
    if rows.is_empty() {
        bail!("no selected managed skill declaration");
    }
    Ok(rows)
}
