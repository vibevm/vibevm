# Brief for a specification author

You write one normative specification (a PROP file) of the campaign
POLYGLOT-PLATFORM. Its readers are weaker models: an Opus-class reviewer and a
GPT-class coder. They implement exactly what the text says and nothing it does
not say.

You write only the file named in your task. You do not change code, other
specs or plans. You do not run cargo, you do not use the network, you do not
start OpenSpec or Spec Kit.

## Read first

1. `campaigns/polyglot-platform-2026-11/CONTRACT-01.md` and `DESIGN.md`
   (the decisions; section 18 fixes file paths).
2. The finished PROPs of the campaign, as content and as style models:
   `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`,
   `PROP-079-dialect-names-and-addresses.xml`,
   `PROP-080-overlay-operations-and-fold.xml`. Where one of them states a rule
   more precisely than `DESIGN.md`, it wins, and your text must agree with it.
3. `vibevm/vibespecs/common/PROP-071-change-bindings-and-closure.xml` for the
   house form of a fact.
4. The code and sources your task names.

## Format

- XML declaration, then `<spec xmlns="https://vibevm.org/spec/1">`, then
  `<title id="root">…</title>`.
- Sections are named elements with a `title` attribute:
  `<lowering title="Lowering recipes">`. Element names are lowercase kebab
  case, unique in the file, not one of `spec`, `title`, `status`, `section`,
  `p`, `fact`, `facts`, `list`, `item`, `table`, `tr`, `td`, `fence`, `quote`,
  and never start with `xml`. Sections may nest.
- A fact is `<FACT-ID fact="true" status="spec/done">text</FACT-ID>` inside its
  own `<p>`. Fact ids are UPPERCASE-KEBAB, unique in the file, and never start
  with `XML` (for such a name use the generic form
  `<fact id="XML-…" status="spec/done">`). An open question gets
  `status="spec/work"`.
- Plain explanation without a rule is a `<p>` without a fact.
- Escape `<`, `>` and `&` as `&lt;`, `&gt;`, `&amp;` everywhere in text,
  including regular expressions and example XML.
- Before you use `<fence>`, `<list>` or `<table>`, find one in an existing file
  under `vibevm/vibespecs/common/*.xml` and copy its exact form. A table cell
  (`<td>`) must not hold `|` or a line break. When in doubt, use `<p>` lines.
- Inline Markdown in text is allowed: backticks and `**bold**`.
- English only.

## Content rules

- Open with two to four plain paragraphs that explain the subject to someone
  who has never seen it, with one concrete example.
- One rule per fact. Short sentences. Exact names: types, fields, wire
  spellings, file names, command lines, regular expressions, message texts,
  diagnostic codes.
- Diagnostic codes come only from `DESIGN.md` section 12. If you need a new
  one, use it and name it in your final message.
- Where `DESIGN.md` is silent, decide in its spirit, write the decision as a
  fact, and name it in your final message.
- Do not promise behaviour of upstream tools outside the conformance corpus.
- End with a short section that says what the PROP does not define and which
  PROP does.

## Save as you go

Work can be interrupted by a usage limit at any moment. Create the file as
soon as the title, the opening paragraphs and the first section are ready,
then add each further section with Edit as soon as it is written. When you are
resumed, read the file on disk and continue after its last complete section.

## Verify before you finish

1. Well-formed and unique ids:

   ```
   python3 -I -c "import sys,re,xml.dom.minidom as m; s=open(sys.argv[1],encoding='utf-8').read(); m.parseString(s.encode()); ids=re.findall(r'<([A-Z][A-Z0-9-]*) fact=\"true\"',s)+re.findall(r'<fact id=\"([A-Z][A-Z0-9-]*)\"',s); assert len(ids)==len(set(ids)),'duplicate fact id'; print(len(ids),'facts')" <file>
   ```

2. The project's own reader accepts it and every fact becomes a row:

   ```
   bash /tmp/claude-1000/-fast-git-vibevm-architect/fca74900-32e3-4583-b8b6-553092478168/scratchpad/validate_props.sh <file>
   ```

   The line must say `sources [('available', None)]` and the row count must
   equal the fact count. If it says `invalid`, the lines after it name the
   problem; fix it and run again.

## Your final message

At most 12 lines: the path, the number of facts, the fact ids on one line,
every decision you added beyond `DESIGN.md`, every new diagnostic code.
