# VSDD-PACKAGE-CORE-1

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** An offline consumer initializes from the shipped VibeSDD flow and folds its first pinned requirement into the unmodified starter.

**Write.** `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibe.toml`, `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/bootstrap/principles.xml`, `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/processes/vibesdd.toml`, `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/boot/00-flow-vibesdd.xml`, `crates/vibe-cli/tests/vibesdd_core_install.rs`, `crates/vibe-cli/tests/vibesdd_package/support.rs`, `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test vibesdd_core_install starter_accepts_first_pin -- --exact`

**Depends on.** `VSDD-PACKAGE-CORE-0`, `VSDD-FOUNDATION-LOCAL-CHANGE`, `VSDD-FOUNDATION-CHANGE-OP`, `VSDD-FOUNDATION-SPEC-FMT`, `VSDD-FOUNDATION-SPEC-NEW`, `VSDD-PROCESS-AUTHORED`, `VSDD-PROCESS-GATES`, `VSDD-PROCESS-BOOTSTRAP`

**Read first.**
- `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml`: manifest through bootstrap.
- `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`: process selectors and bootstrap reports.
- `crates/vibe-specdoc/src/xml_out.rs`: `render`, including final LF.
- `crates/vibe-cli/tests/cli_declared_boot.rs`: isolated registry install.
- `crates/vibe-cli/tests/cli_change.rs`: `UserScratch::vibe` and native change ID.
- `crates/vibe-cli/tests/cli_skill.rs`: `run_json` and the projection dry-run report.
- `crates/vibe-core/src/manifest/document.rs`: `Manifest::read` validates.
- `crates/vibe-cli/tests/cli_units.rs`: `addresses`.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-MANIFEST`, `spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-DEPENDENCIES`, `spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-PROCESS`, `spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-BOOTSTRAP`. Status: only VIBESDD-MANIFEST becomes impl/done here. Keep verifies edges for partial dependency, process and bootstrap coverage; terminal owners are SKILLS-5, CORE-4 and SKILLS-6 respectively.

**Decisions already made.**
- All Write files are new (0 lines) except PROP-091 (33 lines; first status and non-fact introduction only). Budget 450 changed lines. No production Rust, Cargo changes, public library items, new error codes, or generated files. Use `specmark::scope!` first in Rust files and `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-BOOTSTRAP")]` on the test (repeat for the other three facts). No production unwrap/expect; cargo fmt, clippy -D warnings, src budget 600, public lib doctests and implements markers unchanged; lead regenerates specmap.json.
- Use UTF-8 LF including one terminal LF throughout. Keep authored root immutable. `spec fmt` admits only selected specs-root-relative sources, so check the copied `principles.xml` after asserting exact equality with package `bootstrap/principles.xml`; do not ask fmt to traverse outside the specs root. CORE-0 supplies the real local 1.0.14 binary for this floor. No version override or publication. Scope sample queries by address prefix, not a truncated all-project page.

