specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-BEHAVIORAL-WITNESS-AND-FOLD");
use serde_json::{Value, json};
use specmark::spec;
use std::{fs, io, path::Path};
use vibe_workflow::{
    error::WorkflowErrorCode as Error,
    state::sha256,
    tracks::deslop::readers::{Frozen, Reading, replay_readers},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn file(name: &str) -> io::Result<Vec<u8>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/deslop-readers")
        .join(name);
    fs::read(&path)
        .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", path.display())))
}
struct Record {
    corpus: Vec<u8>,
    envelope: Vec<u8>,
    answers: Vec<u8>,
}
impl Record {
    fn load(name: &str) -> io::Result<Self> {
        Ok(Self {
            corpus: file(&format!("{name}.txt"))?,
            envelope: file(&format!("{name}.envelope.json"))?,
            answers: file(&format!("{name}-response.json"))?,
        })
    }
    fn reading(&self) -> Reading<'_> {
        Reading {
            corpus: &self.corpus,
            envelope: &self.envelope,
            answers: &self.answers,
        }
    }
}
#[test]
#[spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-BEHAVIORAL-WITNESS-AND-FOLD",
    r = 1
)]
fn sealed_readers_grade_each_answer() -> Result<()> {
    // Pin comes from the independent capture issuer; never derive it from the candidate ledger.
    let pin = "6d000e8d0d6c70c5b3b7f550b44f357f4b6339791e95c69120497a525564b5e9";
    let ledger = file("capture-receipt.json")?;
    let frozen = Frozen {
        scope: &file("scope.txt")?,
        questions: &file("questions.json")?,
        key: &file("key.json")?,
    };
    let [base, loss, fixed] = [
        Record::load("baseline")?,
        Record::load("lossy")?,
        Record::load("corrected")?,
    ];
    let (b, l, c) = (base.reading(), loss.reading(), fixed.reading());
    let grade = |f: &Frozen<'_>, left: Reading<'_>, right: Reading<'_>| {
        replay_readers(pin, &ledger, f, left, right)
    };
    let fail = Error::BehavioralWitnessMissing;
    let bad = grade(&frozen, b, l).map_err(|e| e.to_string())?;
    let eq = "now=7,deadline=7";
    let early = "now=6,deadline=7";
    assert_eq!(bad.lost, [eq]);
    assert!(bad.before.correct[eq] && !bad.after.correct[eq]);
    assert!(bad.before.correct[early] && bad.after.correct[early]);
    assert_eq!(bad.require_no_loss(), Err(Error::RatchetRegression));
    let good = grade(&frozen, b, c).map_err(|e| e.to_string())?;
    assert_eq!(good.require_no_loss(), Ok(()));
    for (g, r) in [(&bad.before, b), (&bad.after, l), (&good.after, c)] {
        assert_eq!(g.corpus_bytes, r.corpus.len());
        assert_eq!(
            g.input_bytes,
            r.corpus.len() + frozen.scope.len() + frozen.questions.len()
        );
    }
    assert!(
        bad.after.input_bytes < bad.before.input_bytes
            && good.after.input_bytes < good.before.input_bytes
    );
    assert!(good.after.correct.len() == 2 && good.after.correct.values().all(|v| *v));
    for wrong in [
        Reading {
            answers: b.answers,
            ..l
        },
        Reading {
            envelope: b.envelope,
            ..l
        },
        Reading {
            corpus: c.corpus,
            ..l
        },
        Reading {
            answers: &[l.answers, b"\n"].concat(),
            ..l
        },
    ] {
        assert_eq!(grade(&frozen, b, wrong), Err(fail));
    }
    for wrong in [
        Frozen {
            scope: b"different",
            ..frozen
        },
        Frozen {
            questions: b"[]",
            ..frozen
        },
        Frozen {
            key: b"[]",
            ..frozen
        },
    ] {
        assert_eq!(grade(&wrong, b, l), Err(fail));
    }
    assert_eq!(replay_readers("", &ledger, &frozen, b, c), Err(fail));
    // Even when a test issuer attests to these changed observations, they cannot pass policy.
    let original: Value = serde_json::from_slice(&ledger)?;
    let seals = &original["corpora"];
    for field in [
        "allowed_files",
        "key_disclosed_at",
        "reader_id",
        "dispatch_id",
        "task_id",
        "key_frozen_at",
        "envelope_sha256",
    ] {
        let mut altered = original.clone();
        match field {
            "allowed_files" => altered["corpora"]["2"][field]
                .as_array_mut()
                .ok_or("inventory")?
                .push(json!("key.json")),
            "key_disclosed_at" => altered[field] = seals["2"]["sealed_at"].clone(),
            "key_frozen_at" => altered[field] = seals["2"]["issued_at"].clone(),
            _ => altered["corpora"]["2"][field] = seals["1"][field].clone(),
        }
        let bytes = serde_json::to_vec(&altered)?;
        assert_eq!(
            replay_readers(&sha256(&bytes), &bytes, &frozen, b, l),
            Err(fail),
            "{field}"
        );
    }
    Ok(())
}
