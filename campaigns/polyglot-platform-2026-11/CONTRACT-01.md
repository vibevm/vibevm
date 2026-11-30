# POLYGLOT-PLATFORM: campaign contract

`VIBEVM-ROADMAP` holds this campaign as a sibling of `ADVANCED-ARCHITECTURE`.
ADVANCED-ARCHITECTURE builds the base (package control, the machine contract,
the first user surface of the spec layer). This campaign makes that spec layer
a platform for several spec-driven methods at once.

- **Owner direction (2026-11-29).** Four sentences bind every decision here.
  1. A project written in OpenSpec or in Spec Kit uses every package installed
     through vibevm, the way any JVM language calls any Java library, whatever
     language that library was written in.
  2. A package written in OpenSpec can refer to a package written in Spec Kit,
     and the other way round.
  3. The vibevm model is extended into one model for which OpenSpec and
     Spec Kit are special cases.
  4. Their constructs are stored and executed in vibevm's own format, so all of
     it works on base vibevm, with no upstream tool installed.
- **What "works" means at the end.** A project keeps its files in OpenSpec or
  Spec Kit layout. vibevm reads those files into ordinary addressed units
  (`spec://…#anchor`). `vibe requirements`, code edges (`#[spec(...)]`), the
  adoption registry and the boot lane treat such units exactly like units
  written natively. A change is a set of operations with pinned bases; vibevm
  itself refuses a stale or child-dropping change and applies a valid one. The
  eight acceptance trials in `PLAN.md` state this as checks.
- **The model is small.** A construct enters the shared model only when the
  kernel executes it or two dialects need it. Everything else a dialect has is
  carried as a label or as text. The model is not the union of three products.
- **Sources are the identity.** A package is published in the form its author
  wrote it. The lockfile and the machine store hash that source form
  (`PROP-045#HASH-LAW`). The shared form is derived on the consumer's machine,
  at materialisation for a dependency and at `vibe generate` for the project's
  own files. It is never published and never migrated: a recipe change means
  the derived files are produced again.
- **Ordinary addresses.** A unit read from a dialect gets an ordinary
  `spec://` address. The address grammar does not change. A dialect key that
  does not fit the anchor grammar is encoded by one reversible codec.
- **Recipes are immutable where addresses are concerned.** A lowering recipe
  is named by dialect and edition. Once shipped it never changes which
  addresses it produces. New upstream grammar means a new edition.
- **One mechanism for changes.** Deltas of OpenSpec, feature material of
  Spec Kit and native authored changes are one overlay model: operations on
  addressed units, each with the digest of the base it was written against.
- **No verdicts.** Form, freshness, applicability and evidence stay separate
  answers. No field means "done" or "verified".
- **The determinism boundary.** The kernel checks what an agent step produced,
  never what the agent did. A step is not closed by text that does not parse.
- **Nothing is dropped silently.** Text outside the supported grammar of an
  edition is kept verbatim and reported with a diagnostic.
- **Native first.** Every capability works on a project that has no dialect
  file. The native form receives each new construct before or together with
  the dialects.
- **No parallel engines.** Every capability extends an existing owner named in
  `DESIGN.md`. There is no second resolver, index, journal or plan store.
- **The upstream tool is a recorded oracle.** Conformance compares vibevm with
  outputs recorded once from a pinned upstream version and committed as
  fixtures. No test downloads or runs an upstream tool. Recording is a lead
  step that needs the owner's word, because it needs the network.
- **What is planned.** `PLAN.md` lists the milestones and their capabilities.
  `DESIGN.md` holds every decision already made: vocabulary, formats, codec
  test vectors, algorithms, command names, error codes, owning crates. The
  normative text is in `vibevm/vibespecs/common/PROP-078` to `PROP-085`.
- **Milestones are goals with closed lists.** Each milestone in `PLAN.md` is
  one plan node whose children are entries prepared per
  `working-rules/rules/decomposing.md`. A bounded lead may execute them.
- **Relation to ADVANCED-ARCHITECTURE.** This campaign replaces its group
  `ADV-SDD-SUBJECT`. It builds on `ADV-SDD-SPEC-SECTION`, `ADV-SDD-CHANGE-READ`
  and `ADV-SDD-CHANGE-WRITE`, which stay in the base.
- **Owner gates.** Publishing any package; choosing the goal node. Recording
  the OpenSpec conformance corpus from the upstream tool was allowed by the
  owner on 2026-11-30: one run of the deterministic `@fission-ai/openspec`
  2.2.0 CLI in an empty environment with a temporary home, by the script
  `research/record-openspec-upstream.sh`, after the corpus inputs exist. Changing the text of a fact
  that is already `impl/done` in another PROP happens only inside the entry
  that names the exact edit.
- **Not in this campaign.** Control-flow steps of Spec Kit workflows; template
  layers of Spec Kit presets; writing Spec Kit files; OpenSpec stores and
  worksets; a third dialect; a converter between dialects.
- **Done.** Close each milestone's list as accepted, dropped or deferred with
  reasons. State for each of the eight trials whether it passed. A waived
  entry closes its obligation but does not qualify an untested capability.
- **This is planning authority.** It does not start execution, publish
  anything or select a goal.
