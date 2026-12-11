# Project binding for enhanced OpenSpec

Publish the completed binding with the project. Express both roots relative to the directory containing the binding; name each explicitly even if they coincide.

| Field | Project value |
| --- | --- |
| Project identity and revision | `<group>/<project>@<revision>` |
| Source root (contains specs and changes) | `./<planning-store>/openspec` |
| Implementation root | `./<implementation-checkout>` |
| Dialect | `openspec/2.2` |
| Task authority | `changes/<change>/tasks.md` under the source root by default |

List each required check separately. Identify the installed provider by kind, group, name and exact version; a short command name cannot identify it. Give the check a stable ID for the local runner map.

| Check ID | Full provider identity | Required observation | Portable evidence |
| --- | --- | --- | --- |
| `<check-id>` | `<kind>:<group>/<package>@<exact-version>` | `<suite, expected scope and pass condition>` | `<revision, command, exit status, counts and project-relative receipt>` |

Record missing evidence as missing. If the project allows a coordinator task graph, record its permitted scope here; do not put a private plan, runner path or local context ID in this file.
