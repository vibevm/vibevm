#![deny(unsafe_code)]
pub fn inline_math(text: &str) -> Option<&str> {
    math_nodes(text).next()
}
pub fn math_nodes(mut text: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        loop {
            let (_, rest) = text.split_once('$')?;
            let (body, tail) = rest.split_once('$')?;
            if let Some(node) = expression(body) {
                text = tail;
                return Some(node);
            }
            text = rest;
        }
    })
}
pub(super) fn expression(body: &str) -> Option<&str> {
    if body.trim() != body
        || body.is_empty()
        || body.contains(['\n', '$'])
        || body.contains(".tsx")
        || body.contains(".ts")
        || body.contains("...")
        || body.contains(").")
        || body.ends_with('(')
        || body.chars().all(|c| c.is_ascii_digit() || c == '.')
    {
        return None;
    }
    if body.starts_with(|c: char| c.is_ascii_digit())
        && body
            .split_whitespace()
            .nth(1)
            .is_some_and(|s| s.starts_with(char::is_alphabetic))
    {
        return None;
    }
    let mut depth = 0;
    for c in body.chars() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            _ => {}
        }
    }
    (depth == 0).then_some(body)
}
