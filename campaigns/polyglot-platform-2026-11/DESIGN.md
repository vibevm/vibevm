# POLYGLOT-PLATFORM: design decisions

Planned at commit `3bf4a7285` (2026-11-29). This file holds every decision the
planner already made. A helper who writes entries, and a reviewer who checks a
result, read it together with `PROP-078` to `PROP-085` under
`vibevm/vibespecs/common/`. Executors never read it: each entry repeats the
sentences it needs.

Line numbers are hints from the planning commit. Find a place by the quoted
name.

## 1. The picture

```
 files a team edits                        what vibe derives                 who reads it
 -------------------                       -----------------                 ------------
 openspec/specs/session/spec.md  --+
 specs/007-remember-me/spec.md   --+--> lowering recipe (kernel code,   --> lowered documents: ordinary vibe XML
 vibevm/vibespecs/**/*.xml (native) |   one per dialect edition)            with kinded sections, ordinary
                                    |                                       spec:// addresses
                                    |                                         |
                                    +--> change model: operations with        +--> vibe requirements, vibe units,
                                         pinned bases                         |    code edges, adoption, boot lane
                                           |                                  |
                                           v                                  v
                                         fold: check pins and invariants,   unchanged existing readers
                                         then write; for a dialect file
                                         the write is a text patch
```

Three sentences carry the whole design.

1. A dialect file is read by a **lowering recipe** into the same document model
   native specs use. The result is a **lowered document**. Its units have
   ordinary addresses.
2. A change is a list of **operations** on addressed units. Each operation
   remembers the digest of the unit its author saw (the **base pin**).
3. **Fold** applies a change only when every pin still matches and every
   invariant holds.

## 2. Vocabulary

Use these words with exactly these meanings, in code, specs and entries.

| Word | Meaning |
|---|---|
| dialect | A way of writing specs that is not the native Vibe form. This campaign has two: `openspec` and `speckit`. The native form is called `native`. |
| edition | A frozen grammar version of a dialect, for example `openspec` edition `2.2`. Written `openspec/2.2`. |
| lowering recipe | Kernel code that reads the files of one dialect edition and produces lowered documents and, for change directories, a change model. Named `<dialect>/<edition>` plus a revision: `openspec/2.2#1`. |
| lowered document | A `SpecDoc` (the pivot of `crates/vibe-specdoc`) produced by a recipe. Serialised as native dialect XML. |
| mount | The directory name under the specs root where lowered documents of one declared source appear: `vibevm/vibespecs/<mount>/`. Also the first segment of their document path. |
| lowered tree | `vibevm/vibespecs/<mount>/` with its lowered documents and the manifest `LOWERED.toml`. |
| mirror | A lowered tree written to disk. In a dependency slot it is produced at materialisation. In the host project it is produced by `vibe install` and `vibe reinstall`. |
| unit | A section with an id. Facts (`@fact:ID`) stay what they are today and are not units in this sense. |
| kind | An optional attribute of a unit. New values: `req`, `scenario`, `principle`. Existing engine values stay: `prop`, `design`, `guide`. |
| key | The name a dialect gives a unit, kept verbatim: `Idle timeout`, `FR-001`. |
| label | A dialect-qualified description of a unit: `speckit:user-story`. Never interpreted by the kernel. |
| space | Where a unit lives: `baseline` (in force), `change` (proposed or feature material) or `closed` (archived). |
| operation | One step of a change: `add`, `replace`, `retext`, `remove`, `rename`, `move`. |
| base pin | The unit digest an operation's author saw, or the word `absent`. |
| freshness | `fresh`, `stale` or `unknown`, for one operation or for a whole change. |
| fold | Applying the operations of a change to the baseline. |
| closure | The derived record written after a fold. |
| tombstone | A unit whose status state is `void` and whose status `ref` names its heir. |

Words not to use for data inside entries: `blocked`, `deferred`, `accepted`.

## 3. Model decisions

### M-1. Three new kinds

`kind` gains three values with kernel meaning.

| Kind | Meaning | Rules the kernel enforces |
|---|---|---|
| `req` | A normative statement. | May own `scenario` children. Listed by `vibe requirements`. |
| `scenario` | An acceptance example. | Its parent unit must have kind `req`. Has no kinded children. |
| `principle` | A governing rule of a project or package. | Is not a child of a `req`. Listed by `vibe requirements`. |

Questions and tasks are not unit kinds. A question is an entry of a change
(`vibe change ask`, planned in ADVANCED-ARCHITECTURE). A task is an item of a
work document (`change-work` format).

A user story of Spec Kit and a requirement of OpenSpec are both `req`. The
difference is a label.

### M-2. Where kind, key and label are stored

`vibe_specdoc::Section` (`crates/vibe-specdoc/src/doc.rs`) gains three fields:

```rust
pub kind: Option<UnitKind>,   // enum UnitKind { Req, Scenario, Principle, Prop, Design, Guide }
pub key: Option<String>,
pub label: Option<String>,
```

XML form: attributes `kind`, `key`, `label` on a section element, in both
section forms (`<section id=".." title="..">` and the named form
`<Some-Id title="..">`). Attribute order when written: `id` (generic form
only), `title`, `kind`, `key`, `label`, then `when`.

```xml
<section id="Idle_timeout" title="Idle timeout" kind="req" key="Idle timeout">
  <p>The system SHALL end a session after 15 minutes without activity.</p>
  <section id="Idle_timeout-s-Active_session_is_kept" title="Active session is kept"
           kind="scenario" key="Active session is kept">
    <p>WHEN a request arrives within 15 minutes THEN the session stays open.</p>
  </section>
</section>
```

- `kind` values on the wire: `req`, `scenario`, `principle`, `prop`, `design`,
  `guide`. Any other value is a reader error.
