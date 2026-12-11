# Scout 1 — package kinds, registry ownership, Spot access, portable archives

**Baseline:** worker checkout `f47aef82b`; static source audit only. No build, test, Telegram session, secret read, installation or checkout mutation. The acceptance target is `VISION.md:4–13`, not a description of shipped behavior. Paths below are relative to the pinned checkout. The final index gives exact physical lengths and matching source lines; a lexical hit (including a doctest, generated type or unrelated wire type) is **not** by itself a required edit.

## Findings that change the implementation plan

1. Remap is a precedent for routing a selected declarative package, **not** an existing general-purpose registration lifecycle. `vibe list -g` reads the user project's package lock, not the remap installation ledger. A repo package needs its own recorded installation and list integration.
2. There is **no `vibe-secrets::SecretId` in the current Spot import chain**. Encrypted key and optional invite go into one private JSON record; a plain private invite goes into a separate private file. The `local_locator_ref` argument is a locator string, not a second keyring ID. Forgetting the row cleans up neither. Installing an encrypted repository package must not leave the original access file in the general package store.
3. `.vibepkg` does not need another unpacker. Both archive decoders already yield a verified staging directory. Extract the shared admission step **and** dispatch the result by kind: the current Telegram `-g` branch always asks an app-specific converter for `[application]`.
4. A registry row's parser, writer, merge and backend opener are separate contracts. A field added only to the public Rust struct will not round-trip. A `Provider` enum variant alone can fall through to Git in both resolution and the TUI.

## 1. Closed kind inventory and the Remap comparison

**Compile-time closed matches.** `crates/vibe-core/src/package_ref/kind.rs:17–23,35,105,112–135,164–175` defines the closed register, spelling, fixed-size `ALL` and parser. Add `Repo`, `"repo"`, and the tenth member; keep the unknown-string error. Core-type exhaustive consumers: `crates/vibe-index/src/scanner/manifest.rs:25,77–88` (core → shared wire index kind); `crates/vibe-cli/src/commands/extensions.rs:349–362,384–395` (two separate matches: effective manifest kind and report package kind); `crates/vibe-doc/src/media/placeholder.rs:366,390–457` (give Repo a distinct glyph). No additional closed core-kind match was found in `xtask`. Do not add a catch-all. `crates/vibe-cli/src/commands/init/kinds.rs:26–32` already **has** a wildcard: add a real repo declaration scaffold. `crates/vibe-cli/src/commands/init/package.rs:35–41,86,287–295,421` already falls back to tool boot behavior; keep repo out of links, boot snippets and executable scaffold in both root and nested init. `crates/vibe-core/src/package_ref.rs:478–484` reuses kind parsing; a provider prefix is not a new spelling of a core kind. Disambiguate in request routing, not by accepting arbitrary core kinds.

**Wire and string copies are not core matches.** Canonical open index domain is `formats/vocabularies.json:2`; update it, `schemas/extensions_report.jtd.json:38,152`, `schemas/doc_manifest.jtd.json:74`, and both CLI tree schemas `crates/vibe-cli/resources/package-tree.schema.v1.json:52` and `package-tree.schema.v2.json:53`. Regenerate wire outputs rather than editing Rust under `generated` (see `conform.toml:266`). Update `crates/vibe-wire/src/behaviour/vocabularies.rs:16–46,69–80`, `crates/vibe-doc/src/manifest/card.rs:155–167`, `crates/vibe-wire/tests/open_vocabulary.rs:37–52`; maintain `Unknown` on the **open** wire type. `crates/vibe-wire/tests/vocabulary_parity.rs:178–265,269–325,326–439` inventories scanner arms, linked schemas, prompt order/set, help/prose, codegen fixtures, spec headings and the literal “nine” witness. Change the registered authority first (obtain the owner amendment for frozen spec surfaces); do not blindly patch generated boot output. Concrete Rust copies: `crates/vibe-core/src/error.rs:136,150`, `crates/vibe-core/src/package_ref/tests.rs:7–42,54–59`, `crates/vibe-cli/src/commands/init/prompts.rs:156`, `crates/vibe-cli/src/cli.rs:143`, `crates/vibe-cli/src/cli/init.rs:141`, `crates/vibe-cli/src/cli/pkg.rs:27`, `crates/vibe-cli/src/cli/pkg/discovery.rs:57`, `crates/vibe-index/src/cli/list.rs:28`, `crates/vibe-index/src/cli/search.rs:26`, `xtask/src/batch_review/refs.rs:27`, `xtask/src/codegen/vocabulary/tests.rs:19`. The parity test itself hard-codes “only nine” at line 408. Test the new kind rather than just changing a counter (`crates/vibe-cli/src/commands/init/root_role_tests.rs:206,229`; `crates/vibe-cli/tests/cli_init_kinds.rs:144,474`; `crates/vibe-core/src/manifest/configuration/tests.rs:178–182`). Do not change the pinned remap lock kind, wire unknown fixture, or comparisons that genuinely mean *only* Remap.

**What Remap actually does:**

| Stage | Current behavior | Difference required for Repo |
|---|---|---|
| Manifest | `crates/vibe-core/src/manifest/document/validation.rs:229` calls `validation/remap.rs:36–69,75–83,93–126`: validate rows on every manifest; Remap needs ≥1 row and explicitly checks 28 disallowed field presences. `crates/vibe-core/src/manifest/configuration/validate.rs:202` restricts effects; `configuration/request_local.rs:87–94` tests the data-only rule. | Add a sibling validator and `RepoDecl` with ≥1 valid entry; disallow executable/install/boot/extension/MCP/config effects and ambiguous or unused declarations. Prefer a positive allowed-table check at raw admission: a hand-maintained forbidden array is not automatically closed when fields are added (`crates/vibe-core/src/manifest/document.rs:277,314`). Recheck Remap when adding new manifest fields. |
| Global | `crates/vibe-cli/src/commands/global_mcp_dispatch.rs:91–133` claims all-remap non-MCP requests first; `commands/remap/packages/selection.rs:59–85` selects each manifest, returns no claim on a non-remap or failed probe. `commands/remap/packages.rs:154–188,220–242,277–309` admits the cached package, records pending offer/tree/source, does not apply the rows on install. | Classify a **verified selection once**, including file/message inputs; route Repo to enrollment, non-Repo to previous owners; fail mixed/conflicting destinations before any write. Do not copy Remap's pending-consent semantics or resolve a file operand again by package name. |
| Project | `crates/vibe-core/src/package_ref/kind.rs:90–101` describes home-only offers, not ordinary dependencies. Normal dispatch takes the project path at `crates/vibe-cli/src/commands/global_mcp_dispatch.rs:64–89`; special `[requires.remaps]` adoption follows at `:195–229`, with lock/source handling in `commands/remap/packages.rs:346–426` and preview `commands/install/preview.rs:308`. Explicit personal-project candidate refusal is `commands/personal.rs:317–319`. `crates/vibe-install/src/plan/prepare.rs:250` rejects `is_read_only()`, which means **Doc only** (`crates/vibe-core/src/package_ref/kind.rs:145–152`). No equivalent blanket `is_remap()` project rejection was found; do not report the documentation as proof that a bare positional project install fails. | Define plain-install scope explicitly. Recommended: direct `install ./repo.vibepkg` inside a project enrolls only in its project-local `registry.toml`; `-g` selects the user file. If policy is global-only, instead refuse before any mutation and name `-g`; never silently promote project/transitive dependencies to user-global authority. Pin scope/owner on uninstall. |
| List | `crates/vibe-cli/src/main.rs:272` → `commands/list.rs:21–38,108`: with `-g` opens `user::initialized_root()`, then `lockfile.packages`; not `lockfile.remaps` nor `remap/installed.json`. Dedicated listing: `crates/vibe-cli/tests/cli_remap_packages.rs:245–247,262`; installed-state paths `crates/vibe-core/src/remap/installed.rs:29–44`. | Join a scoped repo-install receipt with list rows (or deliberately publish an authoritative installed package row); one package with multiple registries is one installation. Support JSON, filtering, disabled registries and absent personal project; do not synthesize installs from alias strings. |
| Uninstall | `crates/vibe-cli/src/commands/global_mcp_dispatch.rs:236–265` dispatches both non-global fallback and global remap removal; `commands/remap/uninstall.rs:30–72,77–125,136–159` checks installed identity, computes orphan/surviving providers, optionally preserves rows in local settings, clears ledger/index/tree. | Remove exactly the receipt's owned rows and **only orphaned, proved-owned** secrets; do not delete remote chats, shared accounts, unrelated mirrors or manually configured entries. No remap keep/drop prompt should be inherited. |

## 2. Registry schema, provenance and provider rows

`crates/vibe-core/src/manifest/project.rs:203–257` derives serde with `try_from`/`into = registry_spot::Raw`. **Not** `deny_unknown_fields` on this public struct: the private raw struct **does** deny unknowns in `crates/vibe-core/src/manifest/project/spot.rs:4–41`. Its conversions at `:52–109,111–142` distinguish Spot (no legacy fields, raw carrier/key exclusivity, requires `registry.url`) from other types (require nonempty top-level URL, forbid nested Spot fields); URL-less Spot serialization is intentional. `crates/vibe-core/src/manifest/project/registry_type.rs:34–76,84–115,156–165,204–236` owns the six types, case-insensitive parse, lowercase write, URL inference, `is_git`, defaults and checked localdir. Ordinary monorepos use `monorepo`, not `github`/`gitverse` plus a flag; those two are per-package hosted layouts. Keep explicit/omitted auth distinct and preserve `index_url`, including `"none"`.

