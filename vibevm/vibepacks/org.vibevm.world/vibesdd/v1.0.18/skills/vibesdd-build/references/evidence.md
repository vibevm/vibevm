# Build evidence recipe

## Capability inventory
Run these three queries separately from the consumer root. They inventory the lock and extension declarations; none should execute a runner or hook.

```
vibe list --kind stack --json
vibe list --kind lang --json
vibe extensions --json
```

Use the caller's separate schema-1 binding TOML: `[[binding]]` names one full `provider` (`group/name`, kind `lang`), boolean `enabled`, and ordered string `target_args`. Never choose by a list hit, short name, extension, or newer registry slot. Reject duplicate rows even when disabled. Join the binding to exactly one language row of the consumer's `vibe.lock`; check the installed package's kind, group, name and version and hash its released bytes by the lock's content-hash recipe (omit the generated slot receipt). Do not trust a receipt's copied digest in place of inspecting the bytes.

Read `verify-capability.toml` only at that installed package root. Require integer schema 1, the bound provider and locked version, known `marker_syntax`, `verify.read_only = true`, and `verify.evidence_kind = "nonzero-test-run"`. Check `verify.working_dir` is the authorized consumer directory (`.`), not the provider slot or an escaping/symlink path. Validate `verify.command` as a known read-only argv pattern for the marker; expand only its declared placeholders with the validated in-scope target arguments. Reject options disguised as target names, untrusted programs, shell fragments, path escapes, extra arguments and mutating modes. Never synthesize a command from a package name.

- **selected**: one enabled, validated match; report coordinate, version, digest, cwd and argv without executing them.
- **skipped**: disabled or outside authorized scope.
- **not-configured**: no binding, or no descriptor in the correctly installed release. An older stack pin stays older.
- **blocked**: unavailable bound package, ambiguous identity, mismatch, invalid or unsafe input. Report the reason; do not install a substitute.

## Observe one caller
For the receipt example, the Rust binding supplies package `receipts` and filter `tests::cap`. Its descriptor uses `specmark`. Put a `#[specmark::spec(verifies = "…")]` on that test with the exact addressed requirement in place of the ellipsis. Use `vibe coverage --change ID` to identify its unique verifies edge. With explicit build authority, narrow the descriptor's test to the agreed library target and exact case:

```
cargo test --locked --offline -p receipts --lib tests::cap -- --exact
```

On the old implementation commit the regression and its independent expected result. Record the full clean HEAD, package, target and prediction (fourth issue returns a receipt instead of refusal). Give this run a unique log directory outside the checkout and all map inputs; direct build targets there or to a separate external scratch target. Capture exit status, stdout and stderr including the target executable, individual case lines, libtest summary and assertion mismatch. Confirm a clean unchanged HEAD after each run.

Require one target and one executed case. Join the executable's crate and the named case to exactly one mapped `crate_name` and fully qualified `symbol`. A matching `FAILED` case and failed summary with the predicted mismatch give a red observation. A zero-match success, setup error, unrelated failure, ambiguous match or dirty/moving HEAD supplies a diagnostic but no evidence row for this claim. When the old implementation already meets acceptance, keep the observed pass; do not force a failure.

Commit only the scoped correction on a distinct clean revision and run the same command against the unchanged regression. Its named `ok` line, success status and one-pass summary establish green. For each eligible run serialize a JSON array at the caller's evidence path outside the checkout and map inputs. Each row has string fields `commit` (full observed OID), `run_id` (key to the retained log), `crate_name`, `symbol`, and `outcome` (`fail` or `pass`). Do not fabricate a pass from an exit code. Query `vibe coverage --change ID --evidence PATH` with that file. Report cases passed, failed and filtered from the runner; separately report the mapped edges and the actual coverage state of each address. Failed and stale rows do not turn an edge into verified coverage.
