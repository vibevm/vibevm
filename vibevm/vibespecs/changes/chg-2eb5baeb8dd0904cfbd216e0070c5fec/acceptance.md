# Acceptance

- All 30 updated spec XML files match FOLD24-S8/docs.patch byte-for-byte (SHA-256).
- `SETTINGS-REGISTER.jsonl` matches FOLD24-S8/register.patch and `active.rs` lines 265 and 268 match `Flag(false)` / `"false"`.
- `vibe change check`, `vibe spec fmt --check`, and `vibe-settings` (`live_register.py`) pass.
