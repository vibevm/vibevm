# Local runner binding example (inactive)

Fill in only for an explicitly selected checkout. Keep local machine details out of shared policy; do not record credentials.

| Field | Value to supply |
| --- | --- |
| Policy | Explicit project binding and node coordinate |
| Checkout | Local checkout root and selected member |
| Revision | Exact checked-out revision on which observations will be made |
| Runner | Locally authorized executable or runner identity and its invocation for each bound gate |
| Availability | For each gate: available, unavailable (with reason), or not checked |

An available runner has not yet passed a gate. Record a missing runner as a blocker to observing that gate; this binding cannot waive, replace or mark a required gate as passed.
