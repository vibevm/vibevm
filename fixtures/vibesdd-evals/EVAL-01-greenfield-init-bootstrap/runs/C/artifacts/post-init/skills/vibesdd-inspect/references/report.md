# Read-only report
```
vibe change review ID
vibe coverage --change ID
vibe process status --change ID --with-gates
vibe where FILE:LINE
vibe tree --json --schema-version 2
vibe check
```
Replace ID with the retained change id and FILE:LINE with each touched file and line taken from its diff. Keep tree and check together under project health. When a command cannot compute an axis, name the axis and its diagnostic and continue collecting the other axes. Report kernel words only; file existence and gate status do not prove a test ran.
