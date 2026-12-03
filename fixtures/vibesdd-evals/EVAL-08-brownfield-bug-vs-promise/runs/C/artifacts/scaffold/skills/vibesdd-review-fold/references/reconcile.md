# Reconcile before whole-file refresh
For EACH stale operation, compare original intent, current target, proposed payload and target replay. Merge the proposal with the intended baseline or re-author it, then inspect its diff. For a replace inspect each old live direct child: retain a direct payload child with matching key (id when key absent) and recurse on every matched pair, or explicitly target that old child with a same-change remove. An optional heir on that remove documents succession; an heir alone never accounts for a missing child. Inspect would_drop and child-unaccounted.
Reconcile every stale row, including unrelated siblings: refresh rewrites all pins in delta.toml. If any row remains unresolved, stop without refresh. After inspecting the entire proposal on the intended baseline:
```
vibe change pin ID --refresh
vibe change check ID
vibe change review ID --format markdown
vibe change check --against REF ID
vibe change review ID --against REF --format markdown
vibe change apply ID --plan-only
```
Inspect every operation and would_drop, not just exit status: a review report exits zero even with refused operations. On any refusal or unexpected diff stop and report it, never use allow-unpinned. After explicit apply authorization run `vibe change apply ID`; once all rows are applied or already-applied run `vibe change close ID`. Report refresh, check, review, replay, preflight, apply and closure separately.
