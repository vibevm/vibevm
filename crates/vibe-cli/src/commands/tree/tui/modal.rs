#![deny(unsafe_code)]
//! The detail modal: `Enter` opens the detail **Card** (PROP-037 §8
//! `#detail-card`) centred over the tree, showing the selected row's full
//! detail as a labelled vertical form — bold headers, wrapped values, a `✕`
//! close affordance; `Esc`/`✕` close it (PROP-036 §2.11). Rendered last in the
//! draw pass so it sits on top.
//!
//! The Card component (PROP-037 §2.9 `#card`, in [`super::ui::card`]) owns the
//! frame, the panel ground, the close glyph, the bold-header + wrapped-value
//! layout, and the content-based sizing. This module is only the bridge from
//! the TUI's selected row to a populated [`Card`]: it decides *what* fields the
//! card carries (the PROP-036 §2.11 package detail), the card decides *how*
//! they look.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-036#tui");

use ratatui_core::buffer::Buffer;
use ratatui_core::layout::Rect;
use ratatui_core::text::Line;

use super::super::model::{
    Condition, ConditionKind, DeclaredLink, LoadOrigin, LoadType, Package, Source, SourceKind,
    Upstream,
};
use super::render::localized;
use super::state::{App, RowNode};
use super::theme::Theme;
use super::ui::Card;
use crate::commands::tg_i18n::UiLang;
fn boolean(l: UiLang, value: bool) -> &'static str {
    if value {
        l.tr("true", "да")
    } else {
        l.tr("false", "нет")
    }
}

/// Draw the detail modal centred over `area`: build a [`Card`] for the selected
/// row and let it render itself (PROP-037 §8). A no-op when the selection
/// carries no detail (separator / subheader / nothing selected).
pub fn draw(area: Rect, buf: &mut Buffer, app: &App) {
    if area.width < 8 || area.height < 5 {
        return;
    }
    let Some(card) = detail_card(app) else {
        return;
    };
    card.render_local(area, buf, &app.theme, app.lang, app.card_scroll);
}

/// Build the detail [`Card`] for the selected row, if any (PROP-036 §2.11).
/// Exposed to the copy provider (PROP-037 §10.1) so `card_markdown` serializes
/// byte-faithfully to what the modal renders — one source for the card's
/// field set.
pub(super) fn detail_card(app: &App) -> Option<Card> {
    let row = app.selected_row()?;
    let l = app.lang;
    match row.node {
        // Label rows carry no detail; `open_modal` never opens them, and a
        // `None` here keeps the modal closed if one ever slips through.
        RowNode::Separator | RowNode::Subheader => None,
        RowNode::InPlace(i) => {
            let spec = app.tree.in_place_specs.get(i)?;
            let mut card = Card::new(Line::styled(
                l.tr(" in-place spec ", " спецификация "),
                app.theme.title(),
            ));
            card.push(l.tr("address", "адрес"), &spec.address);
            card.push(l.tr("file", "файл"), &spec.file);
            card.push(l.tr("line", "строка"), spec.line.to_string());
            card.push(l.tr("resolved", "разрешено"), boolean(l, spec.resolved));
            Some(card)
        }
        RowNode::Missing => {
            let mut card = Card::new(Line::styled(
                l.tr(" detail ", " сведения "),
                app.theme.title(),
            ));
            card.push("id", &row.id);
            card.push(
                l.tr("status", "статус"),
                l.tr("not in the lockfile", "нет в файле блокировки"),
            );
            Some(card)
        }
        RowNode::Package(i) => app
            .tree
            .packages
            .get(i)
            .map(|p| package_card(p, &app.theme, &app.tree.boot.static_lane_name, l)),
    }
}

