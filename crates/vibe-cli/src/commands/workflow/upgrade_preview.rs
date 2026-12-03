//! Held evidence for one explicitly selected conversion or project skill projection.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE");
use anyhow::{Context, Result, bail, ensure};
use progress_core::{
    evidence::NoEvidence, model::ArtifactRequirements, parse::parse_document, terminal,
};
use serde::Serialize;
use serde_json::{Value, json};
use specmark::spec;
use std::{collections::BTreeMap, path::Path, process::Command};
use vibe_agent_projection::pkgskill::{
    ProjectSkillProviderInput, collect_declared_skills, lower_project_skill_bindings,
};
use vibe_safefs::Project;
use vibe_specdoc::{Conversion, Direction, convert, from_xml, to_markdown};

const LIMIT: usize = 1024 * 1024;
type Files = BTreeMap<String, Vec<u8>>;
pub type Inventory = BTreeMap<String, Value>;

fn check(ok: bool, reason: &str) -> Result<()> {
    ensure!(
        ok,
        "{reason} (spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE)"
    );
    Ok(())
}

// SpecDoc normalizes the artifact set. Check the original value as well: a reorder
// is not formatting loss. Only inspect attributes of already parsed start tags.
fn xml_order(mut xml: &str) -> Result<()> {
    while let Some((_, tail)) = xml.split_once('<') {
        let special = [("!--", "-->"), ("![CDATA[", "]]>"), ("?", "?>")];
        if let Some((_, end)) = special.iter().find(|(start, _)| tail.starts_with(start)) {
            xml = tail.split_once(end).context("unfinished XML")?.1;
            continue;
        }
        let mut attrs = tail.trim_start_matches(|c: char| !c.is_whitespace() && c != '>');
        loop {
            attrs = attrs.trim_start();
            if let Some(rest) = attrs.strip_prefix('>').or_else(|| attrs.strip_prefix("/>")) {
                xml = rest;
                break;
            }
            let (name, value) = attrs.split_once('=').context("missing attribute value")?;
            let value = value.trim_start();
            let quote = value.chars().next().context("missing attribute quote")?;
            ensure!(matches!(quote, '\'' | '"'), "invalid attribute quote");
            let (raw, next) = value[1..].split_once(quote).context("open attribute")?;
            if name.trim_end() == "audience" {
                check(
                    !raw.split(',').any(|a| a.trim().is_empty()),
                    "empty audience",
                )?;
            }
            if name.trim_end() == "requires" {
                let set = ArtifactRequirements::parse_csv(raw).map_err(anyhow::Error::msg)?;
                check(set.to_csv() == raw, "noncanonical XML requires")?;
            }
            attrs = next;
        }
    }
    Ok(())
}

