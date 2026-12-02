# VSDD-INSPECTORS-S3-COMPAT-10

Planned at commit `017ef2917`. Locate code by item name.

**Outcome.** The public layout publish wire includes a typed comparison only when a previous release was compared.

**Write.** `schemas/registry_layout_publish_report.jtd.json`, `crates/vibe-wire/src/generated/registry_layout_publish_report/mod.rs`, `crates/vibe-cli/src/commands/registry/publish/layout.rs`, `crates/vibe-cli/tests/cli_registry_layout_publish.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_registry_layout_publish typed_layout_anchor_comparison`

**Depends on.** `VSDD-INSPECTORS-S3-COMPAT-5`, `VSDD-INSPECTORS-S3-COMPAT-7`, `VSDD-INSPECTORS-S3-COMPAT-8`

**Read first.** `schemas/registry_layout_publish_report.jtd.json` (canonical JTD), `xtask/src/codegen/mod.rs` (pinned generation), `crates/vibe-cli/src/commands/registry/publish/layout.rs` (RegistryLayoutPublishReport literal), `crates/vibe-cli/tests/cli_registry_layout_publish.rs` (typed output), compat::CompatReport and layout_publish::publish_with_anchor_policy.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-PUBLISH-GATE`. Leave status unchanged until the cross-transport facade gate.

**Decisions already made.** Preserve all existing members. Add optional `anchor_compat` by reference to a closed typed report (protocol, candidate, baseline, ordered anchors); model anchor rows by classification, with required nullable kind_before/kind_after only on kind-changed. Preserve absent versus null and the standalone wire values. No untyped JSON blob, flattened local wrapper or hand edit of generated Rust.

**Tests and steps.**
1. Update the JTD source, run host `cargo xtask codegen` using `tools/jtd-codegen/jtd-codegen`; run the codegen drift check and retain only this schema’s generated module. Baseline wc -l in Write order: 98, 79, 142, 359. Keep changes under 500 lines and authored src below 600; run fmt and clippy -D warnings; only the lead regenerates specmap.json.
2. In layout::run call the policy-aware publisher with its shared flag; convert the optional result into the generated field, preserving the completed comparison. Serialize the named public type directly. Leave common refusal handling and text presentation to COMPAT-9.
3. In `typed_layout_anchor_comparison`, use UserScratch with a temporary localdir and package org.acme/auth. First publish 1.0.0 with plain D#A: assert key absent, typed field None. Preview 1.1.0 with A changed to req and the explicit waiver: deserialize real stdout into RegistryLayoutPublishReport, inspect Some(protocol=vibe-anchor-compat/1) and the typed kind-changed row; assert the raw row has kind_before:null and kind_after:req. Round-trip through the public type and compare the payload to the standalone comparison. No network or writes to the registry in preview. Run the named Check.

**Not in this entry.** Modifying other transports, the standalone protocol or the runtime classification policy.

Entries that write `crates/vibe-cli/src/commands/registry/publish/layout.rs`, `crates/vibe-cli/tests/cli_registry_layout_publish.rs`, `schemas/registry_layout_publish_report.jtd.json`, `crates/vibe-wire/src/generated/registry_layout_publish_report/mod.rs` run one after another.
