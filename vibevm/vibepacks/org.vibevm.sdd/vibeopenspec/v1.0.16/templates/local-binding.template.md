# Local runner binding (untracked)

Project: `<group>/<project>@<revision>`. Worktree: `<checkout-identity>`. Map the project check IDs to runners available in this checkout. Resolve working directories relative to the bound implementation root.

| Project check ID | Provider identity and exact version | Runner and arguments | Working directory |
| --- | --- | --- | --- |
| `<check-id>` | `<kind>:<group>/<package>@<exact-version>` | `<approved-runner> <suite>` | `.` |

## Optional task graph association

Leave this section empty to use the change's tasks.md. For a graph, the coordinator must supply **all** of: project `<group>/<project>`, worktree `<checkout-identity>`, change `<change-id>`, context `<context-id>`, and the selected task frontier `<entry-id>`. A matching name alone is not an association. Keep this local record and private runner details out of portable receipts.
