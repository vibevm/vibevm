# Read-only report

Start with two columns, **Requested** and **Observed**. Identify the change ID, origin, workflow driver (or none), target revision, projected change and baseline. Take the observed values from the consumer, review and coverage snapshot. Mark absent fields unknown; don't substitute the current branch for a requested revision. Under each heading keep **Native** (state, output and diagnostic as returned) separate from **Interpretation** (what the observation supports).

## 1. Change review

```
vibe change review ID
```

Substitute the retained ID. Name the affected addresses, operation outcomes and pin conflicts, even when the requested projection is unavailable. Note any closed-vocabulary or anchor citation mismatch separately under Interpretation without a collective verdict.

## 2. Coverage of expected addresses

```
vibe coverage --change ID
```

When the caller supplies a local file of previously recorded runs, also query:

```
vibe coverage --change ID --evidence EVIDENCE --json
```

Keep the denominator, map state, evaluation revision, verifying edges and attached observations. Interpret each expected address against its acceptance obligation and the actual recorded run identity:

- **No witness required**: cite the scope or acceptance text that exempts this address. An absent edge is not an exemption.
- **Required but no edge**: a witness is due but no verifying edge maps to this address. An implementation link is not a test.
- **Edge with no named run**: the target is mapped but no recorded run names it.
- **Ineligible identity**: name the differing revisions, dirty map or ambiguous crate/symbol. A prior-revision pass is not current evidence.
- **Named failure**: retain the matching run ID, outcome and diagnostic; a failed test cannot satisfy the obligation even if the kernel reports the same state as for an unobserved run.
- **Eligible observed pass**: cite the attached run ID, unique mapped target and matching clean evaluation revision. Report per-address trace coverage separately from case counts; a linked address does not establish how many tests ran.

These labels interpret evidence, not kernel enum values. An unavailable scanner or query gets its reason, never a fabricated count of zero. Note any phantom completion (a claimed work item lacking its cited file, symbol or recorded run) separately under Interpretation without a collective verdict.

### Verification capability (discovery only)

Include a discovery row under this axis on **every** pass: provider (or none), disposition and reason. Without an explicit binding report `not-configured` and continue. Do not search for private configuration. For caller-supplied schema-1 bindings, inspect the installed inventory:

```
vibe list --kind stack --json
vibe list --kind lang --json
vibe extensions --json
```

The projected [discovery reader](discovery.py) performs these inventory queries and the identity checks below. From the consumer root run `python3 -IB READER BINDING`, substituting the projected script path and the caller's binding file for this provider. Omit the binding argument if none was supplied. Include its JSON row even when discovery is blocked. If the reader or its TOML parser is unavailable, state that reason and continue the other axes.

A stack or extension declaration describes installation, not verification authority. For each `[[binding]]` use its full `provider` (group/name), boolean `enabled` and ordered `target_args`. Reject malformed or duplicate provider rows. Report `skipped` for a valid disabled binding. For an enabled row, find exactly one `lang` entry of that group and name in the consumer's `vibe.lock`; match its kind, name, version and content hash to a unique language inventory row. Short names alone cannot identify a provider.

Read only the corresponding installed slot. Check its manifest kind, group, name and version and recompute the lock's content hash from its release files (exclude the generated slot receipt). Do not follow symlinks, open a newer catalog slot, or trust a digest copied into a receipt. Only after matching the release, inspect its root `verify-capability.toml`. An absent descriptor on an otherwise verified release is `not-configured`. Require schema 1, the bound provider and locked version, known marker syntax, `verify.read_only = true`, consumer working directory `.`, and evidence kind `nonzero-test-run`. Validate the exact known read-only argv template for the language and its positional target arguments against the authorized scope; reject unknown programs, options as targets, shell fragments, path escapes and mutating modes.

Report `selected` with the matched provider/version and reason only after these checks. Report `blocked` with the specific failed check for missing inventory, uncertain identity, unsafe input or mismatch. Preserve diagnostics. Do not run the descriptor, substitute another provider or alter existing evidence.

## 3. Process status with gates

```
vibe process status --change ID --with-gates
```

Keep each gate and its state. A satisfied gate is not proof of a named run.

## 4. Reverse context for touched files

```
vibe where FILE:LINE
```

Use the changed lines from the diff. For a phrase taken from the touched source, replace `needle` below with the actual phrase as one argument:

```
vibe where needle --limit 1
```

Report unique, not-found and ambiguous results distinctly; limiting display to one hit does not make it unique. A failed query is unavailable, not not-found. If the code shows a caller obligation, give its source location, the obligation and the consequence of ignoring it. For example, a caller matching an optional receipt must handle refusal or risk losing the rejected request. Explain the cost without proposing a refactor or issuing work.

## 5. Project health

```
vibe tree --json --schema-version 2
vibe check
```

Keep tree and check together. If either is unavailable, retain the other's result. Stop after the observations; there is no collective verdict.
