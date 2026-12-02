//! The unit model of PROP-078: what a section that has an id may state
//! about itself. A kind says what the unit is, a key keeps the name its
//! own dialect gave it, a label carries a dialect description the kernel
//! never interprets, and relations point at other units by address.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#SECTION-FIELDS");

use specmark::spec;
use std::fmt;

/// What a unit is (PROP-078 ##UNIT-KINDS). The first three kinds carry
/// kernel rules; the last three are the descriptive kinds the specmap
/// engine already knows.
///
/// ```
/// use vibe_specdoc::UnitKind;
///
/// assert_eq!(UnitKind::parse("req"), Some(UnitKind::Req));
/// assert_eq!(UnitKind::Scenario.as_str(), "scenario");
/// assert_eq!(UnitKind::parse("requirement"), None);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitKind {
    Req,
    Scenario,
    Principle,
    Prop,
    Design,
    Guide,
}

impl UnitKind {
    /// Every kind, in the order the reader's refusal lists them.
    pub const ALL: &'static [UnitKind] = &[
        UnitKind::Req,
        UnitKind::Scenario,
        UnitKind::Principle,
        UnitKind::Prop,
        UnitKind::Design,
        UnitKind::Guide,
    ];

    /// The wire spelling.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-KINDS")]
    pub fn as_str(self) -> &'static str {
        match self {
            UnitKind::Req => "req",
            UnitKind::Scenario => "scenario",
            UnitKind::Principle => "principle",
            UnitKind::Prop => "prop",
            UnitKind::Design => "design",
            UnitKind::Guide => "guide",
        }
    }

    /// The kind with this wire spelling, or `None`.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-KINDS")]
    pub fn parse(s: &str) -> Option<UnitKind> {
        UnitKind::ALL.iter().copied().find(|k| k.as_str() == s)
    }
}

impl fmt::Display for UnitKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The verb of a relation (PROP-078 ##RELATION-VERBS).
///
/// ```
/// use vibe_specdoc::RelationVerb;
///
/// assert_eq!(RelationVerb::parse("refines"), Some(RelationVerb::Refines));
/// assert_eq!(RelationVerb::Serves.as_str(), "serves");
/// assert_eq!(RelationVerb::parse("implements"), None);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelationVerb {
    References,
    Refines,
    Supersedes,
    Serves,
}

impl RelationVerb {
    /// Every verb, in the order the reader's refusal lists them.
    pub const ALL: &'static [RelationVerb] = &[
        RelationVerb::References,
        RelationVerb::Refines,
        RelationVerb::Supersedes,
        RelationVerb::Serves,
    ];

    /// The wire spelling.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#RELATION-VERBS")]
    pub fn as_str(self) -> &'static str {
        match self {
            RelationVerb::References => "references",
            RelationVerb::Refines => "refines",
            RelationVerb::Supersedes => "supersedes",
            RelationVerb::Serves => "serves",
        }
    }

    /// The verb with this wire spelling, or `None`.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#RELATION-VERBS")]
    pub fn parse(s: &str) -> Option<RelationVerb> {
        RelationVerb::ALL.iter().copied().find(|v| v.as_str() == s)
    }
}

impl fmt::Display for RelationVerb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One relation a unit states: a verb and the full `spec://` address of
/// the target, exactly as written (PROP-078 ##UNIT-RELATIONS).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relation {
    pub verb: RelationVerb,
    pub target: String,
}

/// Whether `s` may be a unit key (PROP-078 ##UNIT-KEY): non-empty, no
/// control character, no leading or trailing whitespace.
///
/// ```
/// use vibe_specdoc::is_unit_key;
///
/// assert!(is_unit_key("Idle timeout"));
/// assert!(!is_unit_key(" Idle timeout"));
/// assert!(!is_unit_key(""));
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-KEY")]
pub fn is_unit_key(s: &str) -> bool {
    !s.is_empty() && !s.chars().any(char::is_control) && s.trim() == s
}

/// Whether `s` may be a unit label (PROP-078 ##UNIT-LABEL):
/// `[a-z][a-z0-9-]*:[a-z][a-z0-9-]*`.
///
/// ```
/// use vibe_specdoc::is_unit_label;
///
/// assert!(is_unit_label("speckit:user-story"));
/// assert!(!is_unit_label("SpecKit:story"));
/// assert!(!is_unit_label("speckit"));
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-LABEL")]
pub fn is_unit_label(s: &str) -> bool {
    let word = |part: &str| {
        let mut chars = part.chars();
        chars.next().is_some_and(|c| c.is_ascii_lowercase())
            && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    };
    s.split_once(':')
        .is_some_and(|(dialect, name)| word(dialect) && word(name))
}