**Tests and steps.**
1. Create the canonical manifest with the following bytes (no skill rows yet); add each manifest line unless that exact line is already there in that table. `git-practices` provides the four commit rules; a missing recommendation cannot block use.
```toml
[package]
name = "vibesdd"
group = "org.vibevm.world"
version = "1.0.14"
kind = "flow"
epoch = 1
format = "normal"
authors = ["Oleg Chirukhin"]
license = "UPL-1.0"
description = "Spec-driven changes, review and adoption"
keywords = ["sdd", "change"]

[compatibility]
min_vibe_version = "1.0.14"
requires_kinds = []

[requires.packages]
"flow:org.vibevm.world/git-practices" = "=1.0.13"

[recommends]
packages = ["org.vibevm.world/multi-user-planning@1.0.13"]

[boot_snippet]
source = "vibevm/vibespecs/boot/00-flow-vibesdd.xml"
category = "flow"
concepts = ["spec-driven development"]

[bootstrap]
default_process = "vibesdd"
files = [{ source = "bootstrap/principles.xml", target = "vibevm/vibespecs/principles.xml" }]

[[process]]
name = "vibesdd"
path = "vibevm/vibespecs/processes/vibesdd.toml"
```
2. Write, in order below, the entire starter and the boot snippet. The entire ASCII snippet including markup and LF must fit 500 **bytes**: this conservatively bounds text tokens even without a model tokenizer; do not use word count. The router names guidance, not a baseline comment.
```xml
<?xml version="1.0" encoding="UTF-8"?>
<spec xmlns="https://vibevm.org/spec/1">
  <title id="root">Principles</title>
</spec>
```
```xml
<spec xmlns="https://vibevm.org/spec/1"><p>Normative specs are baseline. Intent and acceptance precede ops. Pin ops; never fold stale. Review and replay are read-only. Coverage names expected address and state, no verdict.</p><p>Edit spec:// baseline only via vibe change and fold.</p><p>vibevm/vibespecs/flows/vibesdd/AUTHORING-GUIDE.xml; vibesdd-change vibesdd-build vibesdd-review-fold vibesdd-inspect vibesdd-adopt; change_review coverage_query process_status where_context.</p></spec>
```
3. Write this process file (table order is report order; no phantom work path):
```toml
schema = 1
name = "vibesdd"
[[artifact]]
id = "intent"
role = "intent"
[[artifact]]
id = "acceptance"
role = "acceptance"
[[artifact]]
id = "delta"
patterns = ["delta.toml"]
needs = ["intent", "acceptance"]
[[artifact]]
id = "work"
role = "work"
needs = ["intent", "acceptance"]
[[gate]]
id = "no-open-questions"
kind = "no-open-questions"
[[gate]]
id = "non-empty-artifact"
kind = "non-empty-artifact"
artifact = "acceptance"
[[gate]]
id = "pins-fresh"
kind = "pins-fresh"
```
4. In test-only `vibesdd_package/support.rs` factor `pub(super) fn init_package(reg: &std::path::Path) -> (tempfile::TempDir, vibe_test_support::UserScratch, std::path::PathBuf, std::process::Output)` for just the real offline init: return the owning tempdir, scratch user, consumer root and captured init output. Expose `pub(super) fn registry() -> std::path::PathBuf` for the canonical REG. Implement `pub(super) fn exercise_package() -> (tempfile::TempDir, vibe_test_support::UserScratch, std::path::PathBuf)` returning the owning tempdir, scratch user and consumer root after the first fold. Call init_package(&registry()) for setup. This smoke is shared; split scenario tests use init_package directly and never run from exercise_package. For integration targets importing only some helpers, scope `#[allow(dead_code)]` to the test support module import, not the crate. Use `Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks").canonicalize()` as read-only offline registry REG. `Manifest::read` both authored and installed manifests; parse actual TOML and assert package values, dependency strength/pins, process/bootstrap files from steps 1–3. Assert the real snippet is nonempty ASCII <=500 bytes. Under the tempdir run real `UserScratch::new().vibe()` commands with cwd tempdir for init, consumer thereafter. Require every normal command to succeed and parse each `--json` stdout as one value; print status/stdout/stderr on failure. Use the actual installed slot `vibevm/vibedeps/org.vibevm.world.vibesdd/1.0.14` only via `vibe_workspace::vibedeps::slot_abs_path` with the parsed group `org.vibevm.world`, name `vibesdd` and version `1.0.14` (do not construct a guessed slot path). Fixture argv, omitting `vibe` and substituting REG and ID (`chg-0123456789abcdef0123456789abcdef`):
```text
--offline init demo --group org.fixture --from-flow org.vibevm.world/vibesdd@1.0.14 --registry REG
check
--json spec fmt --check principles.xml
change new --title "First principle" --id ID
--json change op add --change ID --target spec://org.fixture/demo/principles#FIRST --parent spec://org.fixture/demo/principles --title First --kind req --key First --body "Return one receipt." --pin
--json change apply ID --plan-only
--json change apply ID
--json units --address-prefix spec://org.fixture/demo/principles#FIRST
--json requirements --address-prefix spec://org.fixture/demo/principles#FIRST
check
```
5. Assert starter bytes in registry, slot and consumer match step 2 before fmt; fmt `state=ok`, `canonical=true`, `written=false`, `comments=[]`. Write actual intent and acceptance to the created role files before the op: `# Intent\nReturn one receipt.\n`, `# Acceptance\nOne receipt is returned.\n`. Op base `absent`; plan `fresh`, `apply`, no baseline write; apply `applied`, files contains only starter path, both positive queries find FIRST. For projection run `--json skill list`, select only installed VibeSDD skills by package; for each run `--json skill install --agent claude --scope project --dry-run --skill NAME`, require a matching result and `unresolved_references=[]`; the initial zero-row case additionally exercises the installed recommendation's `steward-status` via this same command in the complete registry fixture. Never call a no-selection projection on an empty set. Do not require the recommendation in a consumer missing it.
6. In `vibesdd_core_install.rs`, import `#[path = "vibesdd_package/support.rs"] mod support;`, implement `starter_accepts_first_pin` calling `exercise_package`; record the four listed verifies edges. In PROP-091 promote only the VIBESDD-MANIFEST opening tag to `impl/done`. At this first promotion replace the non-fact sentence `Every fact in this document is specified and not yet implemented.` with `Each fact carries its own implementation status.` No normative body changes.

**Not in this entry.** No release, host installation, tracked projections, guides, new kernel features or skill declarations. Later entries exercise the same helper on the incrementally shipped package.

Entries that write `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibe.toml`, `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml` run one after another.
