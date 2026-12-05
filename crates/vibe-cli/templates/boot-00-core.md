# Project boot snippet — `{project_name}`

User-owned. `vibe install` / `vibe uninstall` never touch this file.

## About this project

_TODO: one paragraph describing what `{project_name}` is and who it is for._

## Session boot sequence

1. In `vibevm/vibespecs/boot/`, read the generated static lane (`STATIC.md`
   or `STATIC.xml`, depending on the project format) first, if present.
2. Open `INDEX.md` in that directory. Read its files in the order listed.
   Read a conditional entry only if its condition holds for this session.

## Conflict resolution

Priority: **Human > Spec > Tests > Code.** When the AI believes the spec is
wrong, add a `<!-- REVIEW: … -->` marker, implement what the spec says, and
surface the disagreement in the end-of-session report.
