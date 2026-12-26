#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A08-pult-and-sets#rail");
use super::*;
use std::sync::LazyLock;
// Unicode 16: NFD(c.casefold()) where different from c.lower(), excluding algorithmic Hangul.
static FOLD: LazyLock<BTreeMap<char, String>> =
    LazyLock::new(|| serde_json::from_str(include_str!("fold.json")).unwrap());
fn fold(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_ascii() {
            out.push(c.to_ascii_lowercase())
        } else if ('가'..='힣').contains(&c) {
            let i = c as u32 - 0xac00;
            for n in [0x1100 + i / 588, 0x1161 + i % 588 / 28, 0x11a7 + i % 28] {
                if n != 0x11a7 {
                    out.push(char::from_u32(n).unwrap())
                }
            }
        } else if let Some(s) = FOLD.get(&c) {
            out.push_str(s)
        } else {
            out.extend(c.to_lowercase())
        }
    }
    out
}
pub fn complete(q: &mut String, info: &BTreeMap<SetMember, CardInfo>) {
    let start = q.rfind(' ').map_or(0, |i| i + 1);
    let prefix = fold(&q[start..]);
    let mut choices: Vec<_> =
        "repo: status: статус: pr: pr:open pr:closed pr:merged pr:draft pr:none"
            .split_whitespace()
            .map(str::to_owned)
            .collect();
    for i in info.values() {
        choices.extend([
            format!("repo:{}", i.repo),
            format!("pr:{}", i.pr),
            format!("status:{}", i.status),
            format!("статус:{}", i.status),
        ])
    }
    if let Some(c) = choices
        .iter()
        .find(|c| fold(c).starts_with(&prefix) && fold(c) != prefix)
    {
        q.truncate(start);
        q.push_str(c);
        if !c.ends_with(':') {
            q.push(' ')
        }
    }
}
pub fn matches<'a>(
    q: &str,
    rows: &'a [AgentStatusRecord],
    info: &'a BTreeMap<SetMember, CardInfo>,
) -> impl Fn(&SetMember) -> bool + 'a {
    let query = fold(q);
    let index: BTreeMap<_, _> = rows.iter().map(|r| (SetMember::agent(r), r)).collect();
    move |m| {
        if query.is_empty() {
            return true;
        }
        let empty = CardInfo::default();
        let i = info.get(m).unwrap_or(&empty);
        let mut fields = vec![
            &*m.key().id,
            &m.key().host.0,
            &i.name,
            &i.branch,
            &i.repo,
            &i.extra,
        ];
        if let Some(r) = index.get(m) {
            let d = &r.lead.details;
            fields.push(&r.owner.workspace.worktree_id);
            if let Some(p) = r.owner.provider {
                fields.extend([p.slug(), p.display_name()])
            }
            fields.extend(
                [
                    &d.prompt,
                    &d.last_assistant_message,
                    &d.interactive_prompt,
                    &d.tool_input,
                    &d.agent_type,
                ]
                .into_iter()
                .filter_map(|s| s.as_deref()),
            );
            for c in &d.children {
                fields.push(&c.id);
                if let Some(t) = &c.agent_type {
                    fields.push(t)
                }
            }
        }
        let text = fold(&fields.join(" "));
        let mut active = [false; 3];
        let mut matched = [false; 3];
        for token in query.split_whitespace() {
            let (k, v) = token.split_once(':').unwrap_or(("", token));
            let (n, value) = match k {
                "repo" => (0, i.repo.as_str()),
                "status" | "статус" => (1, i.status.as_str()),
                "pr" => (2, if i.pr.is_empty() { "none" } else { &i.pr }),
                _ => {
                    if !text.contains(token) {
                        return false;
                    }
                    continue;
                }
            };
            if !v.is_empty() {
                active[n] = true;
                matched[n] |= fold(value) == v
                    || (n == 2 && fold(&i.pr_state) == v)
                    || (n == 1
                        && index.get(m).is_some_and(|r| {
                            let label = r.label();
                            [label.en, label.ru]
                                .iter()
                                .any(|s| fold(s).replace(char::is_whitespace, "_") == v)
                        }))
            }
        }
        (0..3).all(|n| !active[n] || matched[n])
    }
}
