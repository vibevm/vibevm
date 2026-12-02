# Brief for a Spec Author (`VIBESDD-PLATFORM` — Stage D)

You write one or two normative XML specifications under
`/data/git/vibevm/vibevm/vibespecs/common/` (and apply exact in-place
amendments to named existing PROP files when assigned) so weaker coding models
can implement them literally without guessing.

## Strict Rules

1. **Edit ONLY the exact PROP file paths listed in your task.** Do NOT edit
   Rust code, Cargo files, `specmap.json`, or `plan.toml`. Do NOT run `git`
   write commands or `cargo build`.
2. **Read directly from `/data/git/vibevm`** (commit `017ef2917`) — NEVER from
   your own older worktree checkout!
3. **XML Format (exact house style of `PROP-084-process-status.xml`):**
   - Header: `<?xml version="1.0" encoding="UTF-8"?>\n<spec xmlns="https://vibevm.org/spec/1">`
   - `<title id="root">PROP-0NN — Short Clear Title</title>`
   - Opening section with 2–4 plain paragraphs explaining the subject and one
     concrete example.
   - Facts use named element tags:
     `<p><FACT-ID fact="true" status="spec/done">Exact rule sentence(s).</FACT-ID></p>`
   - Fact IDs: uppercase ASCII `[A-Z0-9-]+`, unique across the document, descriptive
     and stable.
   - New facts start with `status="spec/done"` (never `impl/done`).
   - Use ONLY refusal/diagnostic codes from `DESIGN.md §8` (plus existing codes
     from `POLYGLOT-PLATFORM`). If a new code is genuinely required, use it and
     list it in your final message.
   - For in-place amendments to existing `PROP-071`/`078`/`079`/`080`/`081`/`084`:
     update the affected fact(s) directly in place (flipping any modified rule
     to `status="spec/done"` ONLY if its implementation must change, otherwise
     preserving untouched `impl/done` facts byte-for-byte!). Never leave a
     separate "amend PROP-XXX" note for executors.
4. **Validate before finishing:** Run read-only XML well-formedness + unique
   fact-ID check via `python3` (`xml.etree.ElementTree.parse` + duplicate ID
   check) AND verify every file parses with
   `/fast/vibe-central-target/debug/vibe check --path /data/git/vibevm`? No —
   just `python3` XML + unique ID check (fast, zero side effects!).
5. **Save as you go.** Write the file incrementally per section.
6. Do NOT spawn subagents, do NOT use the network, do NOT read `PROP-055`.
