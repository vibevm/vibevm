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
    Some(match body {
        "A" => Prompt,
        "B" => Input,
        "C" => Start,
        "D" => Finish(None),
        _ => Finish(Some(body.strip_prefix("D;")?.parse().ok()?)),
    })
}