- `label` grammar: `[a-z][a-z0-9-]*:[a-z][a-z0-9-]*`.
- `key` is any non-empty text without control characters.
- A document without these attributes reads and writes exactly as today.
  `CONVERTER_RECIPE` stays `specdoc/4`.

Markdown form is **not** part of this campaign. `to_markdown` keeps its
signature and stays infallible, because scanners and the compiler read XML
through it; it drops the three attributes and the relations. A new helper
`vibe_specdoc::has_model_attributes(doc: &SpecDoc) -> bool` tells whether a
document carries any of them. Conversion of such a document to Markdown
reports `Conversion::IrDivergent` with a detail that starts with
`unsupported-target-format:`. Materialisation with `spec_format = "markdown"`
of a package that declares a dialect source refuses with the same code. Rows
and units of kinded sections are read from XML with `from_xml` directly, never
through the Markdown projection. `PROP-078` holds the exact wording.

The vendored specmap engine has its own closed XML reader
(`.../core-ai-native-specmap/src/xmlspec/doc.rs`, `only_attrs`). It must accept
and ignore `kind`, `key`, `label` on sections and the `relates` element (M-3).
Without that the engine drops every lowered document with an `xml-dialect`
warning. This is one entry in the engine crate.

### M-3. Relations between units

A section may hold relation elements directly after its optional `<status>`:

```xml
<relates verb="refines" ref="spec://org.acme/session-policy/openspec/session#Idle_timeout"/>
```

`Section` gains `pub relations: Vec<Relation>` with
`Relation { verb: RelationVerb, target: String }` and
`enum RelationVerb { References, Refines, Supersedes, Serves }` (wire:
`references`, `refines`, `supersedes`, `serves`). The first three names come
from `PROP-032#EDGE-SPEC-SPEC-VERB-S`. `target` must parse as a `SpecAddress`
with an anchor.

### M-4. Requirement rows

`vibe_facts::authored_facts` (`crates/vibe-facts/src/report.rs`) emits a row for
every section whose kind is `req` or `principle` and whose id is present, in
addition to today's fact rows. Address: `<prefix><section id>`. Status: the
section's `<status>` if any; otherwise the row is `Unmarked`. The shape of
`requirements-report` does not change.

### M-5. The units report

A new read-only query lists kinded units.

- Command: `vibe units [--address-prefix <spec://prefix>] [--kind <kind>]
  [--space <space>] [--key <text>] [--limit <N>] [--json] [--path <project>]`.
  Default limit 100, maximum 256, as for `vibe requirements`.
- MCP tool: `units_query` with the same parameters.
- Document: a Rust-owned serde document with `protocol = "vibe-units-report/1"`.
  It is not registered in `formats/REGISTRY.toml` and has no JTD schema.

```json
{
  "protocol": "vibe-units-report/1",
  "observation": { "observation_id": "...", "observed_at": "...", "source_digest": "..." },
  "query": { "address_prefix": null, "kind": "req", "space": null, "key": null, "limit": 100 },
  "units": [
    {
      "address": "spec://org.acme/auth/openspec/session#Idle_timeout",
      "kind": "req",
      "key": "Idle timeout",
      "label": null,
      "parent": null,
      "space": "baseline",
      "digest": "sha256:...",
      "source": { "kind": "host", "package": "org.acme/auth" },
      "origin": { "dialect": "openspec", "edition": "2.2",
                  "file": "openspec/specs/session/spec.md", "start_line": 8, "end_line": 17 },
      "relations": [ { "verb": "refines", "target": "spec://...", "state": "resolved" } ]
    }
  ],
  "diagnostics": [],
  "truncated": false
}
```

`origin` is `null` for a native unit. Relation `state` is one of `resolved`,
`missing`, `void`. For `void` the entry also carries `heir`.

### M-6. Unit digest

`vibe_specdoc::unit_digest(section: &Section) -> String` returns `sha256:` plus
lowercase hex of SHA-256 over these bytes: the ASCII text
`vibe-unit-digest-v1`, one NUL byte, then the XML the writer emits for that
section alone at depth 0 (the section with all its children, LF line endings).
The digest of a section changes when its text, its attributes or any child
changes.

### M-7. Check rules for units

A new `vibe check` cell `unit_model` (wire name `unit_model`) reports as errors:
a `scenario` whose parent is not a `req`; a kinded child under a `scenario`; a
`principle` under a `req`; two sibling units with the same `key`; a relation
whose `ref` does not parse.

## 4. Names and addresses

### N-1. Title codec v1

A dialect key that is not already a valid id is turned into one by a
reversible codec. Owner: `vibe_specdoc::names`.

```rust
pub fn encode_title(key: &str) -> Result<String, NameError>;
pub fn decode_title(id: &str) -> Result<String, NameError>;
```

Encoding, character by character over the UTF-8 text of `key` (the key is
non-empty and has no leading or trailing whitespace):

1. **First character.** If it is an ASCII letter other than lowercase `x`, it
   is written as is. Otherwise its first UTF-8 byte is written as `x` plus two
   lowercase hex digits, and each further byte of that character as `-` plus
   two lowercase hex digits.
2. **Every later character.** An ASCII letter or digit is written as is. A
   space (U+0020) is written as `_`. Any other character is written byte by
   byte, each byte as `-` plus two lowercase hex digits.

Decoding is the exact inverse. It refuses: an empty id; a first character that
is neither an ASCII letter nor a valid `xHH` escape; a `-` not followed by two
lowercase hex digits; bytes that are not valid UTF-8; an id that is not what
`encode_title` produces for the decoded text.

The output always matches the anchor grammar `[A-Za-z][A-Za-z0-9_-]*`, never
contains `--` and never contains `.`.

Test vectors (both directions):