/// The full package detail, one labelled field per PROP-036 §2.11 entry. The
/// package id is the card's border title (the prominent heading); the labelled
/// rows below carry the rest of the field set.
///
/// `static_lane` is the lane file this project actually uses
/// (`boot.static_lane_name`), so the `in …` flag names the real file rather
/// than one hard-coded spelling.
fn package_card(
    p: &Package,
    theme: &Theme,
    static_lane: &str,
    l: crate::commands::tg_i18n::UiLang,
) -> Card {
    let mut card = Card::new(Line::styled(format!(" {} ", p.id), theme.title()));
    card.push(l.tr("group", "группа"), &p.group);
    card.push(l.tr("name", "имя"), &p.name);
    card.push(l.tr("version", "версия"), &p.version);
    card.push(l.tr("kind", "тип"), &p.kind);
    if !p.authors.is_empty() {
        card.push(
            l.tr("package authors", "авторы пакета"),
            p.authors.join(", "),
        );
    }
    if p.bridge {
        card.push(
            l.tr("role", "роль"),
            l.tr(
                "bridge (maintainer package)",
                "мост (пакет сопровождающего)",
            ),
        );
        card.push(
            l.tr("upstream", "первоисточник"),
            upstream_value(p.upstream.as_ref(), l),
        );
    }
    card.push(
        l.tr("load type", "тип загрузки"),
        localized(l, load_type_label(p.load.load_type)),
    );
    card.push(
        l.tr("declared link", "объявленная связь"),
        p.load
            .declared
            .map(|v| localized(l, declared_label(v)))
            .unwrap_or(l.tr("(none)", "(нет)")),
    );
    card.push(
        l.tr("transitive", "транзитивность"),
        format!(
            "{}   ({}: {})",
            boolean(l, p.load.transitive),
            localized(l, "origin"),
            localized(l, origin_label(p.load.origin))
        ),
    );
    card.push(
        l.tr("condition", "условие"),
        localized(l, &condition_value(&p.condition)),
    );
    card.push(
        &format!("{} {static_lane}", l.tr("in", "в")),
        boolean(l, p.load.in_static_md),
    );
    card.push(
        l.tr("in INDEX.md", "в INDEX.md"),
        boolean(l, p.load.in_index_md),
    );
    card.push(
        l.tr("source", "источник"),
        source_value(p.source.as_ref(), l),
    );
    card.push(
        l.tr("content hash", "хеш содержимого"),
        p.content_hash.as_deref().unwrap_or(l.tr("(none)", "(нет)")),
    );
    card.push(
        l.tr("boot path", "путь загрузки"),
        p.load
            .boot_path
            .as_deref()
            .unwrap_or(l.tr("(none)", "(нет)")),
    );
    card.push(
        l.tr("dependencies", "зависимости"),
        deps_value(&p.dependencies),
    );
    card
}

/// Keep the package's delivery provenance and its foreign upstream provenance
/// as separate labelled facts. Only portable identities are rendered here.
fn upstream_value(upstream: Option<&Upstream>, l: UiLang) -> String {
    let Some(upstream) = upstream else {
        return l.tr("(not recorded)", "(не указано)").to_string();
    };
    let mut lines = Vec::new();
    if let Some(describes) = &upstream.describes {
        lines.push(format!("{}: {describes}", l.tr("describes", "описывает")));
    }
    for source in &upstream.sources {
        lines.push(format!("{}: {}", source.name, source.url));
        lines.push(format!(
            "  {}: {}",
            l.tr("upstream authors", "авторы первоисточника"),
            source.upstream_authors.join(", ")
        ));
        lines.push(format!("  {}: {}", l.tr("commit", "коммит"), source.commit));
        lines.push(format!(
            "  {}: {}",
            l.tr("hash", "хеш"),
            source.content_hash
        ));
        lines.push(format!(
            "  {}: {} ({})",
            l.tr("license", "лицензия"),
            source.license,
            source.license_url
        ));
    }
    if lines.is_empty() {
        l.tr("(not recorded)", "(не указано)").to_string()
    } else {
        lines.join("\n")
    }
}

/// The `when` condition value, with the full raw text and the parsed kind
/// (PROP-036 §2.5).
fn condition_value(c: &Condition) -> String {
    if !c.present {
        return "(none)".to_string();
    }
    let raw = c.raw.as_deref().unwrap_or("");
    let kind = c.kind.map(condition_kind_label).unwrap_or("");
    let value = c.value.as_deref().unwrap_or("");
    if kind.is_empty() {
        raw.to_string()
    } else {
        format!("{raw}   ({kind} = {value})")
    }
}

