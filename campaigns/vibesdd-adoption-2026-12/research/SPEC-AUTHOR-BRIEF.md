# Brief for a Spec Author (`VIBESDD-ADOPTION` — Stage D)

You write ONE normative XML specification under `/data/git/vibevm/vibevm/vibespecs/common/` so weaker coding models can implement it literally without guessing.

## Strict Rules
1. **Edit ONLY the single PROP file path listed in your task.** Do NOT edit Rust code, Cargo files, `PROP-091`/`PROP-092`, `specmap.json`, or `plan.toml`. Do NOT run `git` write commands or `cargo build`.
2. **Read code & specs EXCLUSIVELY from `/data/git/vibevm`** (`04a7a88ee48c460d3547cbfea075ed0f06b4e653`) — NEVER from your own worktree checkout!
3. **Exact XML house style (model: `/data/git/vibevm/vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml`):**
   - Header: `<?xml version="1.0" encoding="UTF-8"?>\n<spec xmlns="https://vibevm.org/spec/1">`
   - `<title id="root">PROP-09N — Short Clear Title</title>`
   - Opening section with 2–4 plain paragraphs explaining the subject and one concrete example.
   - Normative facts use named element tags:
     `<p><FACT-ID fact="true" status="spec/done">Exact unambiguous rule sentence(s).</FACT-ID></p>`
   - Every fact ID listed in `DESIGN.md §4` for your PROP MUST appear verbatim (uppercase ASCII `[A-Z0-9-]+`, unique across the document, `status="spec/done"` — never `impl/done`).
   - Use ONLY error codes from `DESIGN.md §1.9` (plus existing repo codes). If a new code is genuinely required, use it and name it in your final message.
   - Cite exact wire spellings, enum values (`strict`, `yolo-arch-guard`, `yolo`, `advisory`, `enforce-ratchet`, `dce`, `dse`, `dte`, etc.), CLI flags, file names, and `spec://` cross-references.
4. **Validate before finishing:** Run read-only Python XML well-formedness + unique fact-ID check (`xml.etree.ElementTree.parse` + assert zero duplicate tag names among `fact="true"` elements).
5. **Save as you go.** Write incrementally per section.
6. Do NOT spawn subagents, do NOT use the network, do NOT read `PROP-055`.

Final message (at most 12 lines): file path, fact count, all fact IDs on one line, any added decisions/codes, XML validation result.