| Key | Id |
|---|---|
| `Idle timeout` | `Idle_timeout` |
| `Two-factor auth` | `Two-2dfactor_auth` |
| `API: rate limits` | `API-3a_rate_limits` |
| `2FA enrollment` | `x32FA_enrollment` |
| `xml export` | `x78ml_export` |
| `XML export` | `XML_export` |
| `C#` | `C-23` |
| `a_b` | `a-5fb` |
| `A  B` (two spaces) | `A__B` |
| `x` | `x78` |
| `Rate limit (per user)` | `Rate_limit_-28per_user-29` |
| `FR-001` | `FR-2d001` |
| `naïve café` | `na-c3-afve_caf-c3-a9` |
| `100% uptime` | `x3100-25_uptime` |
| `é` | `xc3-a9` |
| `Тайм-аут сессии` | `xd0-a2-d0-b0-d0-b9-d0-bc-2d-d0-b0-d1-83-d1-82_-d1-81-d0-b5-d1-81-d1-81-d0-b8-d0-b8` |

Ids `decode_title` must refuse: `Idle-timeout`, `x7`, `-2dabc`, `Idle-2Dx`,
`9abc`, `a-zz`, `xzz`, the empty string.

### N-2. Two identity policies

Each edition states, per unit kind, which policy gives the id.

| Policy | Id | Used by |
|---|---|---|
| `title` | `encode_title(key)` | OpenSpec requirements and scenarios |
| `identity` | the key itself, which must match `[A-Za-z][A-Za-z0-9_-]*` | Spec Kit ids such as `FR-001`, native units |

### N-3. Ids of child units

Ids are unique in a whole document (`xml_in_ids.rs`, `check_ids`). A child unit
under the `title` policy therefore gets the id

```
<parent id>-s-<encode_title(child key)>
```

`-s-` cannot appear inside an encoded title, because `s` is not a hex digit.
Example: `Idle_timeout-s-Active_session_is_kept`.

### N-4. Document paths

A lowered document lives at `vibevm/vibespecs/<mount>/<document path>.xml`. Its
address is `spec://<group>/<name>/<mount>/<document path>#<id>`. The edition
defines the document path of each file (sections 7 and 8).

A mount name matches `[a-z][a-z0-9-]*`. It must not be `boot`, `changes`,
`common`, `modules`, `flows`, `skills` or `examples`, and the directory must
either be absent or contain `LOWERED.toml`.

### N-5. Renames and removals leave tombstones

A unit that was renamed or removed appears in the lowered document as a
tombstone: a section with the old id, the old key, no kind, and

```xml
<status stage="spec" state="void" ref="spec://.../openspec/session#New_name"/>
```

For a removal the status `comment` holds the reason; the `ref` names the heir
when the removal names one and is absent otherwise. A relation or a code edge
that targets a tombstone is reported with state `void` and, when `ref` is
present, the heir. `PROP-079` holds the remaining tombstone rules (chains,
placement, children).

## 5. Dialects and lowering

### L-1. Declaring a dialect source

A source row (`crates/vibe-core/src/manifest/source_descriptor/mod.rs`) gains a
fourth interpretation and three fields.

```toml
[[project.sources]]            # in a package: [[package.sources]]
directory = "openspec"
media = "text/markdown"
interpretation = "dialect"
role = "spec"
loading = "scan"
dialect = "openspec"
edition = "2.2"
mount = "openspec"
```

- `SourceInterpretation` gains the variant `Dialect` (wire `dialect`).
- `dialect`, `edition`, `mount` are required when the interpretation is
  `dialect` and refused otherwise.
- The admitted pair is `(Dialect, Spec)` with media `text/markdown`. The
  selector is a `directory`.
- Two rows of one manifest must not name the same mount.
- vibe never guesses a dialect from directory names. Without a row nothing is
  lowered.
- A dialect row does not classify files. It does not count for the opt-in into
  explicit classification (`PROP-072#SOURCE-PACKAGE-OPT-IN`), and
  `select_source_rows` ignores it, so native sources keep the reader they had.
- A dialect row may name the manifest's own root with `directory = "."`; no
  other row may. A recipe reads only the paths its edition names inside the
  directory, and the walk never enters `vibevm/`, `.vibe/`, `.git/`, `target/`
  or `node_modules/`. Files the edition does not read get no diagnostic.

### L-2. Recipes live in the kernel

New crate `crates/vibe-dialect`. It depends on `vibe-specdoc` and `vibe-core`
and has no I/O of its own: it receives bytes and returns values.

```rust
pub trait LoweringRecipe {
    fn id(&self) -> RecipeId;                       // dialect, edition, revision
    fn lower(&self, input: &SourceTree) -> Lowered; // never panics, never returns Err
}
pub struct SourceTree { pub files: Vec<SourceFile> }          // paths relative to the declared directory
pub struct SourceFile { pub path: String, pub bytes: Vec<u8> }
pub struct Lowered {
    pub documents: Vec<LoweredDocument>,
    pub changes: Vec<LoweredChange>,
    pub diagnostics: Vec<Diagnostic>,
}
pub struct LoweredDocument {
    pub path: String,            // document path below the mount, without extension
    pub space: Space,
    pub change: Option<String>,  // change name when space is Change or Closed
    pub source: String,          // source file path
    pub doc: vibe_specdoc::SpecDoc,
    pub units: Vec<UnitOrigin>,  // id, start_line, end_line (1-based, inclusive) in the source file
}
pub fn recipe(dialect: &str, edition: &str) -> Option<&'static dyn LoweringRecipe>;
pub fn recipes() -> Vec<RecipeId>;
```

The registry is a fixed list in the crate. There is no dynamic loading. The
crate is added to `gated` in `conform.toml`.

### L-3. An edition never changes the addresses it produces

`RecipeId` is `<dialect>/<edition>#<revision>`. A new revision may fix
diagnostics or text handling. It must produce the same set of unit ids for the
same input as the previous revision. A change that alters ids is a new
edition.

