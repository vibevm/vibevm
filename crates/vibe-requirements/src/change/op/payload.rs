specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-ADD");

use super::{Operation, Refusal, SelectedWorkspace, unsupported};
use crate::change::{ChangeModel, OperationClass, model::validate_payload, read_documents};
use std::{fs, path::PathBuf};
use vibe_specdoc::doc::{
    Block, BlockNode, Relation, RelationVerb, Section, SpecDoc, Unit, UnitKind, is_unit_key,
    is_unit_label,
};

pub enum BodyInput {
    Text(String),
    File(PathBuf),
}
#[derive(Default)]
pub struct UnitFields {
    pub kind: Option<String>,
    pub key: Option<String>,
    pub labels: Vec<String>,
    pub body: Option<BodyInput>,
}
pub enum PayloadInput {
    Document(String),
    Add {
        title: String,
        fields: UnitFields,
        relates: Vec<String>,
    },
    Retext(Option<BodyInput>),
    Replace {
        title: Option<String>,
        fields: UnitFields,
        from_current: bool,
    },
    AddFile(PathBuf),
    ReplaceFile(PathBuf),
}

fn relation(raw: String) -> Result<Relation, Refusal> {
    let (verb, target) = raw
        .split_once('=')
        .ok_or_else(|| unsupported("expected VERB=URI"))?;
    let verb = RelationVerb::parse(verb).ok_or_else(|| unsupported("unknown relation verb"))?;
    if vibe_spec::SpecAddress::parse(target)
        .map_err(unsupported)?
        .anchor
        .is_empty()
    {
        return Err(unsupported("relation target requires a fragment"));
    }
    Ok(Relation {
        verb,
        target: target.into(),
    })
}

impl UnitFields {
    fn overlay(self, unit: &mut Section) -> Result<(), Refusal> {
        if let Some(kind) = self.kind {
            unit.kind =
                Some(UnitKind::parse(&kind).ok_or_else(|| unsupported("invalid unit kind"))?);
        }
        if let Some(key) = self.key {
            if !is_unit_key(&key) {
                return Err(unsupported("invalid unit key"));
            }
            unit.key = Some(key);
        }
        if !self.labels.is_empty() {
            if !self.labels.iter().all(|l| is_unit_label(l)) {
                return Err(unsupported("invalid unit label"));
            }
            unit.label = self.labels;
        }
        if let Some(body) = self.body {
            let text = match body {
                BodyInput::Text(s) => s,
                BodyInput::File(p) => fs::read_to_string(p).map_err(unsupported)?,
            };
            let normalized = text.replace("\r\n", "\n");
            let lines: Vec<_> = normalized.lines().collect();
            unit.blocks = lines
                .split(|l| l.trim().is_empty())
                .filter(|p| !p.is_empty())
                .map(|p| {
                    BlockNode::plain(Block::Paragraph(Unit {
                        fact: None,
                        text: p.join("\n"),
                    }))
                })
                .collect();
        }
        Ok(())
    }
}

impl PayloadInput {
    #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-ADD")]
    #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-RETEXT")]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-REPLACE"
    )]
    pub(super) fn render(
        self,
        selected: &SelectedWorkspace,
        model: &ChangeModel,
        op: &Operation,
    ) -> Result<String, Refusal> {
        if let Self::Document(title) = self {
            if op.class != OperationClass::AddDoc
                || title.trim().is_empty()
                || title.contains(char::is_control)
            {
                return Err(unsupported("expected a nonempty document title"));
            }
            return Ok(vibe_specdoc::to_xml(&SpecDoc {
                title: Some(vibe_specdoc::doc::Title {
                    text: title,
                    id: None,
                }),
                ..Default::default()
            }));
        }
        let (_, id) = op
            .target
            .split_once('#')
            .ok_or_else(|| unsupported("missing target id"))?;
        let mut unit = Section {
            id: Some(id.into()),
            ..Default::default()
        };
        match (op.class, self) {
            (
                OperationClass::Add,
                Self::Add {
                    title,
                    fields,
                    relates,
                },
            ) => {
                unit.title = title;
                fields.overlay(&mut unit)?;
                unit.relations = relates
                    .into_iter()
                    .map(relation)
                    .collect::<Result<_, _>>()?;
            }
            (OperationClass::Retext, Self::Retext(body)) => UnitFields {
                body,
                ..Default::default()
            }
            .overlay(&mut unit)?,
            (
                OperationClass::Replace,
                Self::Replace {
                    title,
                    fields,
                    from_current,
                },
            ) => {
                if from_current {
                    let mut candidate = model.clone();
                    candidate.operations.push(op.clone());
                    unit = read_documents(selected, &candidate)
                        .map_err(unsupported)?
                        .live_unit(&op.target)
                        .cloned()
                        .ok_or_else(|| {
                            (
                                vibe_dialect::diagnostic::TARGET_MISSING,
                                format!("{} is not a live unit", op.target),
                                "select a live target or omit --from-current",
                            )
                        })?;
                }
                if let Some(title) = title {
                    unit.title = title;
                }
                fields.overlay(&mut unit)?;
            }
            (OperationClass::Add, Self::AddFile(path))
            | (OperationClass::Replace, Self::ReplaceFile(path)) => {
                unit = validate_payload(op, &fs::read(path).map_err(unsupported)?)
                    .map_err(unsupported)?;
            }
            _ => return Err(unsupported("payload class differs from operation")),
        }
        Ok(vibe_specdoc::to_xml(&SpecDoc {
            sections: vec![unit],
            ..Default::default()
        }))
    }
}
