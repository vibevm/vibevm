##subagent-quiet-clause

ROLE: Stage F0 Spec Reconciler — Batch 1 (`PROP-086`, `PROP-071`, `PROP-080`, `PROP-081`).

STRICT LOCKS:
1. Edit ONLY these 4 files under `/data/git/vibevm/vibevm/vibespecs/common/` (NEVER touch your older worktree, Rust code, or other PROPs):
   - `/data/git/vibevm/vibevm/vibespecs/common/PROP-086-native-sdd-foundation.xml`
   - `/data/git/vibevm/vibevm/vibespecs/common/PROP-071-change-bindings-and-closure.xml`
   - `/data/git/vibevm/vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`
   - `/data/git/vibevm/vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`
2. Do NOT run git write commands or cargo builds. Do NOT spawn subagents. Do NOT read `PROP-055`.

Read:
- `/data/git/vibevm/campaigns/vibesdd-2026-12/DESIGN.md` (especially §11.2 F0-reconciled contracts!)
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/DECISIONS.md`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/SYSTEM-SKEPTIC.md` (your assigned items below)
- The 4 PROP files listed above.

Apply ALL of these exact F0 reconciliations IN PLACE across your 4 files (preserving untouched `impl/done` facts verbatim):
- **F0-001 (`PROP-086#CHANGE-OP-ADD`):** Repeated `--label` flags emit ONE XML `label="..."` attribute containing space-separated tokens in order (valid XML 1.0, exact 0/1-label bytes).
- **F0-003 & F0-039 (`PROP-086#CHANGE-OP-CAS`, `#CHANGE-OP-PAYLOAD-AND-OPID`, `#CHANGE-OP-PIN`, `PROP-080#PIN-COMMAND`):** Specify shared per-change exclusive lock (`delta.lock`, `O_CREAT|O_EXCL`) used by BOTH `change op` and `change pin`; payload filename is `payload/<operation-id>.xml` (e.g. `payload/op-001.xml`, min 3 digits, no 999 cap, refuse pre-existing payload file); stage exclusively owned temp files, apply pin token edits in memory, publish one manifest atomically, clean only owned temp files on failure.
- **F0-008 (`PROP-080#FOLD-COMMAND`, `#FOLD-WRITE-NATIVE`):** Use the shared pure step-7 preflight on retained source bytes for documents that would be written; preserve earlier refusal precedence and `already-applied` non-refusal.
- **F0-018, F0-019, F0-035, F0-040 (`PROP-086#SPEC-NEW-*`, `#SPEC-FMT-*`):** `spec new` reuses `canonical_doc_path` for logical address collision + extension/format agreement + rejects `--id root`; both `spec new` and `spec fmt` enforce root-relative no-symlink containment (`spec fmt` restricted to editable sources); define deterministic `--json` report & multi-file preflight atomicity; `spec fmt` uses `xml_comment_spans` for exact `(file, line)` comment reporting and `observe_annotated_xml` for loss classification.
- **F0-021 & F0-023 (`PROP-081#LOWERED-MANIFEST`, `#DIAGNOSTIC-CODES-ARE-A-CLOSED-LIST`, `PROP-086#FOUNDATION-CODES`, `PROP-080#FOLD-WRITE-NATIVE`):** Update `LOWERED-MANIFEST` (`converter_recipe = "specdoc/5"`) and `DIAGNOSTIC-CODES-ARE-A-CLOSED-LIST` in place to include the 9 new closed codes from `DESIGN.md §8` (distinguishing codes from reader refusal kinds / report states); clarify `spec new` emits unchanged canonical XML vs `specdoc/5` converter identity.
- **F0-037 & F0-038 (`PROP-071#CHANGE-LOCAL-ORIGINS`, `#CHANGE-SCAFFOLD`):** State explicit `vibe >= 1.0.14` local-change reader floor & golden-corpus requirement, and spell `--from <origin-spec-address>` consistently.

Validate all 4 files with `python3` (`xml.etree.ElementTree.parse` + unique fact IDs). Finish with `worker_done` (at most 12 lines): exact facts updated per file and F0 IDs resolved.
Placement: this machine (local), the user named it.