### L-4. The lowered tree and its manifest

```
vibevm/vibespecs/<mount>/
    LOWERED.toml
    <document path>.xml
```

`LOWERED.toml` (registered format `lowered-manifest`, epoch 1, `schema =
"none"`, `unknown_fields = "deny"`):

```toml
schema = 1
recipe = "openspec/2.2#1"
source_directory = "openspec"

[[document]]
path = "session"
space = "baseline"
source = "specs/session/spec.md"
source_sha256 = "sha256:..."
output_sha256 = "sha256:..."

[[document.unit]]
id = "Idle_timeout"
start_line = 8
end_line = 17
```

Documents are sorted by `path`. Units keep document order. A tombstone unit
has no `[[document.unit]]` row.

### L-5. Dependencies: lowering at materialisation

Owner: `crates/vibe-workspace/src/vibedeps/derived/declared.rs` (the declared
source walk). For a row with interpretation `dialect` the walk collects the
files under the row's directory, calls the recipe, and writes the lowered tree
into the slot. Each lowered document and `LOWERED.toml` is a slot record row
with `disposition = "converted"`; the row's `source` is the source file for a
document and the declared directory for `LOWERED.toml`. The dialect's own
files are slot rows with `disposition = "copied"`.

`PROP-081` (SLOT-LOWERING, SLOT-RECORD-ROWS, SLOT-CURRENCY) is authoritative for
the exact slot record rows and the currency test; in a mixed record the
dialect's own files carry neither `source` nor `disposition`.

`format_is_current` (`vibedeps/derived.rs`) also returns false when a slot of a
package with a dialect row has no `LOWERED.toml`, or its `recipe` differs from
the kernel's current recipe id for that dialect and edition.

A lowered tree found inside the package source is never trusted. The slot's
tree is always derived by the consumer. When the carried `LOWERED.toml` names
the same recipe id and any carried document differs from the derived one,
materialisation refuses with code `carried-mirror-mismatch`.

An unknown dialect or edition refuses with code `unsupported-edition`.

### L-6. The host project: queries read sources, the mirror is for files

For a `[[project.sources]]` row with interpretation `dialect`:

- Every query (`vibe requirements`, `vibe units`, `vibe change …`) lowers the
  source files in memory. It never reads the mirror. Answers are always
  current.
- `vibe install` and `vibe reinstall` write the mirror
  `vibevm/vibespecs/<mount>/` before boot artifacts are regenerated. The
  mirror exists for readers that only read files: the specmap engine and
  agents.
- `vibe check` gains the cell `lowered_mirror` (wire name `lowered_mirror`). It
  lowers in memory and compares with the files. A missing or different mirror
  is a Warning: "stale lowered mirror `<mount>`; run `vibe reinstall`".
- The mirror is tracked in git by default.

### L-7. Diagnostics

One envelope for everything a recipe, a check or a fold reports:

```rust
pub struct Diagnostic {
    pub severity: Severity,          // Error, Warning, Info
    pub code: &'static str,          // kebab-case, from the list in section 12
    pub message: String,
    pub file: Option<String>,        // source file, relative to the project
    pub start_line: Option<u32>,
    pub end_line: Option<u32>,
    pub address: Option<String>,
    pub fix: Option<String>,
}
```

### L-8. Nothing is dropped silently

Text a recipe does not understand stays in the lowered document as ordinary
blocks of the nearest enclosing unit, and the recipe adds a diagnostic with
code `unsupported-construct` and the source lines. A recipe never invents a
unit to hold such text and never guesses a kind.

### L-9. Lowering block content

`PROP-081` (BLOCK-LOWERING, BLOCK-MAPPING) is authoritative for the exact
signature of `lower_blocks` (it takes the source file and first line too).

A unit's body in a dialect file is ordinary CommonMark. The shared helper
`vibe_dialect::blocks::lower_blocks(markdown: &str) -> Vec<BlockNode>` maps it
to pivot blocks with `pulldown-cmark`: paragraphs, lists, tables, fenced code
and block quotes map to `Paragraph`, `List`, `Table`, `Fence`, `Quote`. Inline
text is kept as literal Markdown. Any other block (raw HTML, a heading deeper
than the unit grammar expects) is carried as a `Fence` with info string `text`
holding the source lines verbatim, plus a diagnostic `opaque-block`. A
paragraph that begins with `@fact:`, `@status:`, `@requires:` or `##` followed
by a letter is carried the same way, so that no reader can mint a fact from
it.

## 6. Changes: operations, pins, fold

### C-1. The change model

One fold for every change, whatever its storage. In code there are two storage
types, the native `ChangeModel` (with its `change.toml` manifest and `delta.toml`)
and the `DialectChange` a recipe produces (with dialect, edition and mount); the
fold reads both through one borrowed view and has a single implementation
(entries POLY-OVERLAY-MODEL-1, POLY-LINK-CHANGES-1, POLY-WRITEBACK-APPLY-1). The
fields below are what that view exposes.

```rust
pub struct ChangeModel {
    pub id: String,                     // chg-… id, or the dialect's change name
    pub operations: Vec<Operation>,
    pub payload: Vec<PayloadUnit>,      // op id -> the unit (a Section) an add/replace/retext brings
    pub diagnostics: Vec<Diagnostic>,
}
pub struct Operation {
    pub id: String,                     // unique in the change
    pub class: OperationClass,          // Add, Replace, Retext, Remove, Rename, Move
    pub target: String,                 // spec:// address of the unit; for Add, the address the new unit will have
    pub parent: Option<String>,         // Add and Move: address of the parent unit or of the document
    pub base: BasePin,                  // Digest(String) | Absent | Unpinned
    pub to_key: Option<String>,         // Rename
    pub reason: Option<String>,         // Remove
    pub heir: Option<String>,           // Remove
}
```