**Recommended change:** add typed/common `provided_by: Option<ExactPackageOwner>` (or validated `Option<String>`) to RegistrySection AND Raw; serde default + skip-None on Raw; copy both directions, default absent in constructors. Exact canonical `group/name@version` (no range, no kind prefix); derive from the verified selected manifest, never trust an archive-supplied ownership marker. Keep typed `Option<ProviderRegistryConfig>` in memory, explicit `provider_id`, `namespace_group`, `provider_package` fields in Raw. Add explicit `RegistryType::Provider` and a third conversion branch; require the three validated provider fields and installation ownership for managed rows, reject Git/Spot-only fields, reject provider-only keys on other types, never infer provider from a URL. Define `provider_package` unambiguously (e.g. installed app's exact coordinate, equal to provided_by for automatically registered provider apps); enforce unique provider IDs/namespace collision policy. Don't serialize a fake URL. `RegistrySection::new`, `new_spot`, a new `new_provider`, and all struct literals need review (appendix R). Old binaries reject these rows; “backward-compatible” means **new reader reads old files**, not bidirectional compatibility with old executables.

**Round-trip and scope:** `crates/vibe-core/src/global_registry.rs:39–58,65–104` is strict at the top level, loads the typed rows and preserves existing text with `toml_preserve::render_preserving`, then uses `std::fs::write` (not a transaction). `crates/vibe-core/src/toml_preserve.rs:51–76,145–188` preserves unchanged tables and decor, matches equal array rows before in-place patch, has full-render fallback; load and reject malformed input before writing. `crates/vibe-core/src/global_registry/source.rs:53–80,107,138–153` separates lazy policy/site/catalog; don't force backend/provider startup in a policy read. `global_registry.rs:331–342` delegates to `global_registry/layers.rs:187–235,247–253`: local > project > user > site, first alias wins, whole rows cloned, mirrors concatenate, overrides dedupe. Ownership is not a precedence key. Mutate the **chosen physical layer**, not its effective merged clone. Extend the all-type fixture `layers.rs:354–369`. `global_registry.rs:281–287,364–382` tests URL locality, not backend capability; don't treat URL-less providers as implicitly offline-safe. Use explicit offline behavior.

**Consumers:** `crates/vibe-cli/src/commands/registry/config/add.rs:94–107` constructs a legacy row; keep hand-added rows unowned. `config/scope.rs:105–115,144–152` writes either project manifest or scoped config. `config/remove.rs:41–86` already guards mirrors; use/extend those policies on managed removal and don't let generic removal orphan owned credentials. `config/list.rs:173–194`, `config/mod.rs:86–106` assume a host/org; render provider ID/namespace/owner without Git parsing. `crates/vibe-registry/src/multi_registry_resolver/catalog.rs:185–233,397–439,493–519` splits enabled policy then opens sources; insert explicit Provider before Git handling and index selection. `source.rs:31–43,226–272`, `walk.rs:90,294–306`, `walk/manifest.rs:192,208`, `dispatch.rs:221,313,359`, `refresh.rs:79`, `retained.rs:56`, `mod.rs:483`, `source_candidates/capture.rs:129` are backend dispatch sites, **not PackageKind matches**. Do not route a provider to `git clone`, hosting API, Telegram or index probing. Preserve existing Git `index_url` resolution. `crates/vibe-cli/src/commands/search.rs:254` also differentiates Spot. Audit positive `is_git()` and explicitly handle/decline Provider in `commands/registry/publish.rs:158–195`, `commands/registry/mirror/org_api.rs:179–194`, `commands/tg_spot/copy.rs:117`, `crates/vibe-registry/src/git_failure/roster.rs:141–149`, and both self-report conversions `crates/vibe-cli/src/commands/vvm/site/view.rs:304–309`, `commands/vvm/site/report/effective.rs:203–208` (update canonical `schemas/self_apply_report.jtd.json:422`).

**TUI:** `crates/vibe-cli/src/commands/workspace_tui/repos/data.rs:11–38,89–106,244–305` currently classifies all other types as Git. Add a Provider badge/model, safe identifier and provenance, and explicit local-only/cached inventory preview; keep Git/Local/Embedded and Spot raw/plain/encrypted apart. `repos/preview_data.rs:22,89,100`, `repos/mod.rs:461–464`, `repos/index.rs:204–212`, `repos/profile_flow.rs:227–228` need distinct action gating. Painting a repo card must not run a provider process or display an invite/access-file location.

## 3. Spot enrollment, credential custody and removal

- Encrypted: CLI `crates/vibe-cli/src/commands/tg_spot.rs:295` → `crates/vibe-registry/src/spot/manager/import.rs:52–102` rejects offline, reads local JSON/ZIP or authenticated message, pins requested account. `spot/access_source.rs:15–28,63–79,93–148` bounds size (2 MiB), parses/validates, checks message identity/size. `crates/vibe-core/src/spot/access.rs:32–55,74–100,121–142` types/redacts/validates protocol and key. `manager/import.rs:116–151` connects with join consent and verifies the expected repo head using decoded key **before** `:153–161` stores and inserts. This is admission, not creation.
- `crates/vibe-registry/src/spot/accounts/access_ops.rs:124–161` normalizes private endpoints/invite, then `:66–89` validates exactly 32 decoded bytes, generates `spotkey…` handle, stores `{key_ref,repo_id,key_b64,invite}`. `accounts/store.rs:58–83,103–105,223–242` persists private JSON at `<settings>/tg/private/keys/<key_ref>.json` and reads it back; **not the generic keyring**. `crates/vibe-core/src/spot/access.rs:144–179` substitutes the local locator for private endpoints and emits only key_ref (and safe endpoints) in the row; `crates/vibe-registry/src/spot/route.rs:437` builds the `spot://telegram/<repo_id>` locator. The argument `local_locator_ref` is neither an existing registry field nor a `SecretId`.
- Plain: CLI `commands/tg_spot.rs:177` → `crates/vibe-registry/src/spot/manager/plain.rs:96–151` authenticates, obtains consent, discovers plain/raw head and refuses encrypted head without an access file; `:152–180` uses a public URL/private-ID URL, or privately stores the invite then uses an opaque locator, `key_ref=None`. `accounts/store.rs:200–221` stores the latter at `<settings>/tg/private/locators/<alias>/<repo_id>`. Consumers: `spot/catalog/backend.rs:153–206` reads key record or plain invite by alias/repo; `accounts/store.rs:245–285` message lookup scans private key records. Any migration must support these readers, export and maintenance, not just change the writer.
- `commands/tg_spot_create.rs:54–85` and `manager/repo_ops.rs:268–295` **create remote state** before enrollment. Never call them to install a package offering an existing repository. `manager/repo_ops.rs:196–205` checks alias collision only when saving; encrypted secret creation at `manager/import.rs:153` and plain invite creation at `manager/plain.rs:159` occur before this final insertion. Preflight *all* aliases and stage writes; collision/save failure can otherwise strand a record (or overwrite a plain locator).
- `commands/tg_spot.rs:359` → `manager/repo_ops.rs:253–262` only filters `(Spot, alias)` and saves; no account layout/keyring argument. `accounts/store.rs:291–296` has a legacy key-record deleter, not called by forget. Plain locator also survives. Don't fix by unconditionally deleting an ID/path from TOML. `crates/vibe-secrets/src/lib.rs:1,214,334` describes a protected **plaintext-at-rest** generic store; `src/roster.rs:35–65,101–107` currently inventories only `ai`, rejects unknown participants, checks revisions/consumers for removal; `src/references.rs:224–268` also has AI-only admission. A new named, inventoried Spot/repo consumer or coordinated equivalent is prerequisite to safe generic GC. Existing private files need a deliberate compatibility/migration path; never reinterpret an old `spotkey…` as a UUID or delete a Telegram login/session.

**Proposed exact boundary** (new Rust APIs, not symbols in this revision):

```rust
pub fn enroll_repo_package(
    ctx: &mut RepoEnrollmentContext<'_>, scope: RegistryWriteScope,
    package: &VerifiedRepoPackage<'_>, access: &mut dyn RepoAccessInput,
) -> Result<RepoInstallReceipt, RepoInstallError>;
pub fn uninstall_repo_package(
    ctx: &mut RepoEnrollmentContext<'_>, scope: RegistryWriteScope,
    owner: &ExactPackageOwner,
) -> Result<RepoRemovalReport, RepoInstallError>;
```

`VerifiedRepoPackage` is constructed from one admitted `CachedPackage`/verified manifest **only after checking kind**, with typed `Git(RegistrySection)`, `SpotPlain { alias, expected_repo_id, locator }`, `SpotEncrypted { alias, expected_repo_id, access_selector }` declarations. Git needs no Telegram credentials/session. Context injects physical layer/writer, ownership ledger, credential store and inventory, optional Spot account/transport/login/consent/offline capabilities; an ordinary local uninstall needs no remote authority. `RepoAccessInput` resolves an **explicit operator-authorized** sidecar, keyring reference or capability-bearing access message, not an arbitrary package-supplied filesystem path. Refactor existing import/plain into prepare/verify and commit, rather than calling row-writing helpers once per entry then restamping. Derive owner from manifest and validate expected identity. Journal owned versus borrowed SecretIds, row aliases/identities/digests, scope and version; lock + compare-and-swap config/receipt, publish atomically and recover interrupted transactions. Preserve disabled state and manual edits on upgrade or report explicit conflict; never delete someone else's alias on uninstall. Unpublish rows first, then coordinated orphan GC, retaining pending cleanup for retry; missing/stale/foreign references fail closed. Unmanaged manual `provided_by` text alone is **not** authority for deletion. Do not touch remote repo/head/messages. For noninteractive join, honor existing consent rules.

**Secret-bearing archives require a separate decision.** A clear `vibe-spot-access/1` inside a normal package goes to staging, immutable store, cache, potentially project materialization and the distributed archive itself. Marking TOML `key_ref` later does not satisfy keyring-only installation. Recommended first version: archive carries only an expected repo ID and non-secret access selector; operator provides separate private access document or consented, access-controlled message at install. If a truly self-contained secret-carrying artifact is mandated, design recipient-sealed, separately admitted secret envelope and a public cacheable package tree with separate digests; never silently strip bytes from a verified tree or call ZIP encryption. A shareable plaintext access artifact is itself a bearer credential even if installed state is clean.

## 4. Universal archive: exact proposed pipeline

**What exists.** `crates/vibe-registry/src/spot/wire/archive.rs:54–110,322–387` packs sorted paths/executable flags/bytes; deterministic gzip and tar metadata; `pack_package_dir` checks the manifest *exists*, not that it parses as a package. `spot/wire/raw.rs:14–44` checks package manifest and builds ZIP with fixed timestamp, compression and permissions. Canonical **tree** SHA is not the compressed-file digest. Tar `archive.rs:121–236` and ZIP `:401–478` extract to fresh staging with path/type, duplicate/collision, per-member and expanded size constraints; `:238–291` parses root manifest, checks optional coordinate/hash and calculates canonical hash. `:375–385` has platform-specific executable-bit handling; test Windows, do not promise cross-OS executable round-trips without a witness.

**Message path.** `crates/vibe-cli/src/commands/global_mcp_dispatch.rs:46–52` selects TG before ordinary destinations; `commands/tg_share_install.rs:10–43,52–75` rejects mixed/conflicting inputs, gets account/transport, calls `fetch_package_with_access_source`. `crates/vibe-registry/src/spot/share_link.rs:250–291,322–366,368–413` admits/pins link and attachment size, binds access to peer/suite, decodes multipart Spot PNG or sniffs gzip/ZIP and yields `{stage,manifest,canonical_url}`. Its `into_store` **lives in** `crates/vibe-registry/src/multi_registry_resolver/spot_source.rs:496–517`; computes `sha256:<tree hash>` from stage, calls `store_verified` `:444–493` with alias None/refresh false, checks stage and actual destination before returning `CachedPackage` (including reuse/provenance). `crates/vibe-registry/src/store.rs:79–89,353–365`: machine store keyed by group/name/version, not a free-standing digest-keyed blob store; same coordinate/different digest must fail, not overwrite. `tg_share_install.rs:63–75` rewrites spelling to `group/name@=version`; global uses `vibe_app::ResolvedPackage::from_cached` → `global::install_with_selected`; project constructs `LockedPackage` (kind, content_hash, source_url, `source_kind=registry`), sets `message_pin`, calls `install::run_direct`. Global conversion requires `[application]` (`crates/vibe-app/src/resolve.rs:421–442,449–473`); **not universal for non-app packages**. `crates/vibe-cli/src/commands/install/resolver/port.rs:148–163` replaces the held coordinate with the pin; `commands/install/refresh.rs:38` skips ordinary refresh. Offline verification switches between incompatible hash recipes by locator (`crates/vibe-registry/src/multi_registry_resolver/offline.rs:174–204`); message-only no-update checks live in `locked/explicit.rs:88–99`, `crates/vibe-cli/src/commands/app/global/refresh.rs:61–63,113` and `global/sources.rs:127–129`.

**Design:**

1. Define `.vibepkg` v1 as a deterministic, unwrapped root-layout tar.gz, with exactly one package root containing `vibe.toml`; no new network protocol or proprietary header needed. `vibe pkg pack DIR --output OUT.vibepkg` validates the manifest/coordinate and lawful kind, selects an explicit publishable tree, uses `pack_package_dir`, self-decodes, verifies identity/tree digest, then atomically publishes outside input. Refuse existing destination unless explicit replacement. No `.git`, untracked credentials, `.vibe`, build output or access JSON as a consequence of recursively packing a checkout (`archive.rs:327–356` walks all input files); require a clean staging/input policy, do not depend on filename denylisting as a secret guarantee. `vibe registry spot export-package ALIAS GROUP/NAME@=V --output OUT` obtains the actual verified selected version via existing Spot acquisition, checks coordinate and expected catalog hash, then calls the same packer; no chat post, head change or `export-access`. CLI: `crates/vibe-cli/src/cli/command.rs:98–100` is **already** `vibe package` lifecycle, not `vibe pkg pack`; add separate `Pkg` group; `cli/registry.rs:41–46`, `commands/registry/mod.rs:49`, `cli/tg.rs:136,179–188,221–224,497–504` identify the existing Spot group/share/access/materialization surfaces.
2. Select exactly one explicit file argument before name/git/Telegram classification. Open once (regular bounded input, no special file/symlink surprises), sniff magic, not user-controlled filename alone. `.vibepkg` must be its declared canonical format; `.tar.gz`/`.zip` compatibility use the same verified decoders. No Telegram account, network or implicit unpack in CWD. Extract a shared `admit_archive(stage: VerifiedPackageStage, origin: DirectPackageOrigin, store: &Path) -> Result<CachedPackage, RegistryError>` from `spot_source.rs:496–517`. `DirectPackageOrigin::{TelegramMessage,LocalArchive}` is typed; file-derived pins should have unambiguous immutable provenance, e.g. digest-based `vibepkg:sha256:<archive-bytes-digest>` plus the existing verified tree digest. No absolute private path in shared locks; no invented `t.me` or Git identity. Distinguish archive transport digest and verified content digest; absent external signature/hash this establishes self-consistency, **not publisher authenticity**.
3. Feed cached package to shared kind/scope placement. App globals use selected-app API; Repo enrolls; allow other lawful global owners (including dedicated Remap owner) to take the exact selected package or give an explicit unsupported-placement error, never run it as an app or fetch by name again. For ordinary project packages use a typed direct-source pin via the existing port/`run_direct` owner, preserving stop/plan/offline semantics; handle Repo before materialization. Add archive-aware replay, offline hash verification, and immutable no-update handling alongside the existing message cases. Pin reachability: if the store entry is missing, require resupply of matching archive, do not silently use the same coordinate from a registry. `--plan-only` must not modify the real store, keyring or config.

## 5. Conformance constraints

`conform.toml:15–29` sets 600 physical lines and CLI cell construction gate (`crates/vibe-cli/src/registry.rs`). Packet is stricter: keep touched product modules **below** 600; extract new behavior if baseline ≥480. `conform.toml:54–103,103–121,122–131,254–266` names gated crates, public-doctest scope, ambient-input exceptions, generated exemptions. Don't add ambient home/network/keyring reads in the domain model. `crates/vibe-package-source/src/fence_tests.rs:17–62` compares **all** normal dependencies to an exact set and explicitly bans CLI/MCP/LLM/publish/UI/HTTP edges. `:92–145` fences constructor spellings to `cells.rs` in production and asserts each sanctioned spelling remains present. Keep the low-level archive/store verifier in registry, declarative types in core, credentials behind an injected capability; only composition/CLI selects execution. Don't add `vibe-secrets`, provider runtime, clap or reqwest directly to package-source to make a convenience path compile. `crates/vibe-cli/src/composition/transfers/coverage_tests.rs:185–218,255–305,307–324,357–390` scans non-excluded sources for Git/HTTP download sites; each is wrapped or has an exact `(path,reader)` reason, stale exemptions fail, particular download sites must be wrapped. Local pack/unpack needs no exemption. Reuse TG/registry acquisition for remote export; don't add a second HTTP/Git downloader. Moved reader bodies must still be covered.

## 6. Mode 3 witnesses (proposed, not executed)

| Witness | Observable result |
|---|---|
| Closed vs open kind | Round-trip Repo in CLI/core/index/docs/report; unknown core value rejected, unknown future index kind preserved; both init forms create a valid non-executable repo. Inject a boot snippet, installer, binary, extension or config effect: parse/admission fails before any process or registry write. |
| Layered TOML | Golden mixed config with comments, disabled GitHub/GitVerse per-package, monorepo + custom index URL / `none`, localdir, plain/raw/encrypted Spot, managed provider. Assert unrelated row bytes/order and omitted auth unchanged after add/remove; reject provider metadata on Git/Spot and vice versa, unknown keys and spoofed ownership. Four-layer alias shadowing: uninstall from one layer leaves the others untouched. |
| Git repo install/list/remove | Install a two-row ordinary repo package, no Telegram/account access. One `list -g --kind repo` entry with exact owner/version; two attributed rows participate only when enabled. Duplicate/reinstall is idempotent; same alias different owner is refused with unchanged files. Upgrade removes obsolete owned rows; user-edited row triggers conflict, version-A uninstall cannot remove B. Project path never writes user config without explicit policy. |
| Plain/encrypted Spot matrix | Fake transport: public, private invite, raw, encrypted access JSON/ZIP/message; verify expected head and account, imported key reopens catalog after restart. Wrong key/peer/repo, denied consent, pending join, offline, or existing alias leaves zero new rows/secret IDs. Encrypted rows contain only safe references; plain private invite has no decryption key. No raw bearer in registry, CAS, receipt, locks, output, or JSON diagnostics. No creation/publish call on install. |
| Removal/failure recovery | Two owners/rows reference same secret, plus manual reference and an unrelated login. Removing one owner preserves shared/borrowed IDs; removing final owned reference deletes only the owned value. Legacy records/job retries remain readable. Crash/fail between secret create, row publish, receipt and GC, plus concurrent add/disable: no lost unrelated edit, no published broken binding, retriable cleanup, no remote delete. Test failure to enumerate references is retention, not deletion. |
| Portable archive and parity | Pack same tree twice after changing mtimes and creation order; archive bytes and tree digest identical on same platform; changed file or exec bit changes digest. Test ZIP/tar hashes and exec bits on Unix/Windows. Local and Telegram ingress of same app/ordinary/repo tree yield same content hash/placement and distinct truthful origins. Assert existing different-hash coordinate never overwritten, tampered store rejected on offline replay. Archive-only offline install makes no TG/Git/HTTP calls; update reports no update channel, missing pin asks for resupply. |
| Archive and preview refusal | Non-package, missing manifest, malformed/truncated/oversize input, unsafe members/name collisions, unexpected wrapper, mixed operands/source flags, unavailable key: no store/config/keyring/placement mutation. Remote export and local pack produce the same bytes from the same verified tree. Plan-only never enrolls. |
| Provider/TUI regression | Disabled provider never invoked; prefix resolves only that provider, unqualified requests follow effective-order rules. Repo/card/list render actionable provider identity and owner without Git API, process execution or secret exposure. Existing local, Git and all Spot classes/controls retain semantics. |

## Physical inventory and line index

The tables below are generated from the pinned working tree with `rg` and physical `wc -l`. K includes every Rust source line matching the substring `PackageKind` (so aliases such as `CorePackageKind` are included), from `crates/**` and `xtask/**`, including generated models, doc examples, and tests. R additionally indexes registry struct literals/definitions and registry-type/backend/GUI control sites. S adds the explicitly traced surfaces and literal-vocabulary witnesses. These are deliberately **supersets**: an isolated fixture, generated file, generic reader, or remap-only check is a reference, not a directive to edit it. A line with multiple occurrences is indexed once. `split if touched` is a planning instruction, not a request to split read-only/generated fixtures. New modules have no baseline count.

**Coverage:** 293 Rust files contain `PackageKind` (1144 matching lines); 452 distinct Rust files in the union. Physical newlines, not logical SLOC. Non-Rust authorities are separately counted below.

| File | `wc -l` | Budget if touched | K: kind lines | R: registry lines |
|---|---:|---|---|---|
| `crates/vibe-agent-projection/src/pkgskill/projection.rs` | 550 | **split if touched** | 18, 78, 86 | — |
| `crates/vibe-agent-projection/src/pkgskill/projection/binding/tests.rs` | 380 | — | 5, 15 | — |
| `crates/vibe-agent-projection/src/pkgskill/projection/documentation.rs` | 149 | — | 15, 56 | — |
| `crates/vibe-agent-projection/src/pkgskill/receipt/tests.rs` | 476 | — | 8, 30 | — |
| `crates/vibe-app/src/operations/recommends.rs` | 393 | — | 132 | — |
| `crates/vibe-app/src/resolve.rs` | 587 | **split if touched** | 30, 542 | — |
| `crates/vibe-check/src/checks/boot_directory.rs` | 248 | — | 37 | — |
| `crates/vibe-check/src/checks/doc_package_contract.rs` | 322 | — | 32, 228 | — |
| `crates/vibe-check/src/checks/doc_translation.rs` | 302 | — | 213 | — |
| `crates/vibe-cli/src/cli.rs` | 487 | **split if touched** | — | — |
| `crates/vibe-cli/src/cli/command.rs` | 522 | **split if touched** | — | — |
| `crates/vibe-cli/src/cli/init.rs` | 274 | — | — | — |
| `crates/vibe-cli/src/cli/pkg.rs` | 596 | **split if touched** | — | — |
| `crates/vibe-cli/src/cli/pkg/discovery.rs` | 105 | — | — | — |
| `crates/vibe-cli/src/cli/registry.rs` | 582 | **split if touched** | — | — |
| `crates/vibe-cli/src/cli/tg.rs` | 578 | **split if touched** | — | — |
| `crates/vibe-cli/src/command_progress.rs` | 529 | **split if touched** | — | — |
| `crates/vibe-cli/src/commands/app/global/refresh.rs` | 199 | — | — | — |
| `crates/vibe-cli/src/commands/app/global/sources.rs` | 265 | — | — | — |
| `crates/vibe-cli/src/commands/app/project.rs` | 585 | **split if touched** | 19, 475, 536, 543 | — |
| `crates/vibe-cli/src/commands/bin.rs` | 356 | — | 186 | — |
| `crates/vibe-cli/src/commands/cache/add.rs` | 502 | **split if touched** | 265 | — |
| `crates/vibe-cli/src/commands/extensions.rs` | 495 | **split if touched** | 24, 350, 351, 352, 353, 354, 355, 356, 357, 361, 384, 386, 387, 388, 389, 390, 391, 392, 393, 394 | — |
| `crates/vibe-cli/src/commands/extensions_analyze/tests.rs` | 259 | — | 12, 61 | — |
| `crates/vibe-cli/src/commands/global_mcp_dispatch.rs` | 368 | — | — | — |
| `crates/vibe-cli/src/commands/init/app.rs` | 314 | — | 14, 77, 80, 296 | — |
| `crates/vibe-cli/src/commands/init/doc/tests.rs` | 326 | — | 11, 55 | — |
| `crates/vibe-cli/src/commands/init/from_flow.rs` | 180 | — | 10, 70 | — |
| `crates/vibe-cli/src/commands/init/kinds.rs` | 167 | — | 17, 26, 28, 29, 30, 45, 58 | — |
| `crates/vibe-cli/src/commands/init/mod.rs` | 572 | **split if touched** | 411, 433 | 517 |
| `crates/vibe-cli/src/commands/init/package.rs` | 458 | — | 11, 23, 25, 26, 35, 37, 38, 39, 46, 78, 86, 231, 246, 289, 346, 383, 387, 407, 421 | — |
| `crates/vibe-cli/src/commands/init/prompts.rs` | 212 | — | 7, 148, 153, 167 | — |
| `crates/vibe-cli/src/commands/init/root_role.rs` | 433 | — | 12, 241, 283 | — |
| `crates/vibe-cli/src/commands/init/root_role_tests.rs` | 296 | — | 97, 162, 181, 198, 199, 200, 201, 202, 203, 204, 205, 206, 225, 229, 239, 270 | — |
| `crates/vibe-cli/src/commands/install/closure_diff.rs` | 470 | — | 280 | — |
| `crates/vibe-cli/src/commands/install/mod.rs` | 81 | — | — | — |
| `crates/vibe-cli/src/commands/install/preview.rs` | 345 | — | — | — |
| `crates/vibe-cli/src/commands/install/refresh.rs` | 116 | — | — | — |
| `crates/vibe-cli/src/commands/install/resolver/port.rs` | 245 | — | — | — |
| `crates/vibe-cli/src/commands/list.rs` | 350 | — | 14, 31 | — |
| `crates/vibe-cli/src/commands/personal.rs` | 554 | **split if touched** | 317 | — |
| `crates/vibe-cli/src/commands/progress/grounding.rs` | 451 | — | 66 | — |
| `crates/vibe-cli/src/commands/progress/grounding/sources.rs` | 374 | — | 349 | — |
| `crates/vibe-cli/src/commands/progress/grounding/sources/installed.rs` | 271 | — | 188 | — |
| `crates/vibe-cli/src/commands/registry/alias.rs` | 437 | — | — | 235, 238 |
| `crates/vibe-cli/src/commands/registry/compat.rs` | 65 | — | — | 44 |
| `crates/vibe-cli/src/commands/registry/config/add.rs` | 203 | — | — | 94, 107 |
| `crates/vibe-cli/src/commands/registry/config/list.rs` | 266 | — | — | — |
| `crates/vibe-cli/src/commands/registry/config/list/view.rs` | 245 | — | — | — |
| `crates/vibe-cli/src/commands/registry/config/mirror.rs` | 166 | — | — | — |
| `crates/vibe-cli/src/commands/registry/config/mod.rs` | 138 | — | — | 89, 92, 93, 103 |
| `crates/vibe-cli/src/commands/registry/config/remove.rs` | 173 | — | — | — |
| `crates/vibe-cli/src/commands/registry/config/scope.rs` | 167 | — | — | — |
| `crates/vibe-cli/src/commands/registry/config/test.rs` | 424 | — | — | 139, 155 |
| `crates/vibe-cli/src/commands/registry/config/test/view.rs` | 92 | — | — | — |
| `crates/vibe-cli/src/commands/registry/config/tests.rs` | 48 | — | — | — |
| `crates/vibe-cli/src/commands/registry/layout_root.rs` | 183 | — | — | 40, 54, 75 |
| `crates/vibe-cli/src/commands/registry/mirror/org_api.rs` | 524 | **split if touched** | — | 187, 188, 189, 190, 191, 192, 427 |
| `crates/vibe-cli/src/commands/registry/mirror/org_api/naming.rs` | 171 | — | 15, 69, 122, 129, 137, 144, 152, 159, 166 | — |
| `crates/vibe-cli/src/commands/registry/mirror/plan.rs` | 332 | — | 228, 249 | — |
| `crates/vibe-cli/src/commands/registry/mirror/source.rs` | 554 | **split if touched** | — | 89, 532 |
| `crates/vibe-cli/src/commands/registry/mirror/target.rs` | 205 | — | — | 48, 58 |
| `crates/vibe-cli/src/commands/registry/mod.rs` | 168 | — | — | — |
| `crates/vibe-cli/src/commands/registry/publish.rs` | 599 | **split if touched** | — | 159, 172, 179, 185, 188, 194 |
| `crates/vibe-cli/src/commands/registry/sync_home.rs` | 237 | — | — | 165 |
| `crates/vibe-cli/src/commands/reinstall/inputs.rs` | 172 | — | 19, 38 | — |
| `crates/vibe-cli/src/commands/remap.rs` | 475 | — | — | — |
| `crates/vibe-cli/src/commands/remap/bind_source.rs` | 138 | — | 72 | — |
| `crates/vibe-cli/src/commands/remap/packages.rs` | 565 | **split if touched** | 21, 225 | — |
| `crates/vibe-cli/src/commands/remap/packages/preview.rs` | 160 | — | 35, 75, 141 | — |
| `crates/vibe-cli/src/commands/remap/packages/selection.rs` | 88 | — | 72 | — |
| `crates/vibe-cli/src/commands/remap/preview.rs` | 161 | — | 44 | — |
| `crates/vibe-cli/src/commands/remap/uninstall.rs` | 225 | — | — | — |
| `crates/vibe-cli/src/commands/search.rs` | 585 | **split if touched** | 28, 194, 197 | 254 |
| `crates/vibe-cli/src/commands/search/layout.rs` | 83 | — | 7, 33, 39 | 55 |
| `crates/vibe-cli/src/commands/search/purl.rs` | 270 | — | 12, 61 | — |
| `crates/vibe-cli/src/commands/search/spot_local.rs` | 129 | — | 8, 12, 81, 105 | 71 |
| `crates/vibe-cli/src/commands/search/support.rs` | 191 | — | 85, 164 | — |
| `crates/vibe-cli/src/commands/show/effective/read.rs` | 584 | **split if touched** | 238, 371 | — |
| `crates/vibe-cli/src/commands/specmap.rs` | 484 | **split if touched** | 31, 117 | — |
| `crates/vibe-cli/src/commands/tg_share_install.rs` | 76 | — | — | — |
| `crates/vibe-cli/src/commands/tg_spot.rs` | 528 | **split if touched** | — | 99 |
| `crates/vibe-cli/src/commands/tg_spot/copy.rs` | 307 | — | — | 117, 145, 213, 224 |
| `crates/vibe-cli/src/commands/tg_spot_create.rs` | 204 | — | — | — |
| `crates/vibe-cli/src/commands/tg_spot_search.rs` | 125 | — | — | 65 |
| `crates/vibe-cli/src/commands/tg_spot_share.rs` | 187 | — | 157 | — |
| `crates/vibe-cli/src/commands/uninstall.rs` | 278 | — | — | — |
| `crates/vibe-cli/src/commands/update/review/set.rs` | 334 | — | 100 | — |
| `crates/vibe-cli/src/commands/vvm/site/report/effective.rs` | 300 | — | — | 203, 204, 205, 206, 207, 208, 251, 258 |
| `crates/vibe-cli/src/commands/vvm/site/view.rs` | 361 | — | — | 304, 305, 306, 307, 308, 309 |
| `crates/vibe-cli/src/commands/workspace/tests.rs` | 341 | — | 172, 173, 174, 175 | — |
| `crates/vibe-cli/src/commands/workspace_tui/contrib/deploy/targets.rs` | 98 | — | — | 15, 23, 45, 91 |
| `crates/vibe-cli/src/commands/workspace_tui/contrib/deploy/tests.rs` | 151 | — | — | 67 |
| `crates/vibe-cli/src/commands/workspace_tui/repos/browser_tests.rs` | 143 | — | — | 8 |
| `crates/vibe-cli/src/commands/workspace_tui/repos/cherry_pick.rs` | 515 | **split if touched** | — | 125, 226, 227, 228, 229, 230, 252 |
| `crates/vibe-cli/src/commands/workspace_tui/repos/cherry_pick_tests.rs` | 251 | — | — | 44, 53, 143 |
| `crates/vibe-cli/src/commands/workspace_tui/repos/data.rs` | 489 | **split if touched** | — | 89, 90, 91, 92, 93, 99, 105, 171, 207, 244, 291, 305, 475 |
| `crates/vibe-cli/src/commands/workspace_tui/repos/executor/identity.rs` | 103 | — | — | 22, 54 |
| `crates/vibe-cli/src/commands/workspace_tui/repos/executor/repo_batch_tests.rs` | 112 | — | — | 6 |
| `crates/vibe-cli/src/commands/workspace_tui/repos/index.rs` | 376 | — | — | 119, 204, 205, 206, 211, 212 |
| `crates/vibe-cli/src/commands/workspace_tui/repos/index_tests.rs` | 171 | — | — | 8 |
| `crates/vibe-cli/src/commands/workspace_tui/repos/local_jump.rs` | 105 | — | — | 90, 91, 92, 93 |
| `crates/vibe-cli/src/commands/workspace_tui/repos/mod.rs` | 564 | **split if touched** | — | 461, 464, 512 |
| `crates/vibe-cli/src/commands/workspace_tui/repos/package_card.rs` | 471 | — | — | 82, 83, 84 |
| `crates/vibe-cli/src/commands/workspace_tui/repos/package_card_batch.rs` | 167 | — | — | 41, 50 |
| `crates/vibe-cli/src/commands/workspace_tui/repos/package_card_tests.rs` | 336 | — | — | 9, 125, 180 |
| `crates/vibe-cli/src/commands/workspace_tui/repos/preview.rs` | 274 | — | — | 186, 187, 188 |
| `crates/vibe-cli/src/commands/workspace_tui/repos/preview_data.rs` | 217 | — | — | 22, 89, 100, 167 |
| `crates/vibe-cli/src/commands/workspace_tui/repos/preview_flow_tests.rs` | 102 | — | — | 39, 91 |
| `crates/vibe-cli/src/commands/workspace_tui/repos/profile_flow.rs` | 322 | — | — | 227, 228 |
| `crates/vibe-cli/src/commands/workspace_tui/repos/render.rs` | 369 | — | — | 141 |
| `crates/vibe-cli/src/commands/workspace_tui/repos/repo_card_data.rs` | 97 | — | — | 43, 44 |
| `crates/vibe-cli/src/commands/workspace_tui/repos/repo_card_render.rs` | 318 | — | — | 91 |
| `crates/vibe-cli/src/commands/workspace_tui/repos/repo_card_tests.rs` | 112 | — | — | 6 |
| `crates/vibe-cli/src/commands/workspace_tui/repos/transport.rs` | 43 | — | — | 13 |
| `crates/vibe-cli/src/commands/workspace_tui/repos/transport_tests.rs` | 88 | — | — | 36, 37, 38, 66 |
| `crates/vibe-cli/src/commands/workspace_tui/tg/data.rs` | 257 | — | — | 110 |
| `crates/vibe-cli/src/composition/transfers/coverage_tests.rs` | 391 | — | — | — |
| `crates/vibe-cli/src/exit_code.rs` | 246 | — | 227, 228, 240, 241 | — |
| `crates/vibe-cli/src/main.rs` | 594 | **split if touched** | — | — |
| `crates/vibe-cli/src/registry.rs` | 43 | — | — | — |
| `crates/vibe-cli/tests/cli_common_package_optional/default_review.rs` | 11251 | **split if touched** | 2054, 2114, 2519, 3042, 4528, 4539, 4581, 5719, 6146, 6188, 6326, 6504, 6722, 6833, 6955, 7054, 7060, 7126, 7458, 7464, 7985, 8204, 8302, 8840, 8842, 8896, 8898, 10894, 11060, 11075 | — |
| `crates/vibe-cli/tests/cli_common_package_optional/workspace.rs` | 525 | **split if touched** | 416, 516 | — |
| `crates/vibe-cli/tests/cli_extensions.rs` | 606 | **split if touched** | 9, 11, 21, 211, 215, 222, 229, 348, 540, 554, 564 | — |
| `crates/vibe-cli/tests/cli_extensions_compile.rs` | 341 | — | 11, 41 | — |
| `crates/vibe-cli/tests/cli_init_kinds.rs` | 510 | **split if touched** | — | — |
| `crates/vibe-cli/tests/cli_lifecycle_commissioning.rs` | 360 | — | 18, 259, 353 | — |
| `crates/vibe-cli/tests/cli_redirect.rs` | 591 | **split if touched** | 149 | — |
| `crates/vibe-cli/tests/cli_remap_packages.rs` | 941 | **split if touched** | — | — |
| `crates/vibe-cli/tests/cli_tg_share_link.rs` | 235 | — | — | — |
| `crates/vibe-cli/tests/trinity_w1_vibesdd/bridge.rs` | 216 | — | 4, 77 | — |
| `crates/vibe-cli/tests/wave1_release_identity.rs` | 260 | — | 6, 71 | — |
| `crates/vibe-core/src/error.rs` | 448 | — | 134, 154 | — |
| `crates/vibe-core/src/global_registry.rs` | 595 | **split if touched** | — | 125, 137 |
| `crates/vibe-core/src/global_registry/layers.rs` | 406 | — | — | 355, 356, 386 |
| `crates/vibe-core/src/global_registry/source.rs` | 247 | — | — | — |
| `crates/vibe-core/src/global_registry/source_tests.rs` | 63 | — | — | — |
| `crates/vibe-core/src/lib.rs` | 71 | — | 4, 66 | — |
| `crates/vibe-core/src/manifest/configuration/guarded_transition.rs` | 118 | — | 106 | — |
| `crates/vibe-core/src/manifest/configuration/package.rs` | 398 | — | 268, 373 | — |
| `crates/vibe-core/src/manifest/configuration/package/admission.rs` | 271 | — | 78, 225 | — |
| `crates/vibe-core/src/manifest/configuration/package/parameters.rs` | 233 | — | 85, 153 | — |
| `crates/vibe-core/src/manifest/configuration/package/reliance.rs` | 192 | — | 121 | — |
| `crates/vibe-core/src/manifest/configuration/package/retained.rs` | 192 | — | 16, 76 | — |
| `crates/vibe-core/src/manifest/configuration/request_local.rs` | 113 | — | — | — |
| `crates/vibe-core/src/manifest/configuration/submitted.rs` | 290 | — | 6, 119, 127 | — |
| `crates/vibe-core/src/manifest/configuration/tests.rs` | 431 | — | — | — |
| `crates/vibe-core/src/manifest/configuration/validate.rs` | 260 | — | 4, 194, 202 | — |
| `crates/vibe-core/src/manifest/consumer.rs` | 212 | — | 198 | — |
| `crates/vibe-core/src/manifest/document.rs` | 582 | **split if touched** | — | — |
| `crates/vibe-core/src/manifest/document/tests.rs` | 430 | — | 4, 92 | 362 |
| `crates/vibe-core/src/manifest/document/tests/mcp.rs` | 251 | — | 38 | — |
| `crates/vibe-core/src/manifest/document/tests_documentation.rs` | 595 | **split if touched** | 8, 41 | — |
| `crates/vibe-core/src/manifest/document/validation.rs` | 585 | **split if touched** | 248, 345, 348 | — |
| `crates/vibe-core/src/manifest/document/validation/glossary.rs` | 62 | — | 22, 34 | — |
| `crates/vibe-core/src/manifest/document/validation/mcp.rs` | 150 | — | 7, 22 | — |
| `crates/vibe-core/src/manifest/document/validation/navigation.rs` | 190 | — | 27, 43 | — |
| `crates/vibe-core/src/manifest/document/validation/remap.rs` | 128 | — | 16, 41 | — |
| `crates/vibe-core/src/manifest/document/validation/template.rs` | 128 | — | 33 | — |
| `crates/vibe-core/src/manifest/lockfile.rs` | 599 | **split if touched** | 34, 332, 344, 357 | — |
| `crates/vibe-core/src/manifest/lockfile/configuration.rs` | 571 | **split if touched** | 117, 152 | — |
| `crates/vibe-core/src/manifest/lockfile/configuration/tests.rs` | 225 | — | 73 | — |
| `crates/vibe-core/src/manifest/lockfile/remap_source.rs` | 170 | — | 104 | — |
| `crates/vibe-core/src/manifest/lockfile/remap_source/tests.rs` | 56 | — | 27 | — |
| `crates/vibe-core/src/manifest/package.rs` | 588 | **split if touched** | 33, 380 | — |
| `crates/vibe-core/src/manifest/package/bootstrap.rs` | 222 | — | 10, 75 | — |
| `crates/vibe-core/src/manifest/package/deps.rs` | 483 | **split if touched** | 10, 36, 105, 139, 148, 193, 235, 318, 386, 441 | — |
| `crates/vibe-core/src/manifest/package/meta.rs` | 184 | — | 8, 18, 27, 39 | — |
| `crates/vibe-core/src/manifest/package/process.rs` | 143 | — | 10, 56 | — |
| `crates/vibe-core/src/manifest/package/tests.rs` | 480 | **split if touched** | 80, 106 | — |
| `crates/vibe-core/src/manifest/package/wire.rs` | 265 | — | 16, 30 | — |
| `crates/vibe-core/src/manifest/package/wire/requires.rs` | 381 | — | 309, 326, 358 | — |
| `crates/vibe-core/src/manifest/project.rs` | 597 | **split if touched** | 62, 444 | 205, 327 |
| `crates/vibe-core/src/manifest/project/registry_type.rs` | 293 | — | — | 23, 24, 25, 26, 29, 30, 31, 57, 58, 59, 60, 61, 62, 71, 72, 73, 74, 75, 76, 100, 104, 107, 109, 115, 152, 193, 202, 205, 220, 223, 230, 246, 256, 266, 267, 268, 269, 270, 271, 272, 273, 276, 278, 279, 280, 282 |
| `crates/vibe-core/src/manifest/project/spot.rs` | 143 | — | — | 43, 47, 52, 55, 113 |
| `crates/vibe-core/src/manifest/project/tests.rs` | 537 | **split if touched** | 142, 150, 156, 162, 515 | 176, 196, 216, 313 |
| `crates/vibe-core/src/package_ref.rs` | 589 | **split if touched** | 2, 10, 432, 447, 481 | — |
| `crates/vibe-core/src/package_ref/kind.rs` | 178 | — | 26, 28, 29, 31, 35, 108, 114, 115, 116, 117, 118, 119, 120, 121, 122, 126, 127, 128, 129, 130, 131, 132, 133, 134, 135, 142, 151, 155, 161, 166, 167, 168, 169, 170, 171, 172, 173, 174, 175 | — |
| `crates/vibe-core/src/package_ref/tests.rs` | 391 | — | 7, 9, 20, 21, 22, 23, 24, 25, 26, 36, 37, 38, 39, 40, 41, 54, 55, 56, 67, 68, 179, 202, 275, 285, 289 | — |
| `crates/vibe-core/src/remap/installed.rs` | 200 | — | — | — |
| `crates/vibe-core/src/remap/tests.rs` | 542 | **split if touched** | — | 403 |
| `crates/vibe-core/src/remap/tests_registry_tables.rs` | 129 | — | — | 116, 117 |
| `crates/vibe-core/src/spot/access.rs` | 210 | — | — | 149 |
| `crates/vibe-core/src/spot/mod.rs` | 122 | — | — | — |
| `crates/vibe-core/src/toml_preserve.rs` | 249 | — | — | — |
| `crates/vibe-core/src/toml_preserve/tests.rs` | 211 | — | — | 33, 34 |
| `crates/vibe-doc-server/src/routes/media.rs` | 177 | — | 94 | — |
| `crates/vibe-doc/src/build.rs` | 583 | **split if touched** | 378, 476, 477, 488 | — |
| `crates/vibe-doc/src/citations/sources/captured.rs` | 592 | **split if touched** | 313, 577 | — |
| `crates/vibe-doc/src/citations/sources/census.rs` | 400 | — | 239, 347 | — |
| `crates/vibe-doc/src/manifest/card.rs` | 234 | — | 8, 27, 28, 47, 48, 155, 157, 158, 159, 160, 161, 162, 163, 164, 165 | — |
| `crates/vibe-doc/src/manifest/tests.rs` | 540 | **split if touched** | 5, 301, 304, 311, 312, 313, 314, 315, 316 | — |
| `crates/vibe-doc/src/media/placeholder.rs` | 544 | **split if touched** | 39, 108, 123, 140, 189, 190, 194, 196, 201, 208, 211, 216, 366, 393, 399, 404, 412, 418, 424, 431, 450, 453 | — |
| `crates/vibe-doc/src/media/placeholder/tests.rs` | 123 | — | 15, 44, 68 | — |
| `crates/vibe-doc/src/media/published.rs` | 145 | — | 66, 76, 79 | — |
| `crates/vibe-doc/src/media/tests.rs` | 275 | — | 177, 178, 179, 180, 185, 192, 193, 211, 220, 223, 238, 247, 248, 249, 257, 258, 259 | — |
| `crates/vibe-doc/src/site/config.rs` | 523 | **split if touched** | — | 103, 104 |
| `crates/vibe-doc/src/translations/borrowed.rs` | 389 | — | 286 | — |
| `crates/vibe-extension-registry/src/mechanism/resolve.rs` | 346 | — | 199, 219 | — |
| `crates/vibe-extension-registry/src/model.rs` | 490 | **split if touched** | 12, 118, 134 | — |
| `crates/vibe-extension-registry/src/tests/mechanisms.rs` | 390 | — | 7, 302 | — |
| `crates/vibe-extension-registry/src/tests/ordering.rs` | 197 | — | 62, 71, 94 | — |
| `crates/vibe-extension-registry/src/tests/owner_controls.rs` | 273 | — | 2, 42, 87, 129, 185, 198, 256 | — |
| `crates/vibe-extension-registry/src/tests/support.rs` | 220 | — | 8, 27, 33, 48, 59, 88 | — |
| `crates/vibe-facts/src/scan/declared.rs` | 307 | — | 10, 121 | — |
| `crates/vibe-facts/src/scan/host.rs` | 118 | — | 26 | — |
| `crates/vibe-facts/tests/judging_exempt.rs` | 245 | — | 20, 64, 79, 90 | — |
| `crates/vibe-index/src/aliases/tests.rs` | 331 | — | 6, 27, 172, 217 | — |
| `crates/vibe-index/src/cli/add.rs` | 215 | — | 28, 144 | — |
| `crates/vibe-index/src/cli/alias/tests.rs` | 309 | — | 8, 34 | — |
| `crates/vibe-index/src/cli/bury.rs` | 362 | — | 135, 169 | — |
| `crates/vibe-index/src/cli/capabilities.rs` | 110 | — | 14, 42 | — |
| `crates/vibe-index/src/cli/kinds.rs` | 58 | — | 14, 23, 24, 28, 29, 44, 45 | — |
| `crates/vibe-index/src/cli/list.rs` | 155 | — | 19, 59 | — |
| `crates/vibe-index/src/cli/outdated.rs` | 141 | — | 17, 42 | — |
| `crates/vibe-index/src/cli/purls.rs` | 109 | — | 14, 41 | — |
| `crates/vibe-index/src/cli/reindex.rs` | 528 | **split if touched** | 32, 449, 462 | — |
| `crates/vibe-index/src/cli/search.rs` | 128 | — | 16, 49 | — |
| `crates/vibe-index/src/cli/yank.rs` | 338 | — | 133, 163 | — |
| `crates/vibe-index/src/index/by_name.rs` | 273 | — | 140, 158 | — |
| `crates/vibe-index/src/index/inverted.rs` | 558 | **split if touched** | 36, 75, 84, 374, 470, 478, 486, 504, 512, 534 | — |
| `crates/vibe-index/src/index/memory.rs` | 553 | **split if touched** | 53, 65 | — |
| `crates/vibe-index/src/index/memory/tests.rs` | 377 | — | 12, 55, 106, 107, 114, 115, 125, 126, 127, 128, 147, 148, 166, 184, 188, 206, 209, 238, 262, 323, 357, 361, 364 | — |
| `crates/vibe-index/src/index/memory/tests/catalog.rs` | 169 | — | 22, 66, 82 | — |
| `crates/vibe-index/src/index/memory/tests/idempotence.rs` | 188 | — | 42, 43, 56, 79, 83, 109, 129, 130, 131, 133 | — |
| `crates/vibe-index/src/index/primary.rs` | 299 | — | 154, 159, 212, 213, 214, 230, 231, 234, 235, 243 | — |
| `crates/vibe-index/src/index/quarantine.rs` | 399 | — | 181, 196 | — |
| `crates/vibe-index/src/index/search.rs` | 145 | — | 20, 28 | — |
| `crates/vibe-index/src/journal/burial_tests.rs` | 254 | — | 22, 62 | — |
| `crates/vibe-index/src/journal/project_tests.rs` | 548 | **split if touched** | 15, 58 | — |
| `crates/vibe-index/src/journal/tests.rs` | 312 | — | 13, 42 | — |
| `crates/vibe-index/src/lockfile.rs` | 101 | — | 15, 28, 85, 89 | — |
| `crates/vibe-index/src/publish.rs` | 375 | — | 336, 352 | — |
| `crates/vibe-index/src/rebuild.rs` | 361 | — | 230, 262 | — |
| `crates/vibe-index/src/scanner/manifest.rs` | 92 | — | 13, 14, 25, 29, 74, 77, 79, 80, 81, 82, 83, 84, 85, 86, 87 | — |
| `crates/vibe-index/src/scanner/manifest/tests.rs` | 326 | — | 23, 149, 218, 266, 288 | — |
| `crates/vibe-index/src/scanner/org_walk.rs` | 493 | **split if touched** | 27, 258, 270, 466, 476, 486 | — |
| `crates/vibe-index/src/server/routes/capabilities.rs` | 75 | — | 14, 32 | — |
| `crates/vibe-index/src/server/routes/packages.rs` | 583 | **split if touched** | 30, 35, 56, 78, 104, 223, 279 | — |
| `crates/vibe-index/src/server/routes/purls.rs` | 70 | — | 14, 31 | — |
| `crates/vibe-index/src/types/entry/tests.rs` | 344 | — | 2, 15 | — |
| `crates/vibe-index/src/types/kinds.rs` | 12 | — | 12 | — |
| `crates/vibe-index/src/types/mod.rs` | 35 | — | 28 | — |
| `crates/vibe-index/tests/auto_publish.rs` | 389 | — | 22, 61, 232, 262, 305, 344, 378 | — |
| `crates/vibe-index/tests/round_trip_published.rs` | 277 | — | 26, 38, 45, 59, 67, 80 | — |
| `crates/vibe-index/tests/seam_fakes.rs` | 198 | — | 18, 118 | — |
| `crates/vibe-index/tests/server_e2e.rs` | 510 | **split if touched** | 17, 28, 96, 104, 112, 120 | — |
| `crates/vibe-index/tests/server_e2e/unavailable.rs` | 190 | — | 31, 39 | — |
| `crates/vibe-index/tests/server_writes.rs` | 519 | **split if touched** | 15, 23, 161, 176, 200, 212, 228, 240, 252, 266, 298, 299, 341, 372, 407, 470 | — |
| `crates/vibe-index/tests/wire_parity_by_name.rs` | 227 | — | 35, 75, 107 | — |
| `crates/vibe-index/tests/wire_parity_entry.rs` | 198 | — | 29, 71, 120 | — |
| `crates/vibe-index/tests/wire_parity_index_http.rs` | 359 | — | 19, 145, 162, 181, 193, 217, 233 | — |
| `crates/vibe-index/tests/wire_parity_inverted.rs` | 100 | — | 21, 34, 44 | — |
| `crates/vibe-index/tests/wire_parity_journal.rs` | 470 | — | 44, 133, 165 | — |
| `crates/vibe-install/src/configuration_admission/host_path.rs` | 245 | — | 143, 219 | — |
| `crates/vibe-install/src/plan/acquire.rs` | 183 | — | 138 | — |
| `crates/vibe-install/src/plan/prepare.rs` | 313 | — | — | — |
| `crates/vibe-install/src/plan/roots.rs` | 365 | — | 9, 292 | — |
| `crates/vibe-install/src/slot_verify.rs` | 438 | — | 365, 397 | — |
| `crates/vibe-install/tests/native_slot_lifecycle.rs` | 242 | — | 7, 117 | — |
| `crates/vibe-install/tests/prepared_planning.rs` | 599 | **split if touched** | 482 | — |
| `crates/vibe-install/tests/prepared_slot_lifecycle.rs` | 206 | — | 15, 83 | — |
| `crates/vibe-install/tests/slot_agent_seam.rs` | 218 | — | 19, 108 | — |
| `crates/vibe-install/tests/slot_failure_law.rs` | 239 | — | 23, 103 | — |
| `crates/vibe-install/tests/slot_verify_lowered.rs` | 95 | — | 10, 51 | — |
| `crates/vibe-lifecycle/src/agent/tests/support.rs` | 280 | — | 7, 193 | — |
| `crates/vibe-lifecycle/src/execution/tests.rs` | 430 | — | 5, 69 | — |
| `crates/vibe-lifecycle/src/lib.rs` | 162 | — | 44, 68 | — |
| `crates/vibe-lifecycle/src/mechanism/build/tests.rs` | 325 | — | 20, 77 | — |
| `crates/vibe-lifecycle/src/mechanism/deploy/tests.rs` | 595 | **split if touched** | 219, 233 | — |
| `crates/vibe-lifecycle/src/mechanism/package/support.rs` | 270 | — | 17, 138 | — |
| `crates/vibe-lifecycle/src/native/compiler_disabled_tests.rs` | 144 | — | 4, 58 | — |
| `crates/vibe-lifecycle/src/native/compiler_facts_semantic_tests.rs` | 416 | — | 10, 66, 103, 248, 263, 287 | — |
| `crates/vibe-lifecycle/src/native/compiler_facts_tests.rs` | 446 | — | 353 | — |
| `crates/vibe-lifecycle/src/native/tests/wiring.rs` | 127 | — | 4, 68 | — |
| `crates/vibe-lifecycle/src/registry/manifest_kind.rs` | 24 | — | 5, 22 | — |
| `crates/vibe-lifecycle/src/state/tests/support.rs` | 235 | — | 11, 163 | — |
| `crates/vibe-orchestrator/src/dispatch/native_all_owner_tests/support.rs` | 497 | **split if touched** | 5, 143, 166, 421, 454 | — |
| `crates/vibe-orchestrator/src/dispatch/native_build_package_e2e_tests.rs` | 482 | **split if touched** | 11, 92 | — |
| `crates/vibe-orchestrator/src/dispatch/native_provider_e2e_tests.rs` | 597 | **split if touched** | 9, 78 | — |
| `crates/vibe-orchestrator/src/phase/native_gate_tests.rs` | 516 | **split if touched** | 10, 239 | — |
| `crates/vibe-orchestrator/src/world/dependencies.rs` | 194 | — | 175 | — |
| `crates/vibe-orchestrator/src/world/mod.rs` | 578 | **split if touched** | 20 | — |
| `crates/vibe-orchestrator/src/world/tests.rs` | 490 | **split if touched** | 12, 127, 159, 171, 192, 194, 207, 228, 229, 230, 254, 313, 370, 371, 427, 460, 461 | — |
| `crates/vibe-package-source/src/cells.rs` | 555 | **split if touched** | — | — |
| `crates/vibe-package-source/src/configuration_preview.rs` | 434 | — | 41 | 370 |
| `crates/vibe-package-source/src/configuration_preview/integer.rs` | 141 | — | 62 | — |
| `crates/vibe-package-source/src/fence_tests.rs` | 146 | — | — | — |
| `crates/vibe-package-source/src/source_progress_tests.rs` | 408 | — | — | 69 |
| `crates/vibe-package-source/src/submitted_history.rs` | 124 | — | — | 29 |
| `crates/vibe-publish/src/layout_publish.rs` | 588 | **split if touched** | 23, 246 | — |
| `crates/vibe-publish/src/orchestrator.rs` | 426 | — | 14, 76, 80, 95 | — |
| `crates/vibe-publish/src/post_hook.rs` | 481 | **split if touched** | 462 | — |
| `crates/vibe-publish/tests/post_hook.rs` | 287 | — | 16, 142 | — |
| `crates/vibe-registry/src/git_failure/roster.rs` | 166 | — | — | 143, 144, 145, 146, 147, 148 |
| `crates/vibe-registry/src/index_client/auth.rs` | 313 | — | — | 206 |
| `crates/vibe-registry/src/index_client/locate.rs` | 478 | — | — | 260, 261 |
| `crates/vibe-registry/src/index_client/mod.rs` | 591 | **split if touched** | 48, 477 | — |
| `crates/vibe-registry/src/index_client/static_search.rs` | 233 | — | 30, 32, 51, 67, 95, 162, 190 | — |
| `crates/vibe-registry/src/index_client/wire.rs` | 369 | — | 12, 116, 148, 198, 219, 253, 282 | — |
| `crates/vibe-registry/src/multi_registry_resolver/catalog.rs` | 525 | **split if touched** | — | 83, 420, 421, 425, 433 |
| `crates/vibe-registry/src/multi_registry_resolver/catalog_tests.rs` | 274 | — | — | 3, 4 |
| `crates/vibe-registry/src/multi_registry_resolver/clone_chain.rs` | 174 | — | — | 105, 106 |
| `crates/vibe-registry/src/multi_registry_resolver/dispatch.rs` | 468 | — | — | 221, 313, 359 |
| `crates/vibe-registry/src/multi_registry_resolver/locked/explicit.rs` | 99 | — | — | — |
| `crates/vibe-registry/src/multi_registry_resolver/mod.rs` | 600 | **split if touched** | — | 483 |
| `crates/vibe-registry/src/multi_registry_resolver/offline.rs` | 267 | — | — | — |
| `crates/vibe-registry/src/multi_registry_resolver/policy_admission/tests.rs` | 345 | — | — | 10 |
| `crates/vibe-registry/src/multi_registry_resolver/refresh.rs` | 186 | — | — | 79 |
| `crates/vibe-registry/src/multi_registry_resolver/resolution.rs` | 110 | — | 13, 92 | — |
| `crates/vibe-registry/src/multi_registry_resolver/retained.rs` | 108 | — | — | 25, 56 |
| `crates/vibe-registry/src/multi_registry_resolver/source.rs` | 391 | — | — | 226, 240, 272, 289 |
| `crates/vibe-registry/src/multi_registry_resolver/source_candidates/capture.rs` | 173 | — | — | 129 |
| `crates/vibe-registry/src/multi_registry_resolver/source_tests.rs` | 103 | — | — | 23, 25 |
| `crates/vibe-registry/src/multi_registry_resolver/sources/tests.rs` | 377 | — | 35, 103, 138, 175, 205, 245, 253, 297 | — |
| `crates/vibe-registry/src/multi_registry_resolver/spot_source.rs` | 518 | **split if touched** | — | 368, 424 |
| `crates/vibe-registry/src/multi_registry_resolver/test_support.rs` | 212 | — | — | 148, 149, 167, 168 |
| `crates/vibe-registry/src/multi_registry_resolver/walk.rs` | 578 | **split if touched** | — | 90, 294, 306 |
| `crates/vibe-registry/src/multi_registry_resolver/walk/manifest.rs` | 244 | — | — | 192, 208 |
| `crates/vibe-registry/src/multi_registry_resolver/walk/tests.rs` | 555 | **split if touched** | — | 278 |
| `crates/vibe-registry/src/search/cache.rs` | 395 | — | 214, 223 | — |
| `crates/vibe-registry/src/search/full_scan.rs` | 294 | — | 30, 89, 139, 161, 182 | — |
| `crates/vibe-registry/src/spot/access_source.rs` | 156 | — | — | — |
| `crates/vibe-registry/src/spot/accounts/access_ops.rs` | 202 | — | — | 27 |
| `crates/vibe-registry/src/spot/accounts/store.rs` | 506 | **split if touched** | — | — |
| `crates/vibe-registry/src/spot/accounts/types.rs` | 380 | — | — | — |
| `crates/vibe-registry/src/spot/catalog/backend.rs` | 585 | **split if touched** | — | 153 |
| `crates/vibe-registry/src/spot/manager/buffer.rs` | 336 | — | — | — |
| `crates/vibe-registry/src/spot/manager/gc.rs` | 466 | — | — | — |
| `crates/vibe-registry/src/spot/manager/import.rs` | 167 | — | — | — |
| `crates/vibe-registry/src/spot/manager/maintenance.rs` | 429 | — | — | — |
| `crates/vibe-registry/src/spot/manager/mod.rs` | 101 | — | — | — |
| `crates/vibe-registry/src/spot/manager/package_ops.rs` | 234 | — | — | — |
| `crates/vibe-registry/src/spot/manager/pkg_crud.rs` | 187 | — | — | — |
| `crates/vibe-registry/src/spot/manager/plain.rs` | 181 | — | — | — |
| `crates/vibe-registry/src/spot/manager/repo_ops.rs` | 461 | — | — | 118, 219, 257 |
| `crates/vibe-registry/src/spot/manager/repo_view.rs` | 209 | — | — | — |
| `crates/vibe-registry/src/spot/route.rs` | 446 | — | — | — |
| `crates/vibe-registry/src/spot/share_link.rs` | 440 | — | — | — |
| `crates/vibe-registry/src/spot/wire/archive.rs` | 479 | — | — | — |
| `crates/vibe-registry/src/spot/wire/cover.rs` | 213 | — | — | — |
| `crates/vibe-registry/src/spot/wire/envelope.rs` | 390 | — | — | — |
| `crates/vibe-registry/src/spot/wire/filename.rs` | 56 | — | — | — |
| `crates/vibe-registry/src/spot/wire/font.rs` | 58 | — | — | — |
| `crates/vibe-registry/src/spot/wire/image_convert.rs` | 87 | — | — | — |
| `crates/vibe-registry/src/spot/wire/mod.rs` | 251 | — | — | — |
| `crates/vibe-registry/src/spot/wire/parts.rs` | 278 | — | — | — |
| `crates/vibe-registry/src/spot/wire/payload.rs` | 262 | — | — | — |
| `crates/vibe-registry/src/spot/wire/preview.rs` | 123 | — | — | — |
| `crates/vibe-registry/src/spot/wire/raw.rs` | 92 | — | — | — |
| `crates/vibe-registry/src/store.rs` | 571 | **split if touched** | — | — |
| `crates/vibe-registry/tests/index_fast_path.rs` | 721 | **split if touched** | 23, 119, 164, 253, 422, 463, 523, 572, 629, 683 | — |
| `crates/vibe-registry/tests/index_handshake.rs` | 497 | **split if touched** | 27, 184, 238, 473 | — |
| `crates/vibe-registry/tests/index_search.rs` | 327 | — | 20, 154, 160, 273 | — |
| `crates/vibe-registry/tests/index_static_search.rs` | 256 | — | 20, 197, 230 | — |
| `crates/vibe-registry/tests/index_url_ladder.rs` | 306 | — | — | 195, 196 |
| `crates/vibe-registry/tests/spot_cli_tui_parity.rs` | 132 | — | — | 18, 41, 43 |
| `crates/vibe-registry/tests/spot_default_reassignment.rs` | 326 | — | — | 43 |
| `crates/vibe-registry/tests/spot_repo_crud.rs` | 391 | — | — | 67, 69 |
| `crates/vibe-registry/tests/spot_tg_share_link.rs` | 259 | — | — | — |
| `crates/vibe-registry/tests/template_in_a_repo.rs` | 415 | — | 30, 180 | — |
| `crates/vibe-resolver/src/error.rs` | 130 | — | 11, 127, 128 | — |
| `crates/vibe-resolver/src/kind_check.rs` | 33 | — | 12, 21, 22 | — |
| `crates/vibe-resolver/src/naive/tests.rs` | 535 | **split if touched** | 510, 511 | — |
| `crates/vibe-secrets/src/lib.rs` | 526 | **split if touched** | — | — |
| `crates/vibe-secrets/src/mutations.rs` | 185 | — | — | — |
| `crates/vibe-secrets/src/references.rs` | 456 | — | — | — |
| `crates/vibe-secrets/src/roster.rs` | 108 | — | — | — |
| `crates/vibe-spec/src/compiler/pass_tier/frontend_discovery_tests.rs` | 230 | — | 10, 59 | — |
| `crates/vibe-spec/src/compiler/pass_tier/tests.rs` | 358 | — | 8, 110 | — |
| `crates/vibe-spec/src/compiler/transform/lowering_worlds.rs` | 187 | — | 17, 128 | — |
| `crates/vibe-spec/src/compiler/transform/plan.rs` | 546 | **split if touched** | 24, 94, 102, 117, 123 | — |
| `crates/vibe-spec/src/compiler/transform/plan_digest_tests.rs` | 340 | — | 111 | — |
| `crates/vibe-spec/src/compiler/transform/plan_refusal_tests.rs` | 326 | — | 7, 69, 95, 120 | — |
| `crates/vibe-spec/src/compiler/transform/plan_test_support.rs` | 191 | — | 12, 28, 45, 62 | — |
| `crates/vibe-spec/src/compiler/transform/plan_tests.rs` | 444 | — | 9, 220, 225, 266 | — |
| `crates/vibe-spec/src/resolver/declared.rs` | 493 | **split if touched** | 7, 13 | — |
| `crates/vibe-spec/src/resolver/declared/lowered_tests.rs` | 137 | — | 86 | — |
| `crates/vibe-spec/src/resolver/declared/tests.rs` | 224 | — | 25 | — |
| `crates/vibe-spec/src/resolver/declared/validate.rs` | 242 | — | 129 | — |
| `crates/vibe-spec/src/source_policy/host.rs` | 305 | — | 254 | — |
| `crates/vibe-spec/src/source_policy/inventory.rs` | 468 | — | 398 | — |
| `crates/vibe-specdoc/src/doc.rs` | 589 | **split if touched** | 267 | — |
| `crates/vibe-specdoc/src/lib.rs` | 218 | — | 50 | — |
| `crates/vibe-wire/src/behaviour/index_search.rs` | 346 | — | 30, 43, 134, 139, 143, 156, 181, 229, 255, 279, 281, 283, 296, 297, 306, 307, 309, 310, 312, 317, 319, 321, 341 | — |
| `crates/vibe-wire/src/behaviour/records.rs` | 134 | — | 12, 28 | — |
| `crates/vibe-wire/src/behaviour/vocabularies.rs` | 220 | — | 10, 12, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 52, 66, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 99, 130, 132, 143, 144, 149, 155, 159, 167, 169, 170, 202 | — |
| `crates/vibe-wire/src/generated/doc_manifest/mod.rs` | 527 | regenerate; **≥480** | 210, 466 | — |
| `crates/vibe-wire/src/generated/extensions_report/mod.rs` | 387 | regenerate | 224, 328 | — |
| `crates/vibe-wire/src/generated/index/e1/by_cap/mod.rs` | 32 | regenerate | 21, 30 | — |
| `crates/vibe-wire/src/generated/index/e1/by_name/mod.rs` | 130 | regenerate | 99 | — |
| `crates/vibe-wire/src/generated/index/e1/by_purl/mod.rs` | 50 | regenerate | 19, 48 | — |
| `crates/vibe-wire/src/generated/index/e1/entry/mod.rs` | 52 | regenerate | 34 | — |
| `crates/vibe-wire/src/generated/index_cli/e1/capabilities_report/mod.rs` | 89 | regenerate | 48, 59 | — |
| `crates/vibe-wire/src/generated/index_cli/e1/get_report/mod.rs` | 117 | regenerate | 68 | — |
| `crates/vibe-wire/src/generated/index_cli/e1/outdated_report/mod.rs` | 121 | regenerate | 47, 73 | — |
| `crates/vibe-wire/src/generated/index_cli/e1/purls_report/mod.rs` | 100 | regenerate | 53, 63 | — |
| `crates/vibe-wire/src/generated/index_cli/e1/search_report/mod.rs` | 105 | regenerate | 43, 75 | — |
| `crates/vibe-wire/src/generated/index_http/e1/capabilities_response/mod.rs` | 78 | regenerate | 45, 56 | — |
| `crates/vibe-wire/src/generated/index_http/e1/package_list_response/mod.rs` | 102 | regenerate | 42 | — |
| `crates/vibe-wire/src/generated/index_http/e1/package_search_response/mod.rs` | 91 | regenerate | 32, 48 | — |
| `crates/vibe-wire/src/generated/index_http/e1/package_upsert_response/mod.rs` | 37 | regenerate | 24, 35 | — |
| `crates/vibe-wire/src/generated/index_http/e1/package_versions_response/mod.rs` | 104 | regenerate | 66 | — |
| `crates/vibe-wire/src/generated/index_http/e1/purls_response/mod.rs` | 92 | regenerate | 49, 63 | — |
| `crates/vibe-wire/src/generated/journal/e1/journal/mod.rs` | 281 | regenerate | 263 | — |
| `crates/vibe-wire/src/generated/list_report/mod.rs` | 131 | regenerate | 69, 131 | — |
| `crates/vibe-wire/src/generated/registry_sync_report/mod.rs` | 50 | regenerate | 26, 30, 45 | — |
| `crates/vibe-wire/src/generated/shared/mod.rs` | 5610 | regenerate; **≥480** | 1257, 4388, 4405, 4411, 4412, 4413, 4414, 4415, 4416, 4417, 4418, 4419, 4420, 4426, 4433, 4434, 4435, 4436, 4437, 4438, 4439, 4440, 4441, 4442, 5437 | — |
| `crates/vibe-wire/tests/open_vocabulary.rs` | 74 | — | 11, 20, 23, 31, 39, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51 | — |
| `crates/vibe-wire/tests/trait_floor.rs` | 84 | — | 22, 72, 76, 79 | — |
| `crates/vibe-wire/tests/vocabulary_parity.rs` | 442 | — | 8, 9, 182, 188, 196, 201, 211, 213, 224, 230, 241, 255, 336 | — |
| `crates/vibe-workflow/src/accelerator/ai_native.rs` | 228 | — | 8, 83, 174, 175, 176, 177 | — |
| `crates/vibe-workflow/src/diagnose.rs` | 592 | **split if touched** | 16, 481 | — |
| `crates/vibe-workflow/src/diagnose/evidence.rs` | 583 | **split if touched** | 17, 306, 344 | — |
| `crates/vibe-workflow/src/tracks/bridge.rs` | 257 | — | 14, 109 | — |
| `crates/vibe-workflow/tests/ai_native_intake.rs` | 190 | — | 51 | — |
| `crates/vibe-workspace/src/boot.rs` | 480 | **split if touched** | 41, 96 | — |
| `crates/vibe-workspace/src/boot/tests.rs` | 365 | — | 39 | — |
| `crates/vibe-workspace/src/boot_artifacts/native_managed_unit_parity_tests.rs` | 223 | — | 6, 54 | — |
| `crates/vibe-workspace/src/extension_world.rs` | 583 | **split if touched** | 36, 481 | — |
| `crates/vibe-workspace/src/extension_world/test_support.rs` | 282 | — | 11, 53, 106 | — |
| `crates/vibe-workspace/src/install/bootgen/compile_plan_tests.rs` | 242 | — | 10, 217 | — |
| `crates/vibe-workspace/src/install/bootgen/publication.rs` | 62 | — | 51 | — |
| `crates/vibe-workspace/src/install/lifecycle_hygiene_tests.rs` | 111 | — | 3, 13 | — |
| `crates/vibe-workspace/src/install/model.rs` | 335 | — | 12, 23 | — |
| `crates/vibe-workspace/src/install/prune.rs` | 273 | — | 188, 249 | — |
| `crates/vibe-workspace/src/install/slot_lifecycle.rs` | 285 | — | 8, 22 | — |
| `crates/vibe-workspace/src/install/test_helpers.rs` | 193 | — | 9, 65 | — |
| `crates/vibe-workspace/src/install/tests_epoch_world.rs` | 540 | **split if touched** | 11, 124, 167 | — |
| `crates/vibe-workspace/src/install/tests_in_place.rs` | 352 | — | 11, 63 | — |
| `crates/vibe-workspace/src/install/tests_minify_activation.rs` | 326 | — | 23, 74 | — |
| `crates/vibe-workspace/src/install/tests_minify_units.rs` | 276 | — | 24, 85 | — |
| `crates/vibe-workspace/src/install/tests_native_carriage.rs` | 141 | — | 83 | — |
| `crates/vibe-workspace/src/install/tests_native_freshness.rs` | 562 | **split if touched** | 7, 71 | — |
| `crates/vibe-workspace/src/install/tests_slot_payload_events.rs` | 441 | — | 10, 123 | — |
| `crates/vibe-workspace/src/install/tests_trace/refusals.rs` | 347 | — | 10, 56 | — |
| `crates/vibe-workspace/src/installed_flows.rs` | 230 | — | 4, 30, 84, 138, 140, 149, 176, 177, 191, 220 | — |
| `crates/vibe-workspace/src/publish.rs` | 357 | — | 37, 64 | — |
| `crates/vibe-workspace/src/vibedeps/declared_read.rs` | 550 | **split if touched** | 123, 437, 485 | — |
| `crates/vibe-workspace/src/vibedeps/declared_read/lowered_tests.rs` | 179 | — | 9, 69 | — |
| `crates/vibe-workspace/src/vibedeps/declared_read/tests.rs` | 577 | **split if touched** | 5, 70, 352, 502 | — |
| `crates/vibe-workspace/src/vibedeps/derived/declared.rs` | 275 | — | 106 | — |
| `crates/vibe-workspace/src/vibedeps/slot_diff/apply_no_replace_tests.rs` | 116 | — | 13, 31 | — |
| `crates/vibe-workspace/tests/system_prompt_parity/fixtures.rs` | 267 | — | 23, 119 | — |
| `xtask/src/batch_review/refs.rs` | 325 | — | — | — |
| `xtask/src/codegen/empty_policy/tests.rs` | 534 | **split if touched** | 254 | — |
| `xtask/src/codegen/open_vocabulary.rs` | 599 | **split if touched** | 11 | — |
| `xtask/src/codegen/open_vocabulary/tests.rs` | 413 | — | 22, 68, 78, 84, 85, 86, 92, 99, 100, 101, 161, 166, 212 | — |
| `xtask/src/codegen/optional_shapes/tests.rs` | 484 | **split if touched** | 319 | — |
| `xtask/src/codegen/optional_shapes/tests/stitch.rs` | 361 | — | 91, 97 | — |
| `xtask/src/codegen/shared_module/tests.rs` | 567 | **split if touched** | 21, 26, 31, 40, 45, 85, 158, 166, 167, 178, 182, 518, 520, 521, 529, 534, 536, 537, 560, 561 | — |
| `xtask/src/codegen/vocabulary/tests.rs` | 368 | — | — | — |

Other direct schema/config/help candidates (`wc -l`; spec/boot authorities named in the parity test were not opened under this packet):

```text
   216 formats/vocabularies.json
   164 schemas/extensions_report.jtd.json
   468 schemas/doc_manifest.jtd.json
  1117 schemas/self_apply_report.jtd.json
   155 schemas/index_cli/e1/list_report.jtd.json
   219 crates/vibe-cli/resources/package-tree.schema.v1.json
   232 crates/vibe-cli/resources/package-tree.schema.v2.json
   469 crates/vibe-mcp/src/skill_template.md
   286 conform.toml
  3326 total
```

To reproduce: search `PackageKind`, then `RegistrySection\s*\{|RegistryType::|RegistrySource::Spot|RepoKind::` with `rg -n` in `crates` and `xtask` restricted to `*.rs`. S-only files have dashes in both index columns; their anchors are in the narrative or they are sibling modules for boundary checks.
