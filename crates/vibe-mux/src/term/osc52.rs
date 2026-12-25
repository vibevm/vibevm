#![deny(unsafe_code)]
use base64::{Engine, engine::general_purpose::STANDARD};

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Osc52Write {
    pub selections: String,
    pub text: String,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    Query,
    Separator,
    Selection,
    TooLarge,
    Empty,
    Encoding,
}

pub const MAX_COPY_BYTES: usize = crate::clipboard::text::MAX_TEXT;
pub const MAX_BASE64_BYTES: usize = MAX_COPY_BYTES.div_ceil(3) * 4;

pub fn parse(body: &str) -> Result<Osc52Write, Refusal> {
    let (pc, pd) = body.split_once(';').ok_or(Refusal::Separator)?;
    if pd == "?" {
        return Err(Refusal::Query);
    }
    if !pc
        .bytes()
        .all(|b| matches!(b, b'c' | b'p' | b'q' | b's' | b'0'..=b'7'))
    {
        return Err(Refusal::Selection);
    }
    let data: Vec<_> = pd
        .bytes()
        .filter(|b| !b.is_ascii_whitespace() && *b != 11)
        .take(MAX_BASE64_BYTES + 1)
        .collect();
    if data.len() > MAX_BASE64_BYTES {
        return Err(Refusal::TooLarge);
    }
    if data.is_empty() {
        return Err(Refusal::Empty);
    }
    let bytes = STANDARD.decode(data).map_err(|_| Refusal::Encoding)?;
    if bytes.len() > MAX_COPY_BYTES {
        return Err(Refusal::TooLarge);
    }
    let text = String::from_utf8(bytes).map_err(|_| Refusal::Encoding)?;
    Ok(Osc52Write {
        selections: if pc.is_empty() { "c" } else { pc }.into(),
        text,
    })
}
#[test]
fn validation() {
    use Refusal::*;
    for (s, r) in [
        ("c;?", Query),
        (";", Empty),
        ("z;YWJj", Selection),
        ("c", Separator),
        ("p;/w==", Encoding),
        ("c;YWJ!", Encoding),
    ] {
        assert_eq!(parse(s), Err(r));
    }
    let over_64k = "x".repeat(96 * 1024);
    let encoded = STANDARD.encode(&over_64k);
    assert_eq!(
        parse(&format!("c;{encoded}")).unwrap().text.len(),
        96 * 1024
    );
    assert_eq!(
        parse(&format!("c;{}", "A".repeat(MAX_BASE64_BYTES + 1))),
        Err(TooLarge)
    );
    assert_eq!(parse("cpqs07;YQo=").unwrap().text, "a\n");
}