Storage forms:

- **Native.** Beside `change.toml` in `vibevm/vibespecs/changes/<id>/` lies an
  optional `delta.toml` and a directory `payload/`. `change.toml` itself and
  its epoch do not change.
- **Dialect.** A recipe produces the model from the dialect's change
  directory. Pins live in a small file vibe owns inside that directory (see
  the edition).

### C-2. `delta.toml`

Registered format `change-delta`, epoch 1, `schema = "none"`,
`unknown_fields = "deny"`.

```toml
schema = 1

[[operation]]
id = "op-1"
class = "replace"
target = "spec://org.acme/auth/common/SESSION#IDLE-TIMEOUT"
base = "sha256:..."            # or "absent"; the key is omitted while unpinned
payload = "payload/op-1.xml"

[[operation]]
id = "op-2"
class = "remove"
target = "spec://org.acme/auth/common/SESSION#LEGACY-GRACE"
base = "sha256:..."
reason = "Superseded by IDLE-TIMEOUT."
heir = "spec://org.acme/auth/common/SESSION#IDLE-TIMEOUT"
```

- `id` matches `op-[a-z0-9-]{1,40}` and is unique in the file.
- A payload file is native dialect XML with exactly one top-level section.
- `payload` is required for `add`, `replace`, `retext` and refused for the
  other classes. `to_key` is required for `rename` only. `parent` is required
  for `add` and `move`.
- The delta has its own identity recipe `sha256:vibe-change-delta-v1`, framed
  like the PROP-071 recipes: operations sorted by `id`, each with class,
  target, parent, base, to_key, reason, heir and the exact payload bytes.

### C-3. Operation classes

| Class | Effect | Base pin |
|---|---|---|
| `add` | Insert the payload unit as the last child of `parent`. | `absent` |
| `replace` | Replace the whole unit, children included. | digest of the unit |
| `retext` | Replace the unit's own blocks. Children, id, kind and key stay. | digest of the unit |
| `remove` | Turn the unit into a tombstone. | digest of the unit |
| `rename` | Give the unit a new key and id. The old id becomes a tombstone with `ref`. | digest of the unit |
| `move` | Put the unit under another parent. | digest of the unit |

### C-4. Pins and freshness

- `vibe change pin <id>` writes the current digest into every operation that
  has no pin (`absent` for `add`). `vibe change pin <id> --refresh` rewrites
  all pins. It changes no other byte of the file.
- Freshness of one operation: `unknown` when it has no pin; `fresh` when the
  pin equals the current state (the current digest, or the unit being absent
  for `absent`); otherwise `stale`.
- Freshness of a change: `stale` when any operation is stale; otherwise
  `unknown` when any is unknown; otherwise `fresh`.
- The default is never `fresh`.

### C-5. Fold

`vibe change apply <id> [--plan-only] [--allow-unpinned] [--json]`.

Steps, in this order. Nothing is written before step 7.

1. Read the change model and the current documents of every target.
2. Order the operations: all `rename`, then `remove`, then `replace` and
   `retext`, then `move`, then `add`. Inside one class, by `id`.
3. Refuse a contradictory set with code `conflicting-operations`: two
   operations on one target; an `add` whose target is the new id of a
   `rename`; a `replace` or `retext` of a unit that the same change removes.
4. Compute freshness. A `stale` operation refuses the fold with code
   `stale-base`. An `unknown` operation refuses with code `unpinned-base`
   unless `--allow-unpinned` is given.
5. Check each operation's target state. `add` of an existing unit: when the
   existing unit's digest equals the payload's digest the operation is
   `already-applied`, otherwise `target-exists`. `replace`, `retext`, `rename`
   or `move` of a missing unit: `target-missing`. `remove` of a missing unit:
   `already-applied`. `rename` whose new id exists: `target-exists`.
6. Check invariants. **Child accounting:** for `replace`, every child unit of
   the base unit must be present in the payload under the same key, or be the
   target of a `remove` in the same change; otherwise `child-unaccounted`,
   naming the missing keys. The unit rules of M-7 must hold for the result.
7. Write. Native documents are rewritten through the pivot writer in their own
   form; a document whose own-form round trip (read, then write back with no
   operation) does not give its current bytes refuses with code
   `fold-would-reformat` (`PROP-080#FOLD-WRITE-NATIVE`). A native change never
   targets a lowered document (`PROP-080#FOLD-NATIVE-CHANGE-TARGETS-NATIVE-DOCUMENTS`).
   Dialect files are patched by a change of their dialect (section 9).
8. Read the written files again and compare the digests of all touched units
   with the planned digests. A difference restores the files from the
   snapshots taken in step 7 and reports `post-verify-mismatch`.

`--plan-only` stops after step 6 and prints the plan. Reports are Rust-owned
documents `vibe-fold-plan/1` and `vibe-fold-result/1`:

```json
{ "protocol": "vibe-fold-plan/1", "change": "chg-…", "freshness": "stale",
  "operations": [ { "id": "op-1", "class": "replace", "target": "spec://…",
                    "freshness": "stale", "outcome": "refused", "code": "stale-base",
                    "base": "sha256:…", "current": "sha256:…" } ],
  "would_drop": [], "diagnostics": [] }
```

`outcome` is one of `apply`, `already-applied`, `refused`.

### C-6. `vibe change check` shows freshness

`vibe change check` (planned in ADV-SDD-CHANGE-READ-3) additionally prints, per
operation, its freshness, and exits 1 when the change is `stale`.

### C-7. Closure

`vibe change close <id>` verifies that every operation is `already-applied`
against the current documents and writes `closure.toml` in the change
directory (registered format `change-closure`, epoch 1, `schema = "none"`):
schema, change id, the delta identity, and per operation its id, target, base
pin and result digest. It refuses with `not-applied` otherwise.

### C-8. Work items

