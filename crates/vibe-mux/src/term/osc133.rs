#![deny(unsafe_code)]
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum ShellMark {
    Prompt,
    Input,
    Start,
    Finish(Option<i32>),
}
pub fn parse(body: &str) -> Option<ShellMark> {
    use ShellMark::*;
    let mut fields = body.split(';').peekable();
    let mark = match fields.next()? {
        "A" => Prompt,
        "B" => Input,
        "C" => Start,
        "D" if fields.peek().is_some_and(|s| !s.contains('=')) => {
            Finish(Some(fields.next()?.parse().ok()?))
        }
        "D" => Finish(None),
        _ => return None,
    };
    fields
        .all(|field| {
            field
                .split_once('=')
                .is_some_and(|(key, _)| !key.is_empty())
        })
        .then_some(mark)
}