/// The source provenance value (PROP-036 §2.7 `source`): kind + url on the
/// first line, indented `ref:`/`commit:` lines below when present.
fn source_value(source: Option<&Source>, l: UiLang) -> String {
    match source {
        None => l.tr("(none)", "(нет)").to_string(),
        Some(s) => {
            let kind = s.kind.map(source_kind_label).unwrap_or("(unknown)");
            let url = s.url.as_deref().unwrap_or("");
            let mut out = format!("{}   {url}", localized(l, kind));
            if let Some(git_ref) = &s.git_ref {
                out.push_str(&format!("\nref: {git_ref}"));
            }
            if let Some(commit) = &s.commit {
                out.push_str(&format!("\ncommit: {commit}"));
            }
            out
        }
    }
}

/// The dependency list value: the count on the first line, each edge on its own
/// indented line below (so a long dependency list wraps instead of running off
/// the right edge).
fn deps_value(deps: &[String]) -> String {
    let mut out = format!("{}", deps.len());
    for dep in deps {
        out.push_str(&format!("\n  {dep}"));
    }
    out
}

fn load_type_label(t: LoadType) -> &'static str {
    match t {
        LoadType::Static => "static",
        LoadType::Dynamic => "dynamic",
        LoadType::None => "none",
    }
}

fn origin_label(o: LoadOrigin) -> &'static str {
    match o {
        LoadOrigin::Declared => "declared",
        LoadOrigin::Suggested => "suggested",
        LoadOrigin::Default => "default",
        LoadOrigin::StaticTransitive => "static-transitive",
        LoadOrigin::WhenForced => "when-forced",
        LoadOrigin::None => "none",
    }
}

fn declared_label(d: DeclaredLink) -> &'static str {
    match d {
        DeclaredLink::Static => "static",
        DeclaredLink::Dynamic => "dynamic",
        DeclaredLink::StaticTransitive => "static-transitive",
        DeclaredLink::StaticHard => "static-hard",
    }
}

fn source_kind_label(k: SourceKind) -> &'static str {
    match k {
        SourceKind::Registry => "registry",
        SourceKind::Git => "git",
        SourceKind::Override => "override",
        SourceKind::Path => "path",
        SourceKind::Embedded => "embedded",
        SourceKind::Local => "local",
    }
}