The `change-work` format gains two optional item fields: `group` (a non-empty
string) and `parallel` (a boolean, default false), and the optional list
`serves` (addresses of units the item works for). Unknown fields stay refused.
Completion is still not a field.

## 7. OpenSpec edition `openspec/2.2`

Normative text: `PROP-082`. Upstream reference: `@fission-ai/openspec` 2.2.0.

| OpenSpec | Model |
|---|---|
| `specs/<capability path>/spec.md` | lowered document `<capability path>`, space `baseline` |
| `# title` | document title; when absent, the last segment of the capability path |
| `## Purpose` | plain section, id `Purpose`, label `openspec:purpose` |
| `## Requirements` | plain section, id `Requirements` |
| `### Requirement: <name>` | unit, kind `req`, key `<name>`, id by the `title` policy |
| any `####` heading inside a requirement, with a non-empty body | unit, kind `scenario`, key = the heading text without a leading `Scenario:`, id by N-3 |
| body line `**<Name>**: <value>` whose name is `Refines`, `References`, `Supersedes` or `Serves` and whose value is a `spec://` address | a relation (M-3); the line is not copied into the blocks |
| `changes/<name>/` | change model with id `<name>`; its documents have space `change` |
| `changes/archive/<date>-<name>/` | space `closed`; source of tombstones (N-5) |
| `## ADDED / MODIFIED / REMOVED / RENAMED Requirements` in `changes/<name>/specs/<capability path>/spec.md` | operations `add` / `replace` / `remove` / `rename` |
| `changes/<name>/vibe-change.toml` | pins, owned by vibe (format `change-pins`) |

Rules the edition adds on top of the model, each with its diagnostic code:
requirement names are compared exactly, and a name that differs from an
existing one only in case or inner whitespace is `near-miss-key` (error); two
requirements with one name are `duplicate-key` (error); a requirement without
`SHALL` or `MUST` in its body is `no-modal-word` (warning); a requirement
without a scenario is `no-scenario` (error); a `###` heading under
`Requirements` that does not start with `Requirement:` is
`unsupported-construct` (warning) and its text stays inside the preceding
unit; two scenarios with one name in one requirement are `ambiguous-key`
(error).

Fold specifics: `replace` is always a whole-unit replacement; operation order
is C-5; an operation whose result is already in the baseline is
`already-applied`; added requirements go to the end of the `Requirements`
section; a renamed requirement keeps its place.

## 8. Spec Kit edition `speckit/1.4`

Normative text: `PROP-083`. Upstream reference: `spec-kit` 1.4.5. Upstream
code does not parse these files; this edition is the first parser, so it is
strict about what it recognises and keeps everything else as text (L-8).

| Spec Kit | Model |
|---|---|
| `specs/<feature>/spec.md` | lowered document `<feature>/spec`, space `change`, change name `<feature>` |
| `### User Story <N> - <title> (Priority: P<k>)` | unit, kind `req`, key and id `US<N>`, label `speckit:user-story` |
| numbered item under `**Acceptance Scenarios**` | unit, kind `scenario`, key and id `US<N>-AC<M>` |
| `- **FR-<digits>**: <text>` | unit, kind `req`, key and id `FR-<digits>`, label `speckit:functional-requirement` |
| `- **SC-<digits>**: <text>` | unit, kind `req`, key and id `SC-<digits>`, label `speckit:success-criterion` |
| `[NEEDS CLARIFICATION: <text>]` | a question of the change model |
| `specs/<feature>/tasks.md` line `- [ ] T<digits> [P] [US<N>] <text>` | work item `work-t<digits>`, `parallel`, `serves` |
| `.specify/memory/constitution.md`, `### <name>` under `## Core Principles` | lowered document `constitution`, space `baseline`; unit, kind `principle`, key `<name>`, id by the `title` policy |

A Spec Kit feature is never folded by this campaign. Its units stay in space
`change`.

## 9. Writing dialect files

Owner: `vibe_dialect::patch`. A recipe that supports writing implements

```rust
pub trait PatchBackend {
    fn plan(&self, input: &SourceTree, operations: &[PlannedOperation]) -> Result<Vec<TextEdit>, Vec<Diagnostic>>;
}
pub struct TextEdit { pub path: String, pub start: usize, pub end: usize, pub replacement: Vec<u8> } // byte offsets
```

Edits of one file do not overlap and are applied from the end of the file to
its start. After writing, the files are lowered again and compared with the
planned model (C-5 step 8). Only `openspec/2.2` implements `PatchBackend` in
this campaign.

## 10. Conformance with the upstream tool

- Corpus: `crates/vibe-dialect/tests/corpus/<dialect>/<edition>/<case>/` with
  `input/` (the source tree), `expected/` (what vibe must produce) and, where a
  comparison with upstream is meant, `upstream/` (outputs recorded from the
  pinned upstream version, with a file `UPSTREAM.toml` naming tool, version
  and command).
- Tests read the corpus. No test downloads or starts an upstream tool.
- Recording `upstream/` is a lead step with the owner's word. The recording
  script starts the tool with an empty environment and a temporary home.
- A case whose `upstream/` directory is absent proves only vibe's own
  behaviour.

## 11. Processes (first cut)

A process is a list of artifacts with dependencies, as in OpenSpec's
`schema.yaml`. This campaign builds only the status question.

- `vibe process status --change <id> [--json]` prints, per artifact of the
  edition's standard process, one of `done`, `ready`, `waiting`, with the
  missing dependencies. `done` means the artifact's files exist.
- Standard processes are fixed data of the editions: OpenSpec `spec-driven`
  (proposal; specs and design need proposal; tasks needs specs and design) and
  Spec Kit `core` (spec; plan needs spec; tasks needs plan).
- Document: `vibe-process-status/1`.

Custom schemas, control-flow steps, running steps and template layers are not
in this campaign.

