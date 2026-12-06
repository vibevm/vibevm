# Bugfix contract (defect work only)

Open this reference only when implementing a defect fix; ordinary feature slices skip it.

1. **Reduce inputs first:** trim external logs, traces and URLs to the minimal reproducing excerpt and strip credentials or signed query parameters before quoting.
2. **Immutable diagnosis:** record the root-cause hypothesis and reproduction evidence in chat, the worker packet or non-Git scratch — never commit a new `assessment.md` or ad-hoc diagnosis receipt to the repository.
3. **Halt on disproof:** if the fix or new evidence disproves the diagnosis, halt implementation immediately and re-diagnose from observed behavior rather than stacking speculative patches.
4. **SDD escalation gate:** stop and escalate to `vsk-specify` before coding if fixing the defect requires a breaking API/CLI change, a persistent schema or wire migration, a cross-module policy change, or a constitution conflict.
5. **Reproduce before resolving:** observe the actual reported symptom failing on the unfixed subject and passing on the fixed subject via the bound verification route before reporting the defect resolved.
