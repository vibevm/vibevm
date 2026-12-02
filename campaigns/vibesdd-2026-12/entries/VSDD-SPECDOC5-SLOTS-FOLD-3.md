# VSDD-SPECDOC5-SLOTS-FOLD-3

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** A native fold applies an XML payload to a canonical Markdown baseline and verifies or restores its bytes using the planned unit digest.

**Write.** `crates/vibe-requirements/src/change/fold_apply_cases.rs`, `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib specdoc5_fold_markdown_baseline`

**Depends on.** `VSDD-SPECDOC5-GRAMMAR-5`, `VSDD-REVIEW-STEP7-PREVIEW`

**Read first.**
- `crates/vibe-requirements/src/change/fold/preflight.rs`: shared pure step-7 preflight and same-form IR-equality check delivered by `VSDD-REVIEW-STEP7-PREVIEW-1` (read-only here; verify with `grep` before testing).
- `crates/vibe-requirements/src/change/fold/apply.rs`: `apply_fold` consuming prepared `FileWrite`s from preflight.
- `crates/vibe-requirements/src/change/fold_apply_cases.rs`: `a_document_that_is_not_byte_stable_is_refused` and `drift_and_post_verify_mismatch_leave_the_files_as_they_were`.
- `crates/vibe-requirements/src/change/documents_cases.rs`: project and load helpers.
- `crates/vibe-requirements/src/change/fold/write.rs`: `write_in_order`, `first_mismatch`, `restore`.
- `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`: `FOLD-MARKDOWN-BASELINES`.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-090#FOLD-MARKDOWN-BASELINES`. Status: `PROP-090#FOLD-MARKDOWN-BASELINES` become impl/done in this entry.

**Decisions already made.**
- `VSDD-REVIEW-STEP7-PREVIEW-1` owns the shared same-form emit + re-parse IR-equality preflight in `fold/preflight.rs` and the divergent-Markdown regression in `a_document_that_is_not_byte_stable_is_refused`. This entry consumes that preflight unchanged and proves end-to-end representable `specdoc/5` Markdown folding, noncanonical `fold-would-reformat` refusal, and `post-verify-mismatch` byte restoration.
- Budget ~80 changed lines. Baseline wc -l, in Write order: 147, 66. Keep Rust src files below 600 lines; mark tests with `#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-090#FOLD-MARKDOWN-BASELINES")]`. No production unwrap/expect in gated crates. `cargo fmt`; `clippy -D warnings`; `specmap.json` regeneration is lead-only.

**Tests and steps.**
1. Confirm `crates/vibe-requirements/src/change/fold/preflight.rs` exists and performs same-form emit + re-parse IR equality (`VSDD-REVIEW-STEP7-PREVIEW-1`); stop if absent. Do not edit `preflight.rs` or `apply.rs`.
2. Add `specdoc5_fold_markdown_baseline` to `crates/vibe-requirements/src/change/fold_apply_cases.rs` (preserving existing tests untouched). Reuse the delta/`LOGIN#LOCKOUT` XML payload and baseline setup, replacing the kinded payload section with this exact fragment (under the existing spec root):
```xml
<LOCKOUT title="Lockout" kind="req" key="Lockout" label="a:b c:d"><relates verb="references" ref="spec://org.fixture/alpha/common/LOGIN#LOCKOUT"/><p>The system SHALL lock an account after 3 failures.</p></LOCKOUT>
```
On a canonical Markdown baseline call `apply`: assert `Applied`, only `LOGIN.md` changed, unchanged XML payload, exact Markdown equals `to_markdown` of the expected XML twin with `Login` title; planned, read-back, and XML unit digests equal. Repeat with the original baseline plus a redundant blank line: `plan` and `apply` both report `fold-would-reformat` and no publication. In a third fresh project inject a wrong touched digest as in `drift_and_post_verify_mismatch_leave_the_files_as_they_were`; expect `Restored` / `post-verify-mismatch` and exact original Markdown bytes.
3. Change only the named fact opening tag from `status="spec/done"` to `status="impl/done"`: `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`: `FOLD-MARKDOWN-BASELINES`.

**Not in this entry.** Modifying `fold/preflight.rs` or `fold/apply.rs`, changing dialect patch backends, moving units between documents, or modifying base pins.

Entries that write `crates/vibe-requirements/src/change/fold_apply_cases.rs`, `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml` run one after another.