pub fn inventory(uri: &str, text: &str, xml: bool) -> Result<Inventory> {
    let md;
    let source = if xml {
        md = to_markdown(&from_xml(text)?);
        xml_order(text)?;
        &md
    } else {
        text
    };
    let doc = parse_document(uri, source);
    ensure!(
        doc.error_count() == 0,
        "invalid progress facts: {:?}",
        doc.issues
    );
    let mut rows = Inventory::new();
    for block in &doc.blocks {
        for fact in &block.facts {
            let Some(address) = terminal::fact_address(&doc, fact) else {
                continue;
            };
            let requires = fact.requirements.as_ref().map(ArtifactRequirements::to_csv);
            if let Some(csv) = &requires {
                let span = &block.scan_text[fact.span.0..fact.span.1];
                let before_status = span
                    .rfind("<status")
                    .max(span.rfind("@status:"))
                    .map(|end| &span[..end]);
                ensure!(
                    before_status
                        .and_then(|s| s.split_whitespace().next_back())
                        .and_then(|s| s.strip_prefix("@requires:"))
                        == Some(csv),
                    "noncanonical requires at {address}"
                );
            }
            let marker = terminal::fact_marker(&doc, fact);
            let row = json!({"requires":requires, "status":marker.map(|m|format!("{}/{}",m.stage.as_str(),m.state.as_str())), "action":marker.and_then(|m|m.action), "actionstage":marker.and_then(|m|m.actionstage), "audience":marker.filter(|m|!m.audience.is_empty()).map(|m|&m.audience), "ref":marker.and_then(|m|m.r#ref.as_ref()), "terminal":marker.map(|m|terminal::resolve_terminal(&address,m,fact.requirements.as_ref(),&NoEvidence).outcome)});
            let fresh = rows.insert(address, row).is_none();
            check(fresh, "duplicate fact address")?;
        }
    }
    Ok(rows)
}

pub struct Preview<'a> {
    pub project: &'a Project,
    pub binary: &'a Path,
}
impl Preview<'_> {
    fn run(&self, args: &[&str]) -> Result<String> {
        let root = self.project.root_path();
        check(
            Project::open(root)?.root_identity()? == self.project.root_identity()?,
            "consumer moved",
        )?;
        let scratch = tempfile::tempdir()?;
        let mut cmd = Command::new(self.binary);
        cmd.env_clear()
            .env("HOME", scratch.path())
            .env("USERPROFILE", scratch.path())
            .env("VIBE_SETTINGS", scratch.path().join("settings"));
        let out = cmd.current_dir(root).args(args).output()?;
        ensure!(
            out.status.success(),
            "vibe failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        Ok(String::from_utf8(out.stdout)?)
    }
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>> {
        self.project.read_file_bounded(path, LIMIT)
    }
    fn convert_cmd(&self, file: &str, to: &str, flag: Option<&str>) -> Result<String> {
        let mut args = vec!["refactor", "convert-source", "--to", to];
        args.extend(flag);
        args.extend(["--", file]);
        self.run(&args)
    }
    #[spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE"
    )]
    pub fn conversion(&self, file: &str, to: &str) -> Result<ConversionPreview> {
        let xml = to == "markdown";
        let (ext, forward, reverse) = match to {
            "xml" => ("md", Direction::ToXml, Direction::ToMarkdown),
            "markdown" => ("xml", Direction::ToMarkdown, Direction::ToXml),
            _ => bail!("select xml or markdown"),
        };
        let path = Path::new(file);
        ensure!(path.extension().is_some_and(|e| e == ext), "wrong suffix");
        let original = String::from_utf8(self.read(file)?.context("missing source")?)?;
        // Both directions use a quadratic line diff for byte-loss classification.
        ensure!(original.lines().count() <= 4096, "too many lines");
        let target = path.with_extension(if xml { "md" } else { "xml" });
        let target = target.to_str().context("invalid target path")?;
        ensure!(self.read(target)?.is_none(), "occupied conversion target");
        let report = self.convert_cmd(file, to, Some("--dry-run"))?;
        let project = vibe_facts::host_package(self.project.root_path())?;
        let uri = vibe_facts::address_prefix(&project, file)?;
        let uri = uri.trim_end_matches('#');
        let (output, byte_loss) = project_bytes(&original, forward)?;
        ensure!(output.len() <= LIMIT, "projection exceeds byte budget");
        let (reverse, _) = project_bytes(&output, reverse)?;
        let class = match byte_loss {
            true => "ir-stable-loss",
            false => "byte-stable",
        };
        let admitted = format!("dry-run {class} {file}");
        ensure!(
            report.lines().next() == Some(&admitted),
            "conversion not admitted: {report}"
        );
        ensure!(byte_loss == (original != reverse), "wrong class");
        let facts = inventory(uri, &original, xml)?;
        check(
            facts == inventory(uri, &output, !xml)? && facts == inventory(uri, &reverse, xml)?,
            "conversion changed fact inventory",
        )?;
        Ok(ConversionPreview {
            file: file.into(),
            target: target.into(),
            to: to.into(),
            original,
            output,
            reverse,
            byte_loss,
            facts,
            uri: uri.into(),
        })
    }
    pub fn apply_conversion(&self, p: &ConversionPreview, allow_byte_loss: bool) -> Result<()> {
        check(
            !p.byte_loss || allow_byte_loss,
            "byte-loss consent required",
        )?;
        ensure!(self.conversion(&p.file, &p.to)? == *p, "stale preview");
        let preimage = self.read(&p.file)?;
        let original = Some(p.original.as_bytes());
        ensure!(preimage.as_deref() == original, "stale source");
        ensure!(self.read(&p.target)?.is_none(), "occupied target");
        self.convert_cmd(&p.file, &p.to, p.byte_loss.then_some("--force"))?;
        ensure!(self.read(&p.file)?.is_none(), "old path still present");
        let actual = self.read(&p.target)?.context("missing target")?;
        ensure!(actual == p.output.as_bytes(), "converted bytes differ");
        Ok(())
    }
    fn skill_cmd(&self, skill: &str, agent: &str, flag: &str) -> Result<Value> {
        let root = self.project.root_path();
        let root = root.to_str().context("non-UTF8 consumer")?;
        let selector = [
            "--path", root, "--scope", "project", "--skill", skill, "--agent", agent, flag,
        ];
        let mut args = vec!["--offline", "--json", "skill", "install"];
        args.extend(selector);
        let doc: Value = serde_json::from_str(&self.run(&args)?)?;
        ensure!(
            doc["ok"] == true
                && doc["command"] == "skill:install"
                && doc["project"] == root
                && doc["results"].as_array().is_some_and(|a| a.len() == 1),
            "no exact projection: {doc}"
        );
        let row = &doc["results"][0];
        ensure!(
            row["scope"] == "project" && row["skill"] == skill && row["agent"] == agent,
            "unexpected selector: {row}"
        );
        Ok(row.clone())
    }
    #[spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE"
    )]
    pub fn skill(&self, name: &str, agent: &str) -> Result<SkillPreview> {
        for s in [name, agent] {
            check(
                !s.trim().is_empty() && s != "all",
                "explicit selector required",
            )?;
        }
        let report = self.skill_cmd(name, agent, "--dry-run")?;
        let status = report["status"]
            .as_str()
            .context("missing projection status")?;
        ensure!(
            ["would-create", "would-update", "unchanged", "skipped"].contains(&status),
            "not a projection: {report}"
        );
        let root = self.project.root_path();
        let path = report["path"]
            .as_str()
            .with_context(|| format!("no projection: {report}"))?;
        let dest = Path::new(path);
        let relative = vibe_core::machine_json_path(dest.strip_prefix(root)?);
        let skills = collect_declared_skills(root)?;
        let mut selected = skills.into_iter().filter(|s| s.decl.name == name);
        let s = selected.next().context("missing declaration")?;
        ensure!(selected.next().is_none(), "ambiguous skill");
        check(
            s.decl.source.is_none() && s.decl.resources.is_empty(),
            "external skill source requires a separate cache grant",
        )?;
        let input = ProjectSkillProviderInput {
            provider: s.provider,
            declarations: vec![s.decl],
        };
        let mut bindings = lower_project_skill_bindings(root, vec![input])?;
        let binding = bindings.pop().context("missing binding")?;
        let target = binding.targets.iter().find(|t| t.agent.as_str() == agent);
        check(
            target.is_some_and(|t| t.path == dest),
            "unbound destination",
        )?;
        let provider = binding.skill.provider.identity();
        let files = binding.selected_files.context("no selected skill files")?;
        let mut before = BTreeMap::new();
        for (file, bytes) in &files {
            let pre = self.read(&format!("{relative}/{file}"))?;
            check(
                !matches!(status, "unchanged" | "skipped") || pre.as_ref() == Some(bytes),
                "skipped without matching projection",
            )?;
            before.insert(file.clone(), pre);
        }
        Ok(SkillPreview {
            name: name.into(),
            agent: agent.into(),
            provider,
            destination: relative,
            files,
            before,
            report,
        })
    }
    pub fn apply_skill(&self, p: &SkillPreview) -> Result<Value> {
        check(
            self.skill(&p.name, &p.agent)? == *p,
            "stale skill projection",
        )?;
        let report = self.skill_cmd(&p.name, &p.agent, "--yes")?;
        let old = p.report["status"].as_str().context("no planned status")?;
        let expected = match old {
            "would-create" => "created",
            "would-update" => "updated",
            s => s,
        };
        ensure!(
            report["path"] == p.report["path"] && report["status"] == expected,
            "unexpected projection: {report}"
        );
        for (path, bytes) in &p.files {
            let dest = format!("{}/{path}", p.destination);
            ensure!(
                self.read(&dest)?.as_ref() == Some(bytes),
                "wrong projection: {dest}"
            );
        }
        Ok(report)
    }
}
fn project_bytes(text: &str, direction: Direction) -> Result<(String, bool)> {
    match convert(text, direction)? {
        Conversion::ByteStable { output } => Ok((output, false)),
        Conversion::IrStableLoss { output, .. } => Ok((output, true)),
        Conversion::IrDivergent { detail } => bail!("IR-divergent: {detail}"),
    }
}
#[derive(Debug, PartialEq, Serialize)]
pub struct ConversionPreview {
    pub file: String,
    pub target: String,
    pub to: String,
    pub original: String,
    pub output: String,
    pub reverse: String,
    pub byte_loss: bool,
    pub facts: Inventory,
    pub uri: String,
}
#[derive(Debug, PartialEq, Serialize)]
pub struct SkillPreview {
    pub name: String,
    pub agent: String,
    pub provider: String,
    pub destination: String,
    pub files: Files,
    pub before: BTreeMap<String, Option<Vec<u8>>>,
    pub report: Value,
}
