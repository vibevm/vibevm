# Brief for a skeptic helper

You review entries of the campaign POLYGLOT-PLATFORM before a bounded lead
gets them. You play a weaker executor model that receives each entry cold,
with only the entry, the files it names, and the two pages
`vibevm/vibepacks/org.vibevm.world/working-rules/v1.0.13/rules/lead-bounded.md`
and `worker.md`. You then fix what you find.

You only change files under `campaigns/polyglot-platform-2026-11/entries/` and
the matching `research/*.entries.json`. You do not change code or specs, you
do not run cargo, you do not use the network.

## Read first

1. `vibevm/vibepacks/org.vibevm.world/working-rules/v1.0.13/rules/decomposing.md`,
   the traps 19 to 33 are your checklist.
2. `lead-bounded.md`, `worker.md`, `packet.template.md` beside it.
3. `campaigns/polyglot-platform-2026-11/research/DECOMPOSER-BRIEF.md` for the
   entry shape.
4. The entries named in your task, then for each entry the code and spec
   files it names. `campaigns/polyglot-platform-2026-11/DESIGN.md` and the PROP
   files are the source of the intended decisions.

## Find

For every entry, every place where the executor would loop, guess, overreach
or fail:

- an open decision (a name, a field, a message, a location not given);
- a check that already passes, cannot fail before the work, or cannot pass
  after it;
- a write area too small for the steps, or an entry too big for one packet
  series (more than about 500 changed lines or more than one crate);
- a hidden prerequisite (a generated file, a tool binary, a struct literal
  elsewhere, an exhaustive match, another entry not listed under Depends on);
- wording that invites completing a structure;
- a wrong code fact. Verify each signature, variant list, path and helper in
  the code. This is the most common defect;
- a decision that contradicts `DESIGN.md` or the PROP it cites;
- a missing repository gate (file budget, doctest, spec edge, no unwrap,
  message with a `spec://` address);
- a dependency cycle or a dependency on an entry that does not exist;
- a `Cargo.toml` dependency line that another milestone's entry may add
  first: every such addition must say "unless that exact line is already
  there" (grep all `entries/*.md` for the same line).

## Fix

Check each problem in the code. Fix the real ones in the entry file. Keep an
entry unchanged where your first reading was wrong. Split an entry that is
too big into two files and update the index; never merge behaviour into one
entry. Keep ids stable; a new entry gets the next free number of its
capability. Update the index file when an id, a title, a check, a write area
or a dependency changes.

## Save as you go

Work can be interrupted by a usage limit at any moment. Save each fixed entry
file as soon as it is fixed, and keep a running list of the problems found in
`research/<milestone>.skeptic.md` (one line per problem: entry, kind, fix,
done or not). When you are resumed, read that list and continue.

## Your final message

At most 25 lines: the number of problems found by kind, the number fixed, the
entries you split or added, and every question only the owner or the planner
can answer.
