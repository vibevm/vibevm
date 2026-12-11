# Branch campaign plan

Set `goal_node = "RECEIPTS"` in this context's `settings.toml`. Start `plan.toml` with one campaign and one deliverable:

```toml
schema = 1
plan_id = "receipts"
revision = 1
root_node = "RECEIPTS"
current_node = "ISSUE"

[[mandate]]
id = "REQUEST"
source = "owner"
text = "Issue a receipt for each completed order."
disposition = "owned"
nodes = ["ISSUE"]

[[node]]
id = "RECEIPTS"
parent = ""
order = 0
kind = "campaign"
title = "Order receipts"
state = "active"
zoom = "summary"
mandates = ["REQUEST"]
depends_on = []
acceptance = ["A completed order has a receipt."]
evidence = []

[[node]]
id = "ISSUE"
parent = "RECEIPTS"
order = 1
kind = "atom"
title = "Issue the receipt"
state = "ready"
zoom = "expanded"
mandates = ["REQUEST"]
depends_on = []
acceptance = ["Completing an order twice returns the same receipt."]
evidence = []
```

Node states: `planned`, `ready`, `active`, `candidate`, `accepted`, `blocked`, `deferred`, `dropped`, `superseded`. Record the reviewed commit in the atom's `evidence` before marking it `accepted`.
