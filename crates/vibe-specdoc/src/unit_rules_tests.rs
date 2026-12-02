//! The four structural unit rules (PROP-078 ##UNIT-RULES-FUNCTION).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-RULES-FUNCTION");

use crate::{UnitRule, UnitRuleViolation, from_xml, unit_rule_violations};

fn found(xml: &str) -> Vec<(UnitRule, Option<String>, String)> {
    unit_rule_violations(&from_xml(xml).expect("parses"))
        .into_iter()
        .map(
            |UnitRuleViolation {
                 rule,
                 section_id,
                 message,
             }| (rule, section_id, message),
        )
        .collect()
}

fn expected(rule: UnitRule, id: &str, message: &str) -> (UnitRule, Option<String>, String) {
    (rule, Some(id.to_owned()), message.to_owned())
}

fn scenario_parent(id: &str) -> (UnitRule, Option<String>, String) {
    expected(
        UnitRule::ScenarioParent,
        id,
        &format!(
            "unit `{id}` has kind `scenario`, but the section that contains it is not a unit of kind `req`"
        ),
    )
}

#[test]
fn a_well_formed_document_has_no_violations() {
    assert!(found(WELL_FORMED).is_empty());
}

#[test]
fn the_three_kind_rules_in_document_order() {
    assert_eq!(
        found(KIND_RULES),
        [
            scenario_parent("Loose"),
            scenario_parent("Nested"),
            expected(
                UnitRule::ScenarioHasNoKindedUnit,
                "Inner",
                "unit `Inner` has kind `principle` and lies inside the `scenario` unit `Nested`; a scenario contains no kinded unit"
            ),
            expected(
                UnitRule::PrincipleNotInReq,
                "Inner",
                "unit `Inner` has kind `principle` and lies inside the `req` unit `Rule`; a principle is not part of a requirement"
            ),
        ]
    );
}

#[test]
fn sibling_keys_differ_exactly() {
    assert_eq!(
        found(KEY_RULES),
        [
            expected(
                UnitRule::SiblingKeysDiffer,
                "A-s-2",
                "units `A-s-1` and `A-s-2` are siblings and have the same key `Twice`"
            ),
            expected(
                UnitRule::SiblingKeysDiffer,
                "A-s-3",
                "units `A-s-1` and `A-s-3` are siblings and have the same key `Twice`"
            ),
            expected(
                UnitRule::SiblingKeysDiffer,
                "B",
                "units `A` and `B` are siblings and have the same key `Same`"
            ),
        ]
    );
}

#[test]
fn one_unit_breaks_rules_in_rule_order() {
    assert_eq!(
        found(TWO_RULES_ONE_UNIT),
        [
            scenario_parent("S1"),
            scenario_parent("S2"),
            expected(
                UnitRule::SiblingKeysDiffer,
                "S2",
                "units `S1` and `S2` are siblings and have the same key `K`"
            ),
        ]
    );
}

const WELL_FORMED: &str = concat!(
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <Rule title=\"Rule\" kind=\"req\" key=\"Rule\">\n",
    "    <Kept title=\"Kept\" kind=\"scenario\" key=\"Kept\"/>\n",
    "    <Dropped title=\"Dropped\" kind=\"scenario\" key=\"Dropped\"/>\n",
    "  </Rule>\n",
    "  <Least title=\"Least\" kind=\"principle\" key=\"Least\"/>\n",
    "  <section title=\"No id\">\n",
    "    <Other title=\"Other\" kind=\"req\" key=\"Rule\"/>\n",
    "  </section>\n",
    "</spec>\n",
);

const KIND_RULES: &str = concat!(
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <Loose title=\"Loose\" kind=\"scenario\">\n",
    "    <p>A scenario at the top level.</p>\n",
    "  </Loose>\n",
    "  <Rule title=\"Rule\" kind=\"req\">\n",
    "    <Plain title=\"Plain\">\n",
    "      <Nested title=\"Nested\" kind=\"scenario\">\n",
    "        <Inner title=\"Inner\" kind=\"principle\">\n",
    "          <p>A principle inside a scenario inside a requirement.</p>\n",
    "        </Inner>\n",
    "      </Nested>\n",
    "    </Plain>\n",
    "  </Rule>\n",
    "</spec>\n",
);

const KEY_RULES: &str = concat!(
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <A title=\"A\" kind=\"req\" key=\"Same\">\n",
    "    <A-s-1 title=\"One\" kind=\"scenario\" key=\"Twice\"/>\n",
    "    <A-s-2 title=\"Two\" kind=\"scenario\" key=\"Twice\"/>\n",
    "    <A-s-3 title=\"Three\" kind=\"scenario\" key=\"Twice\"/>\n",
    "  </A>\n",
    "  <B title=\"B\" kind=\"req\" key=\"Same\"/>\n",
    "  <C title=\"C\" key=\"same\"/>\n",
    "</spec>\n",
);

const TWO_RULES_ONE_UNIT: &str = concat!(
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <S1 title=\"S1\" kind=\"scenario\" key=\"K\"/>\n",
    "  <S2 title=\"S2\" kind=\"scenario\" key=\"K\"/>\n",
    "</spec>\n",
);
