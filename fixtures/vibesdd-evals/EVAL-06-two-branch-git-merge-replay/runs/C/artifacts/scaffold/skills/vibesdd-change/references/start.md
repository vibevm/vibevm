# Start and pin
For a bound change use this form; grouping by installed package and rejecting duplicate citations belong to the origin reader:
```
vibe change new --title "Limit retries" --from spec://org.acme/payments/common/limits#CAP --from spec://org.acme/audit/common/events#LOG
```
Intent: cap retries to avoid duplicate receipts. Acceptance: a fourth attempt is refused without writing a receipt. A material unknown is whether attempts reset on retry or on a new payment: `vibe change ask ID "When does the attempt count reset?"`. Record the answer before an operation that depends on it. For a known cap in a local project named org.fixture/demo:
```
vibe change op add --change ID --target spec://org.fixture/demo/principles#CAP --parent spec://org.fixture/demo/principles --title Cap --kind req --key Cap --body "Refuse a fourth attempt." --pin
vibe change check ID
```
Use retext for wording changes; never edit a baseline unit outside a fold.
