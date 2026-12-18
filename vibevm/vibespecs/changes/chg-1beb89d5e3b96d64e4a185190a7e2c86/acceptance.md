# Acceptance: Workspace TUI and vwt local file history

## VWT-LH-W1 — storage and CLI

- [ ] Check the open PROP-101 add-doc and parse its XML without changing the baseline. Verify every `[history]` default in LOCAL-HISTORY-STORE, the Git common directory and both non-Git paths, owner-only modes and shared operation IDs. Confirm no new third-party crates.
- [ ] Exercise simultaneous writers, a quarantined corrupt DB with visible recovery, pack batching, raw bypass at 90% and loose deletion storage at 1 MiB. Verify age and byte limits, binary-first eviction within the 25% cap, and that removing a label makes a pinned snapshot eligible again.
- [ ] Check every secret pattern, source exceptions and the broader cache, hydration and restore protections. Toggle Git-ignored capture without admitting secrets. Test UTF-16 BOMs, NUL either side of 8 KiB, text saves and binary deletes at and above 10 MiB, and no binary saves.
- [ ] Capture both CLI forms at 80 and 120 columns. Compare file timelines, show with and without diff, reversible restore, deleted with and without directory, label, purge, gc and status. Check JSON and NO_COLOR. Round-trip mixed EOL and encodings byte for byte.

## VWT-LH-W2 — mutations and recovery

- [ ] Run §8.2 acceptance across the mutation paths in intent.md. Compare clean markers with full dirty, untracked and conflicted snapshots. Follow lineage across relocate, promote and transfer. Verify hook labels.
- [ ] Interrupt writes and deletes at failpoints and restart. Every eligible deleted file must be recoverable; ENOSPC and read-only failures must report an error and leave originals intact.
- [ ] Verify rename to a secret stops capture, warns about earlier states and allows immediate purge. Inspect staging and scan unpacked packs, loose blobs and metadata for secret fixture contents: zero bytes.

## VWT-LH-W3 — editors, Files and release evidence

- [ ] Exercise typed reasons, raw bytes, source/destination paths and fallible begin, commit and abort through Source, Markdown and ExternalChange. Verify single-file capture before F4/F2 launch and after exit. Check labels, open/pre-overwrite capture and the help disclosure for shell:, Ctrl+O, -x and hooks.
- [ ] Capture Files at 80 and 120 columns. A mixed selection must trigger Modal::Danger before delete; cancellation leaves files intact. Verify durable capture before unlink, failure notification and the post-delete recovery command.
- [ ] Compare 10,000-file delete benchmarks before and after, record real-repository storage size and confirm unchanged Tier 1/2 latency. Fold and close only after all gates pass.
