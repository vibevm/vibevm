#![deny(unsafe_code)]
use super::DoctorReport;
use crate::display::{HumanPrinter, Role, count_noun};
impl DoctorReport {
    pub(crate) fn terminal(&self, mut h: HumanPrinter<std::io::Stdout>) {
        h.label(Role::Command, "Worktree doctor", "", 0);
        h.paragraph("Repository: ", &self.repo_root.display().to_string(), 12);
        h.paragraph(
            "Filesystem: ",
            &format!(
                "{} (volume {}), reflink {}",
                self.filesystem,
                self.volume_id,
                match self.reflink_supported {
                    Some(true) => "supported",
                    Some(false) => "not supported",
                    None => "unverified",
                }
            ),
            12,
        );
        h.section();
        let count = self.leaks.len();
        h.label(
            if count > 0 {
                Role::Warning
            } else {
                Role::Success
            },
            "Leaks: ",
            &count.to_string(),
            7,
        );
        for f in &self.leaks {
            let label = serde_json::to_value(f.class).unwrap_or_default();
            let name = label.as_str().unwrap_or("problem").replace('-', " ");
            h.label(Role::Warning, "  ! ", &format!("{name}: {}", f.subject), 4);
            h.paragraph("    Why: ", &f.detail, 9);
            h.paragraph("    Fix: ", &f.remedy, 9)
        }
        h.section();
        h.label(Role::Command, "Hydration", "", 0);
        for rule in &self.hydration {
            h.paragraph(
                "  ",
                &format!(
                    "{}{}: {} {} {}",
                    rule.path.display(),
                    if rule.example { " (example)" } else { "" },
                    rule.configured_mode,
                    h.arrow(),
                    rule.effective_mode
                ),
                4,
            )
        }
        let b = &self.build_owner;
        h.paragraph("Build owner: ", &b.label, 13);
        if let Some(t) = &b.target_path {
            h.paragraph("  Target: ", &t.display().to_string(), 10)
        }
        if let Some(w) = &b.wrapper {
            h.paragraph("  Wrapper: ", w, 11)
        }
        if let Some(n) = &b.hydration_note {
            h.paragraph("  ", n, 4)
        }
        h.section();
        h.label(Role::Command, "Package storage", "", 0);
        if let Some(s) = &self.storage {
            h.paragraph(
                "  ",
                &format!(
                    "{}: {} ({}, {} volume, {})",
                    s.library_id,
                    s.library_path.display(),
                    s.filesystem,
                    if s.same_volume { "same" } else { "different" },
                    s.effective_mode
                ),
                4,
            )
        } else {
            h.paragraph("  ", "No settings directory configured.", 4)
        }
        h.section();
        let net = &self.network;
        h.label(
            Role::Command,
            "Network: ",
            if net.offline {
                "offline"
            } else if net.http_enabled {
                "HTTP enabled"
            } else {
                "HTTP disabled"
            },
            9,
        );
        h.paragraph(
            "  Proxy: ",
            &format!(
                "{} {}{}",
                net.proxy_source,
                net.proxy_url_redacted.as_deref().unwrap_or_default(),
                if net.no_proxy_active {
                    " (NO_PROXY active)"
                } else {
                    ""
                }
            ),
            9,
        );
        h.paragraph("  TLS: ", &net.ca_source, 7);
        if let Some(p) = &net.ca_bundle {
            h.paragraph("  CA bundle: ", &p.display().to_string(), 13)
        }
        h.paragraph(
            "  Forge CLIs: ",
            &if net.available_forge_clis.is_empty() {
                "none".into()
            } else {
                net.available_forge_clis.join(", ")
            },
            14,
        );
        h.paragraph("  Note: ", &net.external_tools_note, 8);
        if !self.recommendations.is_empty() {
            h.section();
            h.label(Role::Command, "Recommendations", "", 0);
            for tip in &self.recommendations {
                for (i, line) in tip.lines().enumerate() {
                    h.paragraph(if i == 0 { "  * " } else { "    " }, line, 4)
                }
            }
        }
        h.finish(
            &format!(
                "Checked {}. Found {}.",
                count_noun(self.hydration.len(), "hydration rule", "hydration rules"),
                count_noun(count, "leak", "leaks")
            ),
            false,
        )
    }
}
