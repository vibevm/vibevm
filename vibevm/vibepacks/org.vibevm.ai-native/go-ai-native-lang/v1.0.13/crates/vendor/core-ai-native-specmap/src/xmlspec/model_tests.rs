//! The PROP-078 unit model is invisible to the engine: kind, key and
//! label attributes and relates elements change no unit and no warning.

use super::*;

const NS: &str = "project";

const WITH_MODEL: &str = concat!(
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title id=\"session\">Session</title>\n",
    "  <Idle_timeout title=\"Idle timeout\" kind=\"req\" key=\"Idle timeout\">\n",
    "    <relates verb=\"refines\" ref=\"spec://org.acme/policy/common/SESSION#IDLE-LIMIT\"/>\n",
    "    <p>The system SHALL end a session after 15 minutes without activity.</p>\n",
    "    <section id=\"Idle_timeout-s-Active_session_is_kept\" title=\"Active session is kept\" kind=\"scenario\" key=\"Active session is kept\" label=\"openspec:scenario\">\n",
    "      <p><KEPT fact=\"true\" status=\"spec/done\">WHEN a request arrives within 15 minutes THEN the session stays open.</KEPT></p>\n",
    "    </section>\n",
    "  </Idle_timeout>\n",
    "</spec>\n",
);

/// `WITH_MODEL` without the model; the `relates` line is kept as an
/// empty line so every element stays on the same native line.
const WITHOUT_MODEL: &str = concat!(
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title id=\"session\">Session</title>\n",
    "  <Idle_timeout title=\"Idle timeout\">\n",
    "\n",
    "    <p>The system SHALL end a session after 15 minutes without activity.</p>\n",
    "    <section id=\"Idle_timeout-s-Active_session_is_kept\" title=\"Active session is kept\">\n",
    "      <p><KEPT fact=\"true\" status=\"spec/done\">WHEN a request arrives within 15 minutes THEN the session stays open.</KEPT></p>\n",
    "    </section>\n",
    "  </Idle_timeout>\n",
    "</spec>\n",
);

const WITH_CONTENT: &str = concat!(
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <section id=\"s\" title=\"S\">\n",
    "    <relates verb=\"refines\" ref=\"spec://a/b/c#d\">text</relates>\n",
    "  </section>\n",
    "</spec>\n",
);

#[test]
fn kinded_sections_and_relates_mint_the_same_units_and_warnings() {
    let (units, warnings) = parse_units("spec/demo/SESSION.xml", WITH_MODEL, NS);
    let (plain_units, plain_warnings) = parse_units("spec/demo/SESSION.xml", WITHOUT_MODEL, NS);
    assert!(
        warnings.is_empty(),
        "{}",
        serde_json::to_string(&warnings).unwrap()
    );
    assert_eq!(units.len(), 4);
    assert_eq!(
        serde_json::to_value(&units).unwrap(),
        serde_json::to_value(&plain_units).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&warnings).unwrap(),
        serde_json::to_value(&plain_warnings).unwrap()
    );
}

#[test]
fn a_relates_element_with_content_drops_the_document_loudly() {
    let (units, warnings) = parse_units("spec/demo/S.xml", WITH_CONTENT, NS);
    assert!(units.is_empty());
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].code, "xml-dialect");
    assert!(
        warnings[0]
            .message
            .contains("a <relates> element has no content")
    );
}
