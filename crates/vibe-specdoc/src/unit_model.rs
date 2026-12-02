//! Whether a document uses the PROP-078 unit model: the section
//! attributes and relations that the Markdown form cannot spell.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#MARKDOWN-FORM-UNSUPPORTED");

use std::collections::BTreeMap;

use specmark::spec;

use crate::doc::{Section, SpecDoc, UnitKind};

/// The refusal code of a conversion or a materialisation into a form
/// that cannot spell the unit model (PROP-078 ##MARKDOWN-FORM-UNSUPPORTED).
pub const UNSUPPORTED_TARGET_FORMAT: &str = "unsupported-target-format";

/// The text that follows [`UNSUPPORTED_TARGET_FORMAT`] in such a refusal.
pub const MARKDOWN_HAS_NO_UNIT_MODEL: &str = "the Markdown form has no spelling for kind, key, label or relates — keep this document in XML (spec://org.vibevm.core/vibevm/common/PROP-078#MARKDOWN-FORM-UNSUPPORTED)";

/// Whether any section of `doc`, at any depth, has a kind, a key, a
/// label or at least one relation (PROP-078 ##MARKDOWN-FORM-UNSUPPORTED).
/// Such a document has no Markdown spelling, so conversion to Markdown
/// refuses it.
///
/// ```
/// use vibe_specdoc::{from_xml, has_model_attributes};
///
/// let plain = "<spec xmlns=\"https://vibevm.org/spec/1\">\n  <R title=\"R\"/>\n</spec>\n";
/// let kinded = "<spec xmlns=\"https://vibevm.org/spec/1\">\n  <R title=\"R\" kind=\"req\"/>\n</spec>\n";
/// assert!(!has_model_attributes(&from_xml(plain).unwrap()));
/// assert!(has_model_attributes(&from_xml(kinded).unwrap()));
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#MARKDOWN-FORM-UNSUPPORTED")]
pub fn has_model_attributes(doc: &SpecDoc) -> bool {
    doc.sections.iter().any(section_has_model_attributes)
}

fn section_has_model_attributes(section: &Section) -> bool {
    section.kind.is_some()
        || section.key.is_some()
        || !section.label.is_empty()
        || !section.relations.is_empty()
        || section.sections.iter().any(section_has_model_attributes)
}

/// One structural rule of the unit model (PROP-078 ##UNIT-RULES-FUNCTION).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitRule {
    /// ##CHECK-SCENARIO-PARENT
    ScenarioParent,
    /// ##CHECK-SCENARIO-HAS-NO-KINDED-UNIT
    ScenarioHasNoKindedUnit,
    /// ##CHECK-PRINCIPLE-NOT-IN-REQ
    PrincipleNotInReq,
    /// ##CHECK-SIBLING-KEYS-DIFFER
    SiblingKeysDiffer,
}

/// One violation of a structural unit rule: the rule, the id of the unit
/// it names, and the rule's exact message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitRuleViolation {
    pub rule: UnitRule,
    pub section_id: Option<String>,
    pub message: String,
}

/// Every violation of the four structural unit rules in `doc`, ordered
/// by the document order of the unit it names, then by rule order
/// (PROP-078 ##UNIT-RULES-FUNCTION). Pure: it reads only `doc`.
///
/// ```
/// use vibe_specdoc::{UnitRule, from_xml, unit_rule_violations};
///
/// let xml = "<spec xmlns=\"https://vibevm.org/spec/1\">\n  <S title=\"S\" kind=\"scenario\"/>\n</spec>\n";
/// let found = unit_rule_violations(&from_xml(xml).unwrap());
/// assert_eq!(found.len(), 1);
/// assert_eq!(found[0].rule, UnitRule::ScenarioParent);
/// assert_eq!(found[0].section_id.as_deref(), Some("S"));
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-RULES-FUNCTION")]
pub fn unit_rule_violations(doc: &SpecDoc) -> Vec<UnitRuleViolation> {
    let mut out = Vec::new();
    walk(&doc.sections, None, None, None, &mut out);
    out
}

fn violation(rule: UnitRule, id: &str, message: String) -> UnitRuleViolation {
    UnitRuleViolation {
        rule,
        section_id: Some(id.to_string()),
        message,
    }
}

fn walk<'a>(
    sections: &'a [Section],
    parent: Option<&'a Section>,
    scenario: Option<&'a str>,
    req: Option<&'a str>,
    out: &mut Vec<UnitRuleViolation>,
) {
    let mut first_by_key: BTreeMap<&'a str, &'a str> = BTreeMap::new();
    for section in sections {
        let (mut scenario_below, mut req_below) = (scenario, req);
        if let Some(id) = section.id.as_deref() {
            if section.kind == Some(UnitKind::Scenario)
                && !parent.is_some_and(|p| p.id.is_some() && p.kind == Some(UnitKind::Req))
            {
                out.push(violation(
                    UnitRule::ScenarioParent,
                    id,
                    format!("unit `{id}` has kind `scenario`, but the section that contains it is not a unit of kind `req`"),
                ));
            }
            if let (Some(kind), Some(scenario)) = (section.kind, scenario) {
                out.push(violation(
                    UnitRule::ScenarioHasNoKindedUnit,
                    id,
                    format!("unit `{id}` has kind `{}` and lies inside the `scenario` unit `{scenario}`; a scenario contains no kinded unit", kind.as_str()),
                ));
            }
            if let (Some(UnitKind::Principle), Some(req)) = (section.kind, req) {
                out.push(violation(
                    UnitRule::PrincipleNotInReq,
                    id,
                    format!("unit `{id}` has kind `principle` and lies inside the `req` unit `{req}`; a principle is not part of a requirement"),
                ));
            }
            if let Some(key) = section.key.as_deref() {
                match first_by_key.get(key) {
                    Some(first) => out.push(violation(
                        UnitRule::SiblingKeysDiffer,
                        id,
                        format!(
                            "units `{first}` and `{id}` are siblings and have the same key `{key}`"
                        ),
                    )),
                    None => {
                        first_by_key.insert(key, id);
                    }
                }
            }
            match section.kind {
                Some(UnitKind::Scenario) => scenario_below = Some(id),
                Some(UnitKind::Req) => req_below = Some(id),
                _ => {}
            }
        }
        walk(
            &section.sections,
            Some(section),
            scenario_below,
            req_below,
            out,
        );
    }
}
