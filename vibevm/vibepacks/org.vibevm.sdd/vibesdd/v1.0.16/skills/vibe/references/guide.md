# What should I do next?

| What the owner wants | One next command |
|---|---|
| Explain a rule, start an agreed intent, or amend a promise | `/vibe-change` |
| Implement the next ready piece of a pinned change | `/vibe-build` |
| Inspect the verified diff and decide whether to fold and close | `/vibe-fold` |
| Deliver a single-repo change with bounded workers | `/vibe-do` |
| Deliver a high-uncertainty or multi-domain program (spikes + dual-plan + waves) | `/vibe-do-big` |
| Audit live product journeys and prepare remediation waves without product edits | `/vibe-fix` |
| Coordinate a contract between two or more repositories | `/vibe-do-group` |
| Open, switch, add to or close a campaign | `steward-campaign` (requires installed quickplan) |
| Run an engine track: bridge, upgrade, deslop, import or adopt | `vibe-workflow-driver` |

**Four gears:** work step by step (change → build → fold), delegate one bounded change (`/vibe-do`), run spikes and wave delivery on a high-uncertainty multi-domain program (`/vibe-do-big`), or coordinate several repositories (`/vibe-do-group`). Implement against staged pins; preview and obtain approval before folding each change once. Campaigns group changes on their own branches; closing a change does not merge or release a campaign.

For status, report what you found on this branch, then recommend the first applicable unfinished action, not the whole menu. If several changes fit, name them by title/slug rather than guessing by age. If campaign support is absent, say so; do not invent a private plan.
