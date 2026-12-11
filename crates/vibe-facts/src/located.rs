//! Physical source locations for logical facts, separate from the adoption API.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#UNIFIED-SPECDOC-IN-DIALECTS");
use crate::authored_facts;
use progress_core::model::{Stage, State};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
use vibe_dialect::LoweredDocument;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocatedDialectFact {
    pub address: String,
    pub status: Option<(Stage, State)>,
    pub source_file: PathBuf,
    pub start_line: u32,
    pub end_line: u32,
}
/// Join addressed body facts and kinded sections to their precise physical spans.
pub fn located_dialect_facts(
    doc: &LoweredDocument,
    prefix: &str,
    source_file: &Path,
) -> Vec<LocatedDialectFact> {
    let origins: BTreeMap<_, _> = doc
        .units
        .iter()
        .map(|u| (u.id.as_str(), (u.start_line, u.end_line)))
        .chain(
            doc.fact_origins
                .iter()
                .map(|f| (f.id.as_str(), (f.start_line, f.end_line))),
        )
        .collect();
    authored_facts(&doc.doc, prefix)
        .into_iter()
        .filter_map(|fact| {
            let id = fact.address.strip_prefix(prefix)?;
            let &(start_line, end_line) = origins.get(id)?;
            Some(LocatedDialectFact {
                address: fact.address,
                status: fact.status.map(|s| (s.stage(), s.state())),
                source_file: source_file.into(),
                start_line,
                end_line,
            })
        })
        .collect()
}

#[cfg(test)]
#[test]
fn located_dialect_facts_use_body_fact_origin_not_section_header() {
    let recipe = vibe_dialect::recipe("openspec", "2.2").unwrap();
    let tree=vibe_dialect::SourceTree{files:vec![vibe_dialect::SourceFile{path:"specs/session/spec.md".into(),bytes:b"# Session\n\n## Purpose\n\nLong enough to describe session behavior without any doubt or ambiguity.\n\n## Requirements\n".to_vec()}]};
    let mut doc = recipe.lower(&tree).documents.remove(0);
    doc.doc=vibe_specdoc::from_xml(r#"<spec xmlns="https://vibevm.org/spec/1"><Purpose title="Purpose"><p><BODY fact="true" status="impl/done">Body.</BODY></p></Purpose></spec>"#).unwrap();
    doc.fact_origins.push(vibe_dialect::DialectFactOrigin {
        id: "BODY".into(),
        start_line: 17,
        end_line: 19,
    });
    let rows = located_dialect_facts(
        &doc,
        "spec://org.acme/demo/openspec/session#",
        Path::new("session/spec.md"),
    );
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].start_line, rows[0].end_line), (17, 19));
    assert!(rows[0].address.ends_with("#BODY"));
    assert!(rows[0].status.is_some());
}
