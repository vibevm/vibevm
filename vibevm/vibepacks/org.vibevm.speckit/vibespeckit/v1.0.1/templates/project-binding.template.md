# Project binding example (inactive)

The project owner supplies the following fields when explicitly binding shared policy. Neither this example nor a package installation is a binding.

| Field | Value to supply |
| --- | --- |
| Selected node | Full project coordinate (group, name and version); workspace member path if applicable |
| Source | Declared directory, dialect `speckit`, edition `1.4`, and the selected node's mount |
| Evidence home | Project-relative location for cases, observations and trace records |
| Decision home | Project-relative location for independent acceptance, rejection and unresolved decisions |
| Required gates | Gate identifiers, required observations and acceptance criteria for each |
| Providers | For each gate or role, its full `kind:group/name@version` coordinate; verify against the consumer lock and installed manifest |
| Optional graph binding | One project feature only: selected node coordinate + mount + feature directory name |

Leave an unresolved provider or gate visible. A local runner choice is not project policy and cannot declare a required gate optional.
