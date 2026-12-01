specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-065#needs-input");

use crate::agents::AgentError;
use crate::configuration::ConfigurationError;
use crate::error::{AppError, ResolveError, StepError};
use vibe_wire::generated::shared::ConfigurationQuestion;

/// The kind of answer needed to proceed without a terminal.
/// ```
/// assert_eq!(vibe_app::AnswerKind::Secret.as_str(), "secret");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnswerKind {
    Option,
    Feature,
    Parameter,
    Secret,
    License,
    Consent,
}

impl AnswerKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Option => "option",
            Self::Feature => "feature",
            Self::Parameter => "parameter",
            Self::Secret => "secret",
            Self::License => "license",
            Self::Consent => "consent",
        }
    }
}

/// An unanswered question and the input that would answer it, never the value itself.
/// ```
/// use vibe_app::{AnswerKind, MissingAnswer};
/// let answer = MissingAnswer { kind: AnswerKind::Option, id: "installer".into(), flag: "--installer".into(), file_key: None };
/// assert_eq!(answer.kind.as_str(), "option");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingAnswer {
    pub kind: AnswerKind,
    pub id: String,
    pub flag: String,
    pub file_key: Option<String>,
}

impl MissingAnswer {
    fn new(kind: AnswerKind, id: &str, flag: impl Into<String>, file_key: Option<String>) -> Self {
        Self {
            kind,
            id: id.into(),
            flag: flag.into(),
            file_key,
        }
    }

    fn parameter(id: &str, secret: bool, common: bool) -> Self {
        let kind = if secret {
            AnswerKind::Secret
        } else {
            AnswerKind::Parameter
        };
        let file_key = (common && !secret).then(|| format!("input.intent.parameters.{id}"));
        Self::new(kind, id, format!("--set {id}=VALUE"), file_key)
    }
}

impl AppError {
    /// List missing answers in question order. Other refusals have no missing answers.
    #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-065#needs-input")]
    pub fn missing_answers(&self) -> Vec<MissingAnswer> {
        match self {
            Self::Resolve(ResolveError::SelectionRequired { flag, .. }) => {
                vec![MissingAnswer::new(
                    AnswerKind::Option,
                    flag.trim_start_matches("--"),
                    *flag,
                    None,
                )]
            }
            Self::Step(StepError::LicenseRequired { license, .. }) => vec![MissingAnswer::new(
                AnswerKind::License,
                license,
                "--accept-license",
                None,
            )],
            Self::Step(StepError::ParameterInvalid {
                parameter,
                absent: true,
                secret,
                ..
            }) => vec![MissingAnswer::parameter(parameter, *secret, false)],
            Self::Agent(AgentError::ConsentRequired { step, .. }) => vec![MissingAnswer::new(
                AnswerKind::Consent,
                step,
                "--assume-yes",
                None,
            )],
            Self::Configuration(ConfigurationError::Unresolved { evaluation, .. }) => evaluation
                .questions
                .iter()
                .filter_map(|question| match question {
                    ConfigurationQuestion::Choice(c) => Some(MissingAnswer::new(
                        AnswerKind::Feature,
                        &c.group,
                        "--configuration-input",
                        Some(format!("input.intent.selections.{}", c.group)),
                    )),
                    ConfigurationQuestion::Parameter(p) => {
                        Some(MissingAnswer::parameter(&p.id, p.secret, true))
                    }
                    ConfigurationQuestion::SecretResupply(s) => {
                        Some(MissingAnswer::parameter(&s.id, true, true))
                    }
                    ConfigurationQuestion::Review(_) => None,
                })
                .collect(),
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(kind: AnswerKind, id: &str, flag: &str, file_key: Option<&str>) -> MissingAnswer {
        MissingAnswer {
            kind,
            id: id.into(),
            flag: flag.into(),
            file_key: file_key.map(str::to_owned),
        }
    }

    #[test]
    fn missing_answers_name_kind_id_and_flag() {
        use AnswerKind::*;
        assert_eq!(Option.as_str(), "option");
        assert_eq!(Feature.as_str(), "feature");
        let selection = ResolveError::SelectionRequired {
            what: "w".into(),
            flag: "--installer",
            choices: "main, alt".into(),
        };
        assert_eq!(
            AppError::from(selection).missing_answers(),
            vec![row(Option, "installer", "--installer", None)]
        );
        let license = StepError::LicenseRequired {
            key: "k".into(),
            license: "L 1.0".into(),
            file: "f".into(),
        };
        assert_eq!(
            AppError::from(license).missing_answers(),
            vec![row(License, "L 1.0", "--accept-license", None)]
        );
        let parameter = |absent, secret| {
            AppError::from(StepError::ParameterInvalid {
                option: "main".into(),
                parameter: "port".into(),
                reason: "r".into(),
                absent,
                secret,
            })
            .missing_answers()
        };
        assert_eq!(
            parameter(true, false),
            vec![row(Parameter, "port", "--set port=VALUE", None)]
        );
        assert_eq!(
            parameter(true, true),
            vec![row(Secret, "port", "--set port=VALUE", None)]
        );
        assert!(parameter(false, false).is_empty());
        let consent = AgentError::ConsentRequired {
            key: "k".into(),
            step: "review".into(),
            agent: "a".into(),
            reason: "r".into(),
        };
        assert_eq!(
            AppError::from(consent).missing_answers(),
            vec![row(Consent, "review", "--assume-yes", None)]
        );
        let evaluation = serde_json::from_value(serde_json::json!({"definition":"d","input":{"intent":{"policy":"require-selection","features":[],"defaultFeatures":false,"selections":{},"parameters":{}},"disabledFeatures":[]},"normalizedConsumers":[],"controls":[],"defaults":[],"questions":[{"kind":"choice","cardinality":"exactly-one","consumers":["installer"],"eligibleMembers":["sqlite","mysql"],"group":"database"},{"kind":"parameter","id":"root","secret":false},{"kind":"parameter","id":"pw","secret":true},{"kind":"secret-resupply","id":"token"}],"problems":[],"parameters":[],"reliance":[]})).unwrap();
        let configuration = ConfigurationError::Unresolved {
            option: "k/main".into(),
            evaluation: Box::new(evaluation),
        };
        assert_eq!(
            AppError::from(configuration).missing_answers(),
            vec![
                row(
                    Feature,
                    "database",
                    "--configuration-input",
                    Some("input.intent.selections.database")
                ),
                row(
                    Parameter,
                    "root",
                    "--set root=VALUE",
                    Some("input.intent.parameters.root")
                ),
                row(Secret, "pw", "--set pw=VALUE", None),
                row(Secret, "token", "--set token=VALUE", None)
            ]
        );
        assert!(
            AppError::UnknownSlot { slot: "s".into() }
                .missing_answers()
                .is_empty()
        );
    }
}