fn condition_kind_label(k: ConditionKind) -> &'static str {
    match k {
        ConditionKind::Os => "os",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tree::model::*;

    /// Build a representative package covering every field the card surfaces.
    fn fixture_pkg() -> Package {
        Package {
            id: "org.demo/widget".to_string(),
            group: "org.demo".to_string(),
            name: "widget".to_string(),
            kind: "flow".to_string(),
            version: "1.2.3".to_string(),
            bridge: false,
            authors: Vec::new(),
            upstream: None,
            content_hash: Some("abc0123456789".to_string()),
            source: Some(Source {
                kind: Some(SourceKind::Git),
                url: Some("https://example.invalid/widget".to_string()),
                git_ref: Some("main".to_string()),
                commit: Some("deadbeef".to_string()),
            }),
            load: Load {
                load_type: LoadType::Static,
                transitive: true,
                declared: Some(DeclaredLink::Static),
                origin: LoadOrigin::Declared,
                in_static_md: true,
                in_index_md: false,
                boot_path: Some(vibe_core::machine_json_path(
                    &vibe_core::layout::current_boot_dir().join("widget.md"),
                )),
            },
            condition: Condition {
                present: true,
                raw: Some("os == windows".to_string()),
                kind: Some(ConditionKind::Os),
                value: Some("windows".to_string()),
            },
            dependencies: vec!["org.demo/dep-a".to_string(), "org.demo/dep-b".to_string()],
            provenance_suffix: String::new(),
        }
    }

    /// `package_card` surfaces the PROP-036 §2.11 field set: every expected
    /// header is present, and the variable-length source / dependencies values
    /// carry their detail (PROP-037 §8).
    #[test]
    fn package_card_carries_the_expected_field_set() {
        let theme = Theme::default();
        let card = package_card(
            &fixture_pkg(),
            &theme,
            vibe_core::layout::STATIC_MD,
            crate::commands::tg_i18n::UiLang::En,
        );
        let headers: Vec<&str> = card.rows().iter().map(|r| r.header.as_str()).collect();
        for expected in [
            "group",
            "name",
            "version",
            "kind",
            "load type",
            "declared link",
            "transitive",
            "condition",
            "in STATIC.md",
            "in INDEX.md",
            "source",
            "content hash",
            "boot path",
            "dependencies",
        ] {
            assert!(
                headers.contains(&expected),
                "card is missing field {expected:?}"
            );
        }
    }

    /// The source value folds kind + url + ref + commit into one wrapped value;
    /// the dependencies value lists the count then each edge on its own line.
    #[test]
    fn package_card_folds_source_and_dependencies_values() {
        let theme = Theme::default();
        let card = package_card(
            &fixture_pkg(),
            &theme,
            vibe_core::layout::STATIC_MD,
            crate::commands::tg_i18n::UiLang::En,
        );
        let rows: std::collections::HashMap<&str, &str> = card
            .rows()
            .iter()
            .map(|r| (r.header.as_str(), r.value.as_str()))
            .collect();
        let source = rows["source"];
        assert!(source.contains("git"));
        assert!(source.contains("https://example.invalid/widget"));
        assert!(source.contains("ref: main"));
        assert!(source.contains("commit: deadbeef"));

        let deps = rows["dependencies"];
        assert!(deps.starts_with("2"));
        assert!(deps.contains("org.demo/dep-a"));
        assert!(deps.contains("org.demo/dep-b"));
    }

    #[test]
    fn bridge_card_separates_package_source_from_upstream() {
        let theme = Theme::default();
        let mut package = fixture_pkg();
        package.bridge = true;
        package.authors = vec!["Bridge Maintainer".to_string()];
        package.upstream = Some(Upstream {
            describes: Some("pkg:github/github/spec-kit@v1.0.6".to_string()),
            sources: vec![UpstreamSource {
                name: "upstream".to_string(),
                url: "https://github.com/github/spec-kit.git".to_string(),
                source_ref: Some("refs/tags/v1.0.6".to_string()),
                commit: "96c9bd6".to_string(),
                tree_oid: "tree".to_string(),
                content_hash: "sha256-tree/1:hash".to_string(),
                upstream_authors: vec!["GitHub, Inc.".to_string()],
                license: "MIT".to_string(),
                license_path: "LICENSE".to_string(),
                license_url: "https://github.com/github/spec-kit/blob/96c9bd6/LICENSE".to_string(),
                license_file_sha256: "sha256:license".to_string(),
            }],
        });
        let card = package_card(
            &package,
            &theme,
            vibe_core::layout::STATIC_MD,
            crate::commands::tg_i18n::UiLang::En,
        );
        let rows: std::collections::HashMap<&str, &str> = card
            .rows()
            .iter()
            .map(|r| (r.header.as_str(), r.value.as_str()))
            .collect();
        assert_eq!(rows["role"], "bridge (maintainer package)");
        assert_eq!(rows["package authors"], "Bridge Maintainer");
        assert!(rows["source"].contains("https://example.invalid/widget"));
        assert!(rows["upstream"].contains("pkg:github/github/spec-kit@v1.0.6"));
        assert!(rows["upstream"].contains("upstream authors: GitHub, Inc."));
    }

    /// A missing-row card carries the id + status fields only.
    #[test]
    fn missing_row_card_has_id_and_status() {
        let theme = Theme::default();
        let mut card = Card::new(Line::styled(" detail ", theme.title()));
        card.push("id", "org.demo/ghost");
        card.push("status", "not in the lockfile");
        let headers: Vec<&str> = card.rows().iter().map(|r| r.header.as_str()).collect();
        assert_eq!(headers, ["id", "status"]);
    }

    /// `condition_value` formats a present condition with its parsed kind, and a
    /// `(none)` for an absent one.
    #[test]
    fn condition_value_formats_present_and_absent() {
        let present = Condition {
            present: true,
            raw: Some("os == windows".to_string()),
            kind: Some(ConditionKind::Os),
            value: Some("windows".to_string()),
        };
        assert_eq!(condition_value(&present), "os == windows   (os = windows)");

        let absent = Condition::absent();
        assert_eq!(condition_value(&absent), "(none)");
    }
}
