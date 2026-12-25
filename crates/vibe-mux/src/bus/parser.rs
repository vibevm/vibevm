//! Parse command text without invoking a shell or interpreting format strings.
use super::{
    commands::{self, CommandSpec},
    target::Target,
};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Invocation {
    pub socket_name: Option<String>,
    pub socket_path: Option<String>,
    pub config: Option<String>,
    pub commands: Vec<Command>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Command {
    pub spec: &'static CommandSpec,
    /// Retain repeated flags (for example -e) and ordering.
    pub flags: Vec<(char, Option<String>)>,
    pub args: Vec<String>,
}

impl Command {
    pub fn has(&self, flag: char) -> bool {
        self.flags.iter().any(|(key, _)| *key == flag)
    }
    pub fn value(&self, flag: char) -> Option<&str> {
        self.flags
            .iter()
            .rev()
            .find(|(key, _)| *key == flag)?
            .1
            .as_deref()
    }
    /// Only call for target-bearing options: client names, separators and
    /// new-session names are raw strings even when spelled -t or -s.
    pub fn target(&self, flag: char) -> Result<Option<Target>, &'static str> {
        self.value(flag).map(str::parse).transpose()
    }
}

pub fn parse(input: &str) -> Result<Invocation, String> {
    let mut result = Invocation::default();
    let mut words = Vec::new();
    let mut word = String::new();
    let mut started = false;
    let mut quote = None;
    let mut chars = input.chars();
    while let Some(c) = chars.next() {
        if quote.is_none() && (c.is_whitespace() || c == ';') {
            if started {
                words.push(std::mem::take(&mut word));
                started = false;
            }
            if c == ';' {
                result.push(std::mem::take(&mut words))?;
            }
            continue;
        }
        started = true;
        match c {
            '\\' if quote != Some('\'') => word.push(chars.next().ok_or("dangling escape")?),
            _ if quote == Some(c) => quote = None,
            '\'' | '"' if quote.is_none() => quote = Some(c),
            _ => word.push(c),
        }
    }
    if quote.is_some() {
        return Err("unterminated quote".into());
    }
    if started {
        words.push(word);
    }
    if !words.is_empty() || result.commands.is_empty() {
        result.push(words)?;
    }
    Ok(result)
}

impl Invocation {
    fn push(&mut self, words: Vec<String>) -> Result<(), String> {
        let mut words = words.into_iter().peekable();
        if self.commands.is_empty() {
            words.next_if(|s| s == "tmux");
            while let Some(option) = words.next_if(|s| s.starts_with('-')) {
                if option == "--" {
                    break;
                }
                let slot = match option.as_bytes().get(1) {
                    Some(b'L') => &mut self.socket_name,
                    Some(b'S') => &mut self.socket_path,
                    Some(b'f') => &mut self.config,
                    _ => return Err(format!("unknown global option {option}")),
                };
                *slot = Some(argument(&option[2..], &mut words, &option)?);
            }
        }
        let name = words.next().ok_or("missing command")?;
        let spec = commands::lookup(&name).ok_or_else(|| format!("unknown command {name}"))?;
        let mut flags = Vec::new();
        while let Some(option) = words.next_if(|s| s.starts_with('-') && s != "-") {
            if option == "--" {
                break;
            }
            let mut keys = option[1..].chars();
            while let Some(key) = keys.next() {
                if spec.switches.contains(key) {
                    flags.push((key, None));
                } else if spec.values.contains(key) {
                    let value = argument(keys.as_str(), &mut words, &option)?;
                    if spec.name == "refresh-client" && key == 'C' {
                        let valid = value.split_once('x').is_some_and(|(x, y)| {
                            [x, y].iter().all(|n| n.parse::<u16>().is_ok_and(|v| v > 0))
                        });
                        if !valid {
                            return Err("expected -C WxH".into());
                        }
                    }
                    flags.push((key, Some(value)));
                    break;
                } else {
                    return Err(format!("{name}: unknown option -{key}"));
                }
            }
        }
        self.commands.push(Command {
            spec,
            flags,
            args: words.collect(),
        });
        Ok(())
    }
}

fn argument(
    rest: &str,
    words: &mut impl Iterator<Item = String>,
    option: &str,
) -> Result<String, String> {
    if rest.is_empty() {
        words
            .next()
            .ok_or_else(|| format!("missing argument for {option}"))
    } else {
        Ok(rest.into())
    }
}
