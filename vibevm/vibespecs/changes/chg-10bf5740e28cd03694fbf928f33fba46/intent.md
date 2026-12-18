# Clarify transfer, worktree, installation, search and workflow contracts

Define which downloads report progress, how worktree identity survives reconciliation, and what callers can rely on when searching, installing or recovering applications. Separate project rollback from shared storage reclamation and document the validation and output choices exposed by the change and workflow commands.

## Wording edits outside the native fold

The following targets refused pinned `retext` and were edited in place before checking the change:

- `PROP-068#coverage`, `PROP-068#coverage-git`: error unsupported-construct - violates REQ spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-STEPS: document vibevm/vibespecs/common/PROP-068-transfers.xml cannot be read: document does not parse ; fix: keep exactly one readable form of the document
- `PROP-074#WORKTREE-FAMILY-SPEC`: warning target-missing vibevm/vibespecs/common/PROP-074-user-project.xml the target unit is missing, so this operation gets no pin
- `PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES-SPEC`: warning target-missing vibevm/vibespecs/common/PROP-074-user-project.xml the target unit is missing, so this operation gets no pin
- `PROP-005#INT-SEARCH`: warning target-missing vibevm/vibespecs/modules/vibe-index/PROP-005-package-index.xml the target unit is missing, so this operation gets no pin
- `PROP-097#PROVIDER-APP-LIFECYCLE-AND-SEARCH`: warning target-missing vibevm/vibespecs/common/PROP-097-repo-packages-and-ecosystem-providers.xml the target unit is missing, so this operation gets no pin
- `PROP-065#attended`: warning target-missing vibevm/vibespecs/common/PROP-065-structured-installation.xml the target unit is missing, so this operation gets no pin
- `PROP-059#commands`: warning target-missing vibevm/vibespecs/common/PROP-059-user-applications.xml the target unit is missing, so this operation gets no pin
- `PROP-059#menu`: warning target-missing vibevm/vibespecs/common/PROP-059-user-applications.xml the target unit is missing, so this operation gets no pin
- `PROP-088#GATE-KINDS`: warning target-missing vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml the target unit is missing, so this operation gets no pin
- `PROP-086#CHANGE-OP-COMMAND`: warning target-missing vibevm/vibespecs/common/PROP-086-native-sdd-foundation.xml the target unit is missing, so this operation gets no pin
- `PROP-093#WF-CONSUMER-DIAGNOSE`: warning target-missing vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml the target unit is missing, so this operation gets no pin
- `PROP-094#SDD-1016-DO-AND-SHORT-SKILLS`: warning target-missing vibevm/vibespecs/common/PROP-094-host-adoption-neon-and-accelerators.xml the target unit is missing, so this operation gets no pin
