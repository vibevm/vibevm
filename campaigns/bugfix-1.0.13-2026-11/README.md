# Bugfix 1.0.13 — fix what 1.0.12 got wrong, then release 1.0.13

Owner decisions, 2026-11-23:

- A mini-campaign fixes the bugs found while using 1.0.12 and ends with the
  1.0.13 release. **1.0.13 is released only on the owner's explicit command.**
- Every yes-or-no question is a vertical two-row list with a marker on the
  default; no letter answers, so the keyboard layout never matters. The
  install confirmation defaults to yes.
- `vibe prompt init` opts a project in to the system prompt and builds
  nothing.
- **All 35 fix entries of the UI audit go into 1.0.13.** The audit is
  [`UI-AUDIT-1.0.12.md`](UI-AUDIT-1.0.12.md): every terminal surface new or
  changed in 1.0.12 judged against PROP-067; 168 findings (77 ugly, 59
  inconsistent, 32 minor), cross-cutting patterns P1–P14 and fix entries
  F1–F35. F1 (refusal parsing) and F2 (the progress stream) go first because
  most other entries depend on them.
- **GitVerse releases accept archive types only.** Probed 2026-11-23 on
  `gitverse.ru/vibevm/vibevm`: `.zip .tar.gz .tgz .7z .xz .txt .md .pdf` are
  accepted, `.json .exe .sh .ps1 .cmd .bin` and extensionless names are
  refused (`VALIDATION_ERROR`), judged by the name alone. So 1.0.12 on
  GitVerse carries the five platform zips only. In 1.0.13
  `cargo xtask dist gitverse-publish` packs every non-archive asset
  (`DISTRIBUTIONS.json`, fragments, installers, bootstrap binaries) into one
  zip, and the GitVerse release source in `vibe self` reads it, so updating
  from GitVerse works from 1.0.13 on.
