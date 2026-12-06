//! Construct the exact pinned native projection for a selected source row.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-DIALECT-BRIDGE");
use super::{
    ArtifactRequirements, Project, Result, Section, Stage, State, UnitKind, invalid, promotion,
};
use crate::error::WorkflowErrorCode::InvalidState;
use progress_core::{
    evidence::NoEvidence,
    model::{Granularity, Marker, MarkerForm},
    terminal::{TerminalOutcome, resolve_terminal},
};
use vibe_requirements::change::{BasePin, OperationClass};
use vibe_specdoc::doc::{Block, Fact, SpecDoc, StatusEl, Unit};
pub(super) fn parse_native_baseline(path: &str, bytes: &[u8]) -> Result<SpecDoc> {
    let text = std::str::from_utf8(bytes).map_err(invalid)?;
    if path.ends_with(".md") {
        vibe_specdoc::from_markdown(text).map_err(invalid)
    } else {
        vibe_specdoc::from_xml(text).map_err(invalid)
    }
}
pub(super) fn emit_native_baseline(path: &str, doc: &SpecDoc) -> String {
    if path.ends_with(".md") {
        vibe_specdoc::to_markdown(doc)
    } else {
        vibe_specdoc::to_xml(doc)
    }
}
pub(crate) struct Projection {
    pub target: String,
    pub parent: Option<String>,
    pub class: OperationClass,
    pub base: BasePin,
    pub section: Section,
}
impl Projection {
    pub fn payload(&self) -> String {
        vibe_specdoc::to_xml(&SpecDoc {
            sections: vec![self.section.clone()],
            ..Default::default()
        })
    }
}
fn enclosing(
    sections: &[Section],
    key: &str,
    replacement: &Unit,
) -> Result<Option<(Section, String)>> {
    let mut found = None;
    for s in sections {
        let mut edited = s.clone();
        let mut count = 0;
        let mut visit = |u: &mut Unit| {
            if u.fact.as_ref().and_then(|f| f.id.as_deref()) == Some(key) {
                *u = replacement.clone();
                count += 1;
            }
        };
        for b in &mut edited.blocks {
            match &mut b.block {
                Block::Paragraph(u)
                | Block::Quote(u)
                | Block::Note { body: u, .. }
                | Block::Figure { caption: u, .. } => visit(u),
                Block::List { items, .. } => items.iter_mut().for_each(&mut visit),
                Block::Table { rows } => rows.iter_mut().flatten().for_each(&mut visit),
                _ => (),
            }
        }
        if s.id.as_deref() == Some(key) || count > 1 {
            return Err(InvalidState);
        }
        let child = enclosing(&s.sections, key, replacement)?;
        for hit in [
            (count == 1).then(|| (edited, vibe_specdoc::unit_digest(s))),
            child,
        ]
        .into_iter()
        .flatten()
        {
            if found.replace(hit).is_some() {
                return Err(InvalidState);
            }
        }
    }
    Ok(found)
}
impl promotion::Import {
    pub(crate) fn projection(&self, p: &Project) -> Result<Projection> {
        let bytes = promotion::blob(p, &self.base, &self.path)?;
        let native = parse_native_baseline(&self.path, &bytes)?;
        let (doc, key) = self.split()?;
        let section = self.section()?;
        let Block::Paragraph(mut unit) = section.blocks.first().ok_or(InvalidState)?.block.clone()
        else {
            return Err(InvalidState);
        };
        unit.fact.as_mut().ok_or(InvalidState)?.id = Some(key.into());
        if let Some((edited, pin)) = enclosing(&native.sections, key, &unit)? {
            if section.blocks.len() != 1 {
                return Err(InvalidState);
            }
            let id = edited.id.as_ref().ok_or(InvalidState)?;
            return Ok(Projection {
                target: format!("{doc}#{id}"),
                parent: None,
                class: OperationClass::Replace,
                base: BasePin::Digest(pin),
                section: edited,
            });
        }
        Ok(Projection {
            target: self.attr("target")?.into(),
            parent: Some(doc.into()),
            class: OperationClass::Add,
            base: BasePin::Absent,
            section,
        })
    }
    fn section(&self) -> Result<Section> {
        let (_, key) = self.split()?;
        let (stage, state) = self.attr("status")?.split_once('/').ok_or(InvalidState)?;
        let stage = Stage::parse(stage).ok_or(InvalidState)?;
        let state = State::parse(state).ok_or(InvalidState)?;
        let adopt = self.track == crate::model::WorkflowTrack::Adopt;
        let void = adopt && (stage, state) == (Stage::Spec, State::Void);
        let req = if void {
            if self.row.get("requires").is_some() {
                return Err(InvalidState);
            }
            None
        } else {
            let csv = self.attr("requires")?;
            let requirements = ArtifactRequirements::parse_csv(csv).map_err(|_| InvalidState)?;
            let valid = if self.row["origin_space"] == "boundary" {
                super::super::import_schemas::valid_choice(csv, self.row["ref"].as_str())
            } else {
                matches!(
                    csv,
                    "implementation,verification" | "decision" | "specification"
                ) || adopt && matches!(csv, "documentation" | "plan" | "research" | "disposition")
            };
            if requirements.to_csv() != csv
                || !valid
                || !((stage, state) == (Stage::Spec, State::Done)
                    || adopt
                        && (stage, state) == (Stage::Doc, State::Done)
                        && csv == "documentation")
            {
                return Err(InvalidState);
            }
            Some(requirements)
        };
        let marker = Marker {
            stage,
            state,
            action: self.row["action"]
                .as_str()
                .map(|s| progress_core::model::Action::parse(s).ok_or(InvalidState))
                .transpose()?,
            actionstage: self.row["actionstage"]
                .as_str()
                .map(|s| Stage::parse(s).ok_or(InvalidState))
                .transpose()?,
            audience: self.row["audience"]
                .as_str()
                .map(|s| progress_core::model::Audience::parse(s).ok_or(InvalidState))
                .transpose()?
                .into_iter()
                .collect(),
            r#ref: self.row["ref"].as_str().map(str::to_owned),
            comment: None,
            form: MarkerForm::Point,
            granularity: Granularity::Paragraph,
            line: 0,
        };
        if !void
            && resolve_terminal(self.attr("target")?, &marker, req.as_ref(), &NoEvidence).outcome
                == TerminalOutcome::Unclassified
        {
            return Err(InvalidState);
        }
        let paras = self.row["paragraphs"].as_array().ok_or(InvalidState)?;
        if paras.is_empty() {
            return Err(InvalidState);
        }
        let mut blocks = Vec::new();
        for (i, v) in paras.iter().enumerate() {
            blocks.push(
                Block::Paragraph(Unit {
                    text: v.as_str().ok_or(InvalidState)?.into(),
                    fact: Some(Fact {
                        id: Some(format!("{key}-claim-{}", i + 1)),
                        status: Some(StatusEl::from(&marker)),
                        requirements: req.clone(),
                    }),
                })
                .into(),
            )
        }
        Ok(Section {
            id: Some(key.into()),
            key: Some(key.into()),
            title: self.attr("title")?.into(),
            kind: Some(UnitKind::Req),
            blocks,
            ..Default::default()
        })
    }
}