## 12. Diagnostic and refusal codes

`already-applied`, `ambiguous-key`, `carried-mirror-mismatch`,
`child-unaccounted`, `conflicting-operations`, `duplicate-key`,
`fold-would-reformat`, `invalid-key`, `link-missing`, `link-void`,
`lowered-stale`, `near-miss-key`, `no-modal-word`, `no-scenario`,
`invalid-text-edit`, `not-applied`, `opaque-block`, `post-verify-mismatch`,
`short-purpose`, `source-unavailable`, `unit-rule-violated`,
`stale-base`, `target-exists`, `target-missing`, `unpinned-base`,
`unsupported-construct`, `unsupported-edition`, `unsupported-target-format`.

Where a PROP states a rule more precisely than this file, the PROP wins.

An error message of a thiserror enum in a gated crate contains the `spec://`
address of the fact it enforces, in the house form
`violates REQ spec://… ; fix: …`.

## 13. Who owns what

| Area | Owner |
|---|---|
| Section attributes, relations, codec, unit digest | `crates/vibe-specdoc` |
| Engine tolerance of the new attributes and element | `vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-lang/<current version>/crates/vendor/core-ai-native-specmap` |
| Recipes, block lowering, patch backend, standard processes | `crates/vibe-dialect` (new) |
| Source row fields | `crates/vibe-core/src/manifest/source_descriptor/` |
| Rows for kinded sections; unit collection; dialect branch of the source scan | `crates/vibe-facts` |
| Units query; change delta, pins, fold, closure | `crates/vibe-requirements` |
| Slot lowering, host mirror | `crates/vibe-workspace` |
| Check cells `unit_model`, `lowered_mirror`, block and neighbour findings | `crates/vibe-check` |
| Commands | `crates/vibe-cli` |
| MCP tools | `crates/vibe-mcp` |

## 14. Rules every entry must respect

- Checks run through `bash tools/cargo-test-ran.sh`.
- A file stays under 600 lines (`conform.toml`, `max_file_lines`).
- In a gated crate: no `unwrap` or `expect` in production code; every public
  trait and every public item of `src/lib.rs` has a compiled doctest; every
  thiserror enum carries a `#[spec(...)]` edge and its messages cite a
  `spec://` address.
- Every new file starts with `specmark::scope!("spec://…#<FACT>")` naming a
  fact of PROP-078 to PROP-085, and public items carry
  `#[spec(implements = "spec://…#<FACT>")]`.
- A fact changes from `spec/done` to `impl/done` only in the entry that makes
  all of it true. That entry names the PROP file in its write area.
- `specmap.json` is regenerated by the lead on the main tree, never by an
  executor.
- A new registered format needs `cargo xtask codegen`, which needs the
  gitignored binary `tools/jtd-codegen/jtd-codegen` in the worktree. The entry
  says so.
- A new top-level command also edits `TOP_LEVEL_COMMANDS` and the exhaustive
  matches in `crates/vibe-cli/src/command_progress.rs` and the `matches!`
  lists in `composition.rs`.
- A new MCP tool is named in `crates/vibe-mcp/src/skill_template.md` and in
  `crates/vibe-mcp/tests/tools_oracle.rs`.
- CLI tests use `vibe_test_support::UserScratch`.

## 15. Coexistence with other tools in one project

Normative text: `PROP-085`.

