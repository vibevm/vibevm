# Feature evidence contract

Key every record by **selected node coordinate + mount + feature**. Record the checkout revision and edition alongside it. Use the directory name below `specs/` as the feature component; a checkout pointer is not an identifier. Keep findings in the bound evidence home and decisions in the decision home.

| Record | What belongs here |
| --- | --- |
| Intended units | Requirement or task, intended address and the behavior to demonstrate |
| Observed units | Actual addresses read from the selected node in change space; list missing or extra units separately |
| Source ranges | For each observed unit, dialect, edition, relative source file and inclusive start/end lines at the observed revision |
| Artifact presence | Which expected files exist, are missing or were not inspected; existence alone says nothing about behavior |
| Gate observations | Required gate ID, provider coordinate, revision, invocation, result and evidence location; distinguish unavailable and not run from failure or pass |
| Trace links | From each scoped unit to its verifying case, with unresolved or absent links recorded explicitly |
| Witnessed cases | Inputs and conditions, expected behavior, actual observation, runner and result for each case actually exercised |
| Independent acceptance | Reviewer, scope, revision, decision and rationale, or pending if nobody independently reviewed the evidence |

Use `vibe units --space change --address-prefix <node-address>/<mount>/<feature>/` for observed units. The final slash keeps similarly named siblings outside the scope. Inspect missing verification links with `vibe select --where "lacks:verifies scope:<node-address>/<mount>/<feature>/"`. Neither a unit count nor a trace link witnesses behavior. Baseline coverage and fold-based change review do not establish feature coverage. Preserve conflicting observations for the reviewer instead of turning a passing gate into automatic acceptance.
