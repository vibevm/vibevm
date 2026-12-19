#![deny(unsafe_code)]
use super::*;
impl CommitScreenState {
    pub(super) fn context_line(&self, width: u16, theme: &Theme, lang: UiLang) -> String {
        let Some(s) = &self.snapshot else {
            return lang.tr("Loading…", "Загрузка…").into();
        };
        let ascii = theme.tier() == Tier::T0;
        if let Some(rebase) = self.interactive() {
            let place = if s.place_id.is_empty() {
                s.context_place_label()
            } else {
                &s.place_id
            };
            return format!(
                "{} : {} {} {}",
                clean_text(place),
                clean_text(&rebase.branch),
                if ascii { "|" } else { "·" },
                lang.tr("rebasing", "перебазирование")
            );
        }
        let base = format!(
            "{} : {}",
            clean_text(s.context_place_label()),
            clean_text(s.repo.branch.as_deref().unwrap_or("HEAD"))
        );
        let (mut full, mut short) = (base.clone(), base);
        if let Some(target) = &s.merge_target {
            let target = clean_text(target.strip_prefix("refs/heads/").unwrap_or(target));
            full += &format!(" · {} {target}", lang.tr("into", "в"));
            short += &format!(" {} {target}", if ascii { "->" } else { "→" });
            if let Some((a, b)) = s.target_counts {
                full += &format!(
                    ": {a} {}, {b} {}",
                    lang.tr("ahead", "впереди"),
                    lang.tr("behind", "позади")
                );
                short += &if ascii {
                    format!(" +{a} -{b}")
                } else {
                    format!(" ↑{a} ↓{b}")
                };
            }
        }
        if let Some(r) = &s.remote {
            let remote = r
                .tracking_ref
                .strip_prefix("refs/remotes/")
                .unwrap_or(&r.tracking_ref)
                .split('/')
                .next()
                .unwrap_or("origin");
            full += &format!(
                " · {}: {} {}, {} {}",
                clean_text(remote),
                r.ahead,
                lang.tr("to push", "к отправке"),
                r.behind,
                lang.tr("to pull", "к получению")
            );
            short += &if ascii {
                format!(
                    " {} +{} -{}",
                    lang.tr("remote", "сервер"),
                    r.ahead,
                    r.behind
                )
            } else {
                format!(" ☁ ↑{} ↓{}", r.ahead, r.behind)
            };
        }
        if Line::raw(&full).width() <= width as usize {
            full
        } else {
            short
        }
    }
}