- **A lost block is reported.** `vibe check`, cell `redirect_block`: when a
  harness file (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`) exists, has no
  `<vibevm>` marker, and the project has a compiled static lane
  (`vibe_workspace::boot_artifacts::resolve_static_path` returns a path), the
  cell reports an Error: "`<name>` has no <vibevm> block although this project
  has a compiled boot lane; run `vibe reinstall`".
- **A neighbour's broken block is reported.** The same cell reports a Warning
  when a harness file holds an unpaired marker of a known neighbour. Known
  pairs: `<!-- SPECKIT START -->` with `<!-- SPECKIT END -->`, and
  `<!-- OPENSPEC:START -->` with `<!-- OPENSPEC:END -->`.
- **`.vibe/skills/` is not ignored.** `vibe init` writes the root `.gitignore`
  with `/.vibe/*` and `!/.vibe/skills/` instead of `/.vibe/`, and writes
  `.vibe/.gitignore` as `*`, `!skills/`, `!skills/**`. A project that still
  ignores an existing `.vibe/skills/` gets a Warning from `vibe check`.

## 16. Acceptance trials

Each trial is a test with fixed fixtures under `crates/vibe-cli/tests/`.

| No | Trial | Expected |
|---|---|---|
| 1 | A Spec Kit project installs one native package, one OpenSpec package and one Spec Kit package | `vibe units --json` lists units of all three with their dialects; `vibe requirements` lists their `req` units |
| 2 | A Spec Kit requirement refines an OpenSpec requirement of a dependency; the dependency then changes and renames it | relation state `resolved`, then after rename `void` with the heir |
| 3 | An OpenSpec change is folded with no upstream tool present | the baseline file equals the recorded upstream result byte for byte |
| 4 | A dialect tree is lowered, written, and lowered again | the same model; patched files equal the expected bytes |
| 5 | A project without any dialect file | native delta, pins, fold and closure work |
| 6 | Two changes from one base; a replacement that drops a scenario | `stale-base` and `child-unaccounted`, in native and in OpenSpec |
| 7 | An OpenSpec spec with a `###` heading that is not a requirement | diagnostic `unsupported-construct`; the unit count is not inflated |
| 8 | `vibe process status` on an OpenSpec change and on a Spec Kit feature | the artifact states of the standard process |

## 17. Not built in this campaign

Markdown form of the new attributes; control-flow steps and template layers of
Spec Kit; writing Spec Kit files; custom OpenSpec schemas, stores and
worksets; running process steps; a third dialect; a converter between
dialects; starting an upstream tool from vibe.

## 18. Code layout of new modules

Entries of different milestones are written in parallel. They use these paths
so that they fit together. An entry may add a child module below a listed file
when the 600-line budget requires it; it never moves a listed item elsewhere.

| Item | File |
|---|---|
| `UnitKind`, `Relation`, `RelationVerb`, new `Section` fields | `crates/vibe-specdoc/src/doc.rs` (new types may go to `crates/vibe-specdoc/src/doc/unit.rs`) |
| `has_model_attributes` | `crates/vibe-specdoc/src/unit_model.rs` |
| `unit_digest` | `crates/vibe-specdoc/src/unit_digest.rs` |
| title codec, `child_id` | `crates/vibe-specdoc/src/names.rs` |
| mount name check `check_mount_name`, `MountNameError`, `RESERVED_MOUNT_NAMES` | `crates/vibe-core/src/manifest/source_descriptor/mount.rs` (owned by POLY-DIALECT-ROW: the source row validates its `mount`, and `vibe-core` does not depend on `vibe-specdoc`) |
| crate root of the dialects | `crates/vibe-dialect/src/lib.rs` |
| `LoweringRecipe`, `RecipeId`, `SourceTree`, `SourceFile`, `Lowered`, `LoweredDocument`, `LoweredChange`, `UnitOrigin`, `Space`, and the change types `LoweredOperation`, `LoweredQuestion`, `LoweredWorkItem`, `UnitRef`, `RoleFile` | `crates/vibe-dialect/src/recipe.rs` (all created by POLY-DIALECT-CRATE; edition entries only fill them) |
| Dependencies of `vibe-dialect` | `vibe-core`, `vibe-specdoc`, `progress-core` (for `Stage` and `State` of a status element) and the workspace `regex`; all added by POLY-DIALECT-CRATE-1, so no later entry edits `crates/vibe-dialect/Cargo.toml` |
| `Diagnostic`, `Severity`, the code constants of section 12 | `crates/vibe-dialect/src/diagnostic.rs` |
| `lower_blocks` | `crates/vibe-dialect/src/blocks.rs` |
| `LOWERED.toml` model, reader and writer | `crates/vibe-dialect/src/manifest.rs` |
| rendering a lowered tree to files | `crates/vibe-dialect/src/tree.rs` |
| the fixed recipe list, `recipe()`, `recipes()` | `crates/vibe-dialect/src/registry.rs` |
| `PatchBackend`, `TextEdit`, applying edits | `crates/vibe-dialect/src/patch.rs` |
| standard processes | `crates/vibe-dialect/src/process.rs` |
| OpenSpec edition | `crates/vibe-dialect/src/openspec/` with `mod.rs`, `lex.rs`, `baseline.rs`, `rules.rs`, `change.rs`, `archive.rs`, `patch.rs` |
| Spec Kit edition | `crates/vibe-dialect/src/speckit/` with `mod.rs`, `lex.rs`, `spec.rs`, `questions.rs`, `tasks.rs`, `constitution.rs`, `other.rs`, `rules.rs` |
| Lexing rule | Each edition owns its lexer (`openspec/lex.rs`, `speckit/lex.rs`). No lexing code is shared between editions: a change in shared code could change the ids a frozen edition produces (`PROP-081#EDITION-ADDRESS-IMMUTABILITY`). Shared by both editions are only `lower_blocks` and the title codec, whose behaviour their own facts freeze. |
| conformance corpus and its tests | `crates/vibe-dialect/tests/corpus/<dialect>/<edition>/<case>/`, `crates/vibe-dialect/tests/<dialect>_corpus.rs` |
| `delta.toml` model, parser, identity | `crates/vibe-core/src/manifest/change/delta.rs` |
| `closure.toml` model and writer | `crates/vibe-core/src/manifest/change/closure.rs` |
| `vibe-change.toml` (pins of a dialect change) | `crates/vibe-core/src/manifest/change/pins.rs` |
| work item fields `group`, `parallel`, `serves` | `crates/vibe-core/src/manifest/change/work.rs` |
| dialect source row fields | `crates/vibe-core/src/manifest/source_descriptor/mod.rs` |
| collecting kinded units of a `SpecDoc` | `crates/vibe-facts/src/units.rs` |
| rows of kinded sections | `crates/vibe-facts/src/report.rs` |
| dialect branch of the source scan | `crates/vibe-facts/src/scan/dialect.rs` |
| units query and `vibe-units-report/1` | `crates/vibe-requirements/src/units/` with `mod.rs`, `query.rs`, `report.rs`, `text.rs` |
| change model, freshness | `crates/vibe-requirements/src/change/model.rs`, `crates/vibe-requirements/src/change/freshness.rs` |
| fold | `crates/vibe-requirements/src/change/fold/` with `mod.rs`, `plan.rs`, `apply.rs`, `report.rs` |
| closure writer | `crates/vibe-requirements/src/change/close.rs` |
| process status | `crates/vibe-requirements/src/process.rs` |
| slot lowering | `crates/vibe-workspace/src/vibedeps/derived/dialect.rs` |
| host mirror | `crates/vibe-workspace/src/install/dialect_mirror.rs` |
| check cells | `crates/vibe-check/src/checks/unit_model.rs`, `lowered_mirror.rs`, `vibe_directory.rs`; neighbour and lost-block findings in `redirect_block.rs` |
| commands | `crates/vibe-cli/src/commands/units.rs`, `crates/vibe-cli/src/commands/dialect.rs`, `crates/vibe-cli/src/commands/process.rs`; `pin`, `apply`, `close` as files in `crates/vibe-cli/src/commands/change/` (the directory is created by the base entry ADV-SDD-CHANGE-WRITE-3) |
| MCP tool | `crates/vibe-mcp/src/tools/units_query.rs` |
