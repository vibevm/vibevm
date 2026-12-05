# Import an authored norm

Begin with `vibe workflow diagnose`. Preview only. Do not allocate a session, enroll the root, create a change or edit a baseline to get a diagnosis.

Read the proposed mapping alongside the original text. For each row show its source revision, path, locator, origin space and hash; name the native target, omitted material, collisions and divergences. In OpenSpec, distinguish the current baseline from proposed deltas, tasks and archived history. In Spec Kit, separate authored specifications from plans, tasks and observations. A historical delta or a checked task is not a second live requirement. If two terms appear to name the same behavior, ask for an input on which the alternatives differ and have the domain owner select the intended result. Route a claim about what *happened* to adoption. No disposition means `no norm yet`: do not allocate a session or change the baseline.

## Start the selected import

Use an already installed consumer with the qualified `org.vibevm.world/vibesdd` requirement and selected `vibesdd` process. At the selected Git OID, `vibe.toml`, `vibe.lock` and a separate canonical consumer-owned destination XML must match their working bytes. Never target `<package>/bootstrap/principles.xml` or the consumer principles. Commit the selected source and the domain-relative `<domain>/observations/import.json` mapping at that same revision. If prerequisites are missing, report them; do not set a process or start bridge.

Re-run diagnosis. Select a `proposed` candidate from that domain's import preview, not a row with an unresolved collision. Have the trusted domain owner sign the compact JSON array `["vibe-workflow-selection-v1", project_binding, "import", domain, target, locator, origin_space, preview_sha256, subject_revision, answer, rationale]` from that preview; the import answer is the selected target address. Save the request as project-relative JSON: set `schema` to `1`, `action` to `promote`, and use the signed `domain` and `target`. Under `selection`, include `locator`, `origin_space`, `preview_sha256`, `subject_revision`, `answer`, `rationale`, `signer_id` and `signature_hex`. With no signed request, stop. Substitute a creation key and the signed request path below; the two-argument launcher cannot carry this selection.

```
vibe --json workflow start --track import --storage private --creation-key KEY --request FILE
```

Follow the returned session's prompts. Record intent and acceptance, stage the issued pinned operation and exact typed payload in the change, and review against the selected OID. Check the effect's selection hash against the retained request bytes, its candidate hash against the selected source, and its before/after hashes against the intended destination. Selection is not fold approval. After approval, recheck the revision and content, run review/check against the merge target and inspect the plan-only diff before fold. A changed source, mapping, request or target invalidates the approval: stop with the baseline intact, obtain a fresh preview and owner selection, and review the new candidate. Preserve source, history and both sets of principles.

Use the [fact classification](classification.md) for each proposed operation.
