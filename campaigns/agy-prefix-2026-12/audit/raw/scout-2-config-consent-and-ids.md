# Scout 2 — Who may authorize a paid prefix, and which commands can deliver one?

**observed** — `git rev-parse HEAD` in the worker and the primary checkout both returned `dfeac84f70d6e83aaa0257780a16f05a0b984b5d`. Locations below are relative to that repository unless prefixed `campaigns/agy-prefix-2026-12/` (current campaign input, outside the baseline). This is a source audit, not a harness run. `rg -n 'paid_prefix|allow-paid-prefix|no-paid-prefix' crates` returned no matches. **observed** — the **4×** price is the owner's stated product premise (`campaigns/agy-prefix-2026-12/VISION.md:12–25`); **unknown** — actual provider charge, carrier support by version, and whether an actual session isolates workers. Do not treat this report as carrier qualification.

## 1. User authority, editing, provenance

| Status | Question | Evidence and consequence |
|---|---|---|
| observed | What is the user's file? | `crates/vibe-core/src/user_config.rs:349–368,388–398,473–486`; `user_config/location.rs:12–38,48–84,104–116` under that crate's `src/`; `crates/vibe-core/src/settings.rs:37–49,73–88,136–143`. First `VIBEVM_USER_CONFIG` (a file), else `<VIBE_SETTINGS>/config.toml` or the normal home `.vibe/config.toml`. The former location is a migration notice, not another candidate. No resolved path/missing file → defaults; a present unreadable/unparseable file produces an error on the read path. `load_from` itself does not merge. |
| observed | Is `load()` a generic overlay? | No. `crates/vibe-core/src/user_config.rs:380–385,428–465`: read own first; read installed site profile (errors propagate); if present call `own.over_site(site)`. The release source and `[artifacts].vibe` come as a pair from the highest layer declaring either; `self.install_root`, `self.settings_dir`, `artifacts.packages` fall back independently; typed proxy/TLS merge; `net.offline` OR; `versions.select` fallback; typed launchers/linking merge. Fields not mentioned stay the user's. See `crates/vibe-core/src/user_config/{proxy.rs:396,tls.rs:100,launchers.rs:145,linking.rs:172}`. |
| observed | Can a site's `[system_prompt.agy]` coin an allow? Can the manifest override it? | **No at this baseline.** The site has its own closed schema, `crates/vibe-core/src/site_profile.rs:104–158,314–333`; the user schema is closed too, `crates/vibe-core/src/user_config.rs:100–186`. No such consent field exists in either. A project `vibe.toml` is **not an input to either** `load()` or `load_own()`. Project `[system_prompt]`/`[system_prompt.harness]` are separate closed types: `crates/vibe-core/src/manifest/package/system_prompt.rs:81–130`, `.../system_prompt/harness.rs:38–63,103–119`. Adding a user field alone does not make it site- or project-settable. A bad site could nevertheless make `load()` fail instead of returning the user's choice. |
| observed | Does applying a profile write the user's file? | `crates/vibe-cli/src/commands/vvm/site/layers.rs:58–108,133–189` keeps own and installed layers distinct; `.../apply.rs:183–210,267–345,412–430,506–520` prepares a site layer, writes the stored profile and receipt, then resolves choices with own config. This is not a pattern for persisting an individual's consent. |
| observed | Correct editor pattern and limitations | `crates/vibe-cli/src/commands/app/extras/settings.rs:122–138`: resolve `default_path` or refuse, `load_own()?`, change only the field, `save_to(&path)?`. **Not** `load()?.save()`; not even `load_own()?.save()` if an explicit file is in use: `save()` uses `settings::user_config_path()` and does nothing without a settings dir (`crates/vibe-core/src/user_config.rs:493–497`). `save_to` ensures parents, reads existing text, renders preserving, then **writes directly** (`:505–523`); it is not a lock, CAS, atomic rename, or symlink/ownership check. `crates/vibe-core/src/toml_preserve.rs:51–75,89–109`: old/fresh typed TOML and editable document → patch semantic differences → reparse to verify; pretty serialization is the fallback for absent/unpatchable/unfaithful input. Do not claim unconditional byte preservation. |
| assumed | New schema and precedence recommendation | Own **optional** nested section `[system_prompt.agy] paid_prefix = "allow" | "deny"`, absent = unset; use default/skip-empty and deny unknown fields/values at each layer. Do **not** put a billing field on project `SystemPromptSection`, project `NativeHarness`, site schema, environment-promoted defaults, or user override project manifest. First determine whether there is an eligible main-session lane/request; a project may choose `read` and can never authorize `launch`. For an eligible request: explicit one-shot Vibe choice → optional verified project-specific **user** choice → global **user** choice → only then interactive decision, otherwise read. Do not combine with `--yes`, trust grants, picker selection, agent install approval or corporate route selection. |
| assumed | Does own-file lookup alone prove user authority? | No. Pin the intended absolute settings file independently of selected worktree and reject ambiguous/relative, repo-owned or redirected file/ancestor identities for a paid decision; consider trusted user-pinned overrides, safe acquisition/revalidation on write, and preventing concurrent lost updates. The baseline location override is just `var_os(...).map(PathBuf::from)`; the ordinary editor follows filesystem paths (`location.rs:16–18`; `user_config.rs:473–483,505–523`). Do not silently overwrite malformed config, or claim a persisted allow on failed save; safe outcome is read plus diagnostic. |
| observed | Existing project identity | `crates/vibe-cli/src/commands/user_override.rs:23–85`: Git = canonical absolute `--git-common-dir` plus workspace-relative node; non-Git = selected directory + `.`. `crates/vibe-workspace/src/user_project/stealth.rs:26–85,96–122` clears inherited Git selectors, canonicalizes common-dir and uses node `.` for repo-only selection; the selected target, not override storage path, owns identity. `.../bindings.rs:10–35,60–100,114–119` stores `{kind,root,node}`, unique identities and id/alias/enabled; `crates/vibe-cli/src/commands/user_override.rs:223–242,299–326` explicitly attaches another identity to an existing binding. `crates/vibe-cli/src/commands/prompt/init.rs:101–111` derives group/name or just name from **manifest data** for prose, not authority. |
| assumed | Worktrees, symlinks, moves | Prefer global-only for v1. If scoped choices are required, store them **in own config**, e.g. keyed by opaque user binding id with exact verified identity lookup. Linked worktrees share common-dir; canonicalization unifies alternate symlink spellings, and member nodes stay distinct. Moving a worktree but not common-dir differs from moving the common-dir/repo or a non-Git root: a path key cannot magically survive the latter. Require explicit user-confirmed rebind; don't transfer an allow by path reuse, branch, remote or spoofable group/name. Consider explicitly retiring old identities after a move before a path is reused (baseline bind appends). No implicit binding creation just to launch. |
| observed | Show config | `crates/vibe-cli/src/commands/show/config.rs:27–51,121–135,165–212,215–251,293–362` requires a project; loads declarations, reads the **own** file at `default_path`, distinguishes absent from parse failure, builds a hand-written `ConfigReport`, not serialized `UserConfig`. JSON uses `ctx.emit_json`; human quiet uses a count; normal uses sections and explicitly computed human-only effective rows. `.../show/config/layers.rs:44–128`; `.../show/config/layer_view.rs:32–94` remerges site for TLS/proxy/release; `.../show/config/view.rs:10–27,239–322` shows project, registries, mirrors, layers, environment, invoked-by in its fixture. |
| assumed | What to expose and what breaks | Add one typed report value with explicit configured choice (`unset/allow/deny`) and provenance (`default`, own file or explicit user binding); **not** an implied active paid launch. Surface an invalid own config, never render all user settings, prompt content, or other projects' consents. Add a human row and JSON assertions deliberately; adding an optional field just to `UserConfig` does **not** auto-display it. Existing human fixture constructs `ConfigReport` literally and asserts exact text (`view.rs:240–321`): adding a required report field changes construction, an unconditional visible row changes expected text. A row emitted only for configured values need not change the default rendering. |
| observed | Regression anchors | `crates/vibe-core/src/user_config/tests.rs:45–99,128–172,190–270,333–417,496`; `.../user_config/slot_tests.rs:18–65,108`; `.../user_config/linking.rs:295–341`; `.../user_config/tls.rs:196–208`; `crates/vibe-cli/tests/cli_registry_mgmt.rs:421,474,511,557,653`, `cli_site_layer_views.rs:146,215`, `cli_app_version_select.rs:183`. Unknown-section tests reject unrelated keys, not every future section; old binaries with `deny_unknown_fields` will reject *new nonempty* config. |
| unknown | Test result | No product build/test was run and no product file changed; new-field compatibility is conditional, not a reported pass. Test old absent → identical serialization, explicit allow/deny round-trip, typo rejection, comment-preserving unrelated edits, explicit config path, malformed own/site behavior, and no effect from a project/site request. |

## 2. Cross-crate decision table

**observed** — `AgentRow` has independent `harness`, `projection`, `preset`, `specdoc`, `reference_binding` fields. At baseline Gemini is **preset only in this registry**, and has a separate `wt exec` adapter; it is not a `HarnessKind`, specdoc condition, or projection. See `crates/vibe-core/src/agent_ids.rs:39–56,105–112`. **assumed** — the impact columns below describe proposed changes, not baseline support. **A** = add `agy` either way; **1a** = remove Gemini only from WT; **1b** = also retire its id/preset; **2** = retain current Gemini WT and preset. Keeping Gemini alongside Agy is not promoting it to full `HarnessKind::Gemini`.

| Surface | observed — owner / exact anchors | assumed — required change or deliberate non-change |
|---|---|---|
| Identity/order | `crates/vibe-core/src/agent_ids.rs:12–30,39–56,105–159,168–206` (row indexed by discriminant). `crates/vibe-workspace/tests/agent_vocabulary.rs:7–20`. | A: add distinct id and ordered row; `harness/preset="agy"`; other capabilities independent. 1a/2 keep Gemini row; 1b remove both enum and row, fix length/order. Gemini-negative `from_harness` still valid in all three. |
| Manifest eligibility | `crates/vibe-core/src/manifest/package/system_prompt/harness.rs:34–63,95–119,219–243,258–300`; `.../package/system_prompt.rs:81–131`. Typed per-kind option; four launch defaults, others read. | A: optional Agy table with delivery only; explicitly freeze its requested default separately from user consent. `delivery="launch"` means eligible, never paid permission. Keep `[...harness.gemini]` rejection and fallback `Read` in all options. |
| Dialect + pure flags | `crates/vibe-workspace/src/system_prompt/harness.rs:46–65,65–115,122–192,288–395`; `harness/notes.rs:179–201`; `harness/workers.rs:18–29`; `constraints.rs:142–147,160–190` under same module. | A: add kind, ALL/count/string/parser, conflict list, base-package arm, read/no-slot note, launch plan arm, no worker flags. Do not invent a base or expose unapproved executable flags from pure composition. `ALL` changes block-shape checks; no new entrypoint shape implied. |
| Harness tests | `crates/vibe-workspace/src/system_prompt/harness.rs:60–62` (six); `harness/tests.rs:62–80,121–131,190–208,461–494`; `crates/vibe-cli/tests/cli_prompt_matrix.rs:85,146,525,564,615`. | A: update count, read/launch expectation per policy, new kind round-trip + parity/byte and worker exclusion; preserve negative Gemini assertions. Don't rewrite tests just because they mention Gemini as a file. |
| Agent presets (not launchers) | `crates/vibe-app/src/agents/presets.rs:29–85,92–99,110–140`, `agents/config.rs:226,284–311,327,359,446–454`, `agents/config/refusal_tests.rs:52`, `agents/mod.rs:161–171`; `crates/vibe-cli/tests/cli_app_agents.rs:482–514`, `cli_agent_preset_identity.rs:87–135`. | A: add verified program and interactive/unattended argv templates including the task prompt, update ordered names and error fixtures; ensure neither template injects the paid prefix by default. 1a/2 keep Gemini templates; 1b removes them and changes the Gemini doctest, known names, list output and existing `agents.toml` lookup semantics. Don't silently alias saved Gemini definitions to Agy. |
| Agent CLI, named launchers | `crates/vibe-cli/src/cli/agent.rs:24–94`; `commands/agent.rs:42–154,245–281,436–487`; `commands/agent/launchers.rs:54–120,133–167`; `commands/agent/tests.rs:12–49,91–136,246–271,284`; `tests/cli_agent_launch.rs:310–366,622–650,666–686` (paths under `crates/vibe-cli/`, `commands/` under `src/`). | A: built-in list comes from `HarnessKind::ALL`, named user definitions may replace built-ins; gate the resolved **kind**, not launcher spelling. `agent add --preset`, `agent presets`, definitions and built-in launcher lists are different views. Update help/error examples/fixture that promise an exhaustive list; synthetic 2-item render fixtures aren't product counts. `kind="gemini"` negative test remains correct for 1a/1b/2. |
| Launch/print other switches | `crates/vibe-cli/src/commands/prompt/{flags.rs:36–99,162–184,288–411,harness_version.rs:109–135,404–412,supplied_base.rs:504–511}`; `crates/vibe-cli/src/cli/prompt.rs:134–147`; `commands/agent/launch/{route.rs:150–215,worker_prefix.rs:11–65,agent_types.rs}`. | A: exhaustive version/replacement-slot matches, `prompt flags` and alias resolution must agree; printing ready-to-paste paid flags is also a billing-facing surface. Refuse unavailable/unauthorized carrier or emit an explicitly bare plan, never prompt from machine output. No automatic corporate proxy, Claude worker type or installation support. |
| WT dispatch/picker | `crates/vibe-cli/src/cli/command.rs:361–362`, `cli/wt.rs:22–44`; `commands/wt/mod.rs:36–57,67–75,102`; `commands/wt_exec.rs:29–44,241–295,301–329`. | A: add actual dialect/program, option grammar, help & error lists, picker and store handling. 1a/1b remove special enum variant/parser, `program`, `GEMINI_SYSTEM_MD`, store flag arm and picker row; 2 retains all of those independently; never map `gemini` to `agy` or inherit `GEMINI_SYSTEM_MD` as Agy's carrier. Prefer one list for picker/error/help. |
| WT tests | `crates/vibe-cli/tests/cli_wt_exec.rs:13–15,75–86,102–173,176–232,249–304,335–376`. | A: update count/matrices, file choice/stealth branch+path, per-kind store flags, no-store parity, deterministic read-only plan, cwd/stdio/exit and child args; cover no-consent separately. 1a/1b replace the Gemini shim used by the real-child test plus the now-removed mode/store expectations; 2 keep it and add independent Agy shim. |
| MCP projection (not a launch side effect) | `crates/vibe-agent-projection/src/agents.rs:135–154,222–289,290–334,351–428,439–477`; `agents/{home_paths.rs:41–81,120–132,203,ambient_paths.rs}`; `agents/vocabulary_tests.rs:6–32`; `pkgskill/projection.rs:263–289,494–502`, `pkgskill/projection/tests.rs:91`. | A: if only prefix launching is qualified, use `projection=None` and explicitly reject `mcp --agent agy`; no write to global Gemini/Agy settings. If full projection is separately approved, add enum/key/id/ALL/count, supported scopes, format, section, payload, config & skill paths, detection, detection-negative and round-trip tests **before** joining `all`. A shared executable family is not evidence for config paths or skill discovery. 1a/1b/2 do not imply any Gemini MCP changes. |
| MCP CLI and inventory | `crates/vibe-cli/src/cli/mcp.rs:31–33,82–85,162–165,203–206`; `commands/mcp/{mod.rs:36–48,99–110,install.rs:147–156,332,install_prompts.rs:65–74,status.rs:56–57,124–125,upgrade.rs:61–67,uninstall.rs:58–64,172–174,activation.rs:9,package_registration/lifecycle.rs:11}`; `cli/mcp_inventory_tests.rs:47–50,170,224–268,311`; `cli/wt.rs:49–65`. | CLI↔MCP inventory classifies **command paths**, not their agent argument: `wt exec` is interactive/shell, `agent` administrative. A new accepted value is not a new MCP tool/leaf. If projection is approved audit all walkers and legacy help lists (some already say six vs actual eight). No new MCP consent-writing or launch tool. |
| Secrets/connection inventory | `crates/vibe-secrets/src/references.rs:20–33`, `references/vocabulary_tests.rs:6–18`; `crates/vibe-connections/src/default_scope.rs:63–78`; `crates/vibe-cli/src/commands/ai/diagnostics.rs:8`, `ai/setup.rs:72,131`; `ai/setup/native_settings.rs:76`, `native_settings/set.rs:307`; `schemas/ai_native_settings.schema.json:39–44`, `schemas/ai_native_settings_set.schema.json:64–69`. | A: **required even for prefix-only**: reference-harness set must equal `AGENTS[*].harness`; adding a row without updating it breaks the equality test. Known identity ≠ supported binding; leave `reference_binding=false` and do not claim a native settings adapter. Check downstream default-scope rows/human & machine output after the new known name. |
| Specdoc, lifecycle | `crates/vibe-specdoc/src/doc.rs:402–409,425–443,455,470`; `crates/vibe-workspace/tests/agent_vocabulary.rs:15–20`; `crates/vibe-lifecycle/src/mechanism/client_vocabulary_tests.rs:7–29`. | A: `specdoc=None` is valid (Hermes/Pi precedent); if `when=agy` is explicitly required, add `CondAgent` variant/ALL/string and round-trip docs/tests. Lifecycle test checks deployed clients are known, not all known harnesses are deployed. Do not add a plugin/skill deployment client or a secret adapter solely for a launcher. |
| Entrypoints, `init`, `check` | `crates/vibe-core/src/manifest/package/system_prompt.rs:172–206,230–267`; `crates/vibe-cli/src/commands/init/{proposal.rs:60–65,helpers.rs:271–280}`; `crates/vibe-check/src/checks/redirect_block.rs:58,263–276`; `crates/vibe-workspace/src/system_prompt/constraints.rs:168–190`. `crates/vibe-cli/src/commands/prompt/init.rs:34–55,92–111` creates the template/frame, not a launcher registry. | **All options leave `EntrypointFile::Gemini`, `GEMINI.md`, its redirects, validation, stealth pointers, and init snapshots untouched.** Do not add an `AGY.md`, rewrite discovery files, or change repo-wide entrypoint checks to accommodate an executable rename. |
| Docs, help, completions | `docs/system-prompt/README.md:115–126,197–199,274–289,378–388,420–429`; `vibevm/vibespecs/common/PROP-076-system-prompt-prefix.xml:22,27,88,91–92`, `PROP-074-user-project.xml:84`, `PROP-064-agent-hooks.xml:9` in same directory; `vibevm/vibespecs/manual-tests/MT-06-agent-hooks.xml:66`. `crates/vibe-wt/src/shell/completion.rs:17–60` derives standalone commands/options from `WtCli`, not host-only `ExecArgs`; `crates/vibe-cli/src/cli/wt.rs:21–44` adds host exec. | A: document distinct Agy request/permission/defaults, aliases, JSON/preview, and applicability; correct current-support lists without rewriting historical measurements. 1a/1b document intentional CLI removal; 1b additionally deprecate/handle old preset selections. 2 describe both executables distinctly. No hardcoded Agy/Gemini values in this completion function; a host positional completion is separate work if desired. |

## 3. One decision for two different launch implementations

| Phase | observed — `vibe agent <launcher>` | observed — `vibe wt exec <agent>` / picker |
|---|---|---|
| Parse and target | External subcommand (`crates/vibe-cli/src/cli/agent.rs:76–95`); launch takes first token, extracts Vibe's `--worker-prefix`, rejects project launchers before opening workspace, resolves settings + `agents.toml`, combines standing args with native tail for admission (`commands/agent/launch.rs:65–104,117–145`). | `cli/wt.rs:30–44` typed `agent`, selector, `dry_run`, `no_store_access`, `last=true` native tail. `commands/wt/mod.rs:36–56,67–75,102`: picker passes `dry_run=false`, `no_store_access=false`, no args. `commands/wt_exec.rs:48–88` resolves current top or one registered non-bare/non-prunable worktree by branch or canonical path, rejects ambiguous/no match. |
| Source / freshness | `launch.rs:144–189,196–230`: select node, rebuild prompt, on failure don't use stale lane; opted out → unchanged command. `prompt/flags.rs:288–411` handles delivery, native/personal lane and gate. `launch.rs:232–273,304–353` native special cases, composed flags, conflict check, write profile/refresh agent types where applicable. | `wt_exec.rs:90–129,231–237`: manifest **existence** at selected worktree wins; otherwise enabled stealth root. Looks directly under that root's `vibevm/vibespecs/boot`, first existing **SYSTEM.md → AGENT-LANE.md → STATIC.xml → STATIC.md → INDEX.md**; canonical regular file must stay inside root. Does not rebuild, parse the node's delivery mode or prove lane fidelity here. Missing boot fails before launch. OpenCode-only replacement inspects locked package without running a binary (`:131–201`). |
| Store and execution | `launch.rs:338–353,368–377,393–409,526–535`: compose standing program/args + wrapper flags + native rest, scrub a Vibe-owned inherited Qwen carrier on bare paths, resolve program. Fall back to the user's launcher, not to an arbitrary project program. | `wt_exec.rs:203–229,296–342,347–380`: derive trusted external roots from **target**, normalize Windows verbatim disk paths only, vary flags by kind, set `VIBE_VIBEDEPS_STORE_ROOT` only when enabled, append native args; dry plan precedes program resolution; live strips inherited Git vars, sets selected cwd and env, uses Unix exec or child status. `--no-store-access` turns off grants, not discovery and not carrier consent. |
| JSON | `launch.rs:275–285,342–353`: ordinary launch becomes the harness; there is no agent plan envelope here. | `cli.rs:147–149`, `cli/wt.rs:36–44`, `wt_exec.rs:347–368`, `tests/cli_wt_exec.rs:75–85,376`: **`--json` alone is not a dry run.** With `--dry-run`, JSON mode emits a plan envelope, otherwise pretty plan text; without dry-run it starts the child. `... -- --json` is forwarded to the child. `worktree` aliases `wt` (`cli/command.rs:361–362`). |

**assumed — integration contract:** share a small pure planner returning `read(reason, provenance)` / `paid(verified carrier descriptor, exact bytes, provenance)` / `needs-interactive-choice(bytes)`. Separate UI/persistence from planning, and activation from preview. Both callers supply the **selected target identity**, eligible main-lane metadata, resolved Agy dialect, explicit user invocation flags, trusted own setting, and interaction mode. WT need not become the ordinary mutating rebuild/launch path; it must not treat a fallback `STATIC.xml`, `INDEX.md`, or `SYSTEM.md` as proof it found the exact composed agent lane. Pin or verify the exact bytes disclosed; on inability to prove lane, version, carrier, or worker exclusion, do not deliver paid content. Existing missing-target errors are not an excuse to try an unrelated destination. An explicit `delivery=read`/opt-out wins even over an `allow`: authorization is permission, not a request to change project behavior.

| assumed — decision to freeze | Required behavior for both entries |
|---|---|
| Explicit flags | Offer `vibe agent <launcher> --allow-paid-prefix` / `--no-paid-prefix` **before the first literal `--`**, stripped from invocation args only; for `wt exec` use dedicated mutually exclusive clap options before `--`. Reject collisions/both switches, `=value` forms and use on non-Agy kinds. After `--`, preserve native tokens/values/order including lookalike names; do not strip from configured launcher arguments or infer consent from native flags. For an option-valued native argument that looks like a wrapper option, document the `--` escape. `commands/agent/launch/worker_prefix.rs:11–37,40–65` supplies the exact-token/delimiter precedent; keep its Claude-only admission. No use of shell-string splitting. |
| Effective user choice | One-shot allow/deny supersedes saved choice **only for that invocation**. Persisted deny/unset noninteractive/EOF/cancel/invalid config → no Vibe paid carrier; eligible saved allow may deliver without prompting (including unattended). Unset + eligible interactive main launch: explicitly show **4×**, exact byte count and target, allow once / always allow / deny once / always deny; default non-paid. Persist only an explicitly chosen durable answer, then activate if allowed. `campaigns/agy-prefix-2026-12/VISION.md:20–25` defines the request; `output.rs:456–461,533` and `output/tests.rs:136–178` under `crates/vibe-cli/src/` distinguish quiet, JSON and unattended. Consider input **and prompt-output** TTY plus native noninteractive modes, not just stdin. |
| `--json`, `--dry-run`, Ctrl-E | Never prompt, write config, activate a carrier or run a harness in a preview. Show mode/decision/provenance/size, no lane text or secrets. Treat global JSON as noninteractive even on a TTY. If `wt exec --json agy` is intended to mean **preview**, change dispatch explicitly and test it separately from `--dry-run --json`; do not advertise that as baseline. Otherwise preserve live-JSON semantics but never infer allow from JSON. Ctrl-E selecting Agy is **not** assent: same gate after target selection; cancel means no paid prefix. |
| Native bypasses, stores and stealth | Check the actually resolved kind for aliases (and the combined native options for a verified carrier conflict); the deny/read/soft paths must not leave Vibe-owned carrier state in inherited env, arguments, or discovery directories. Distinguish user-supplied native arguments from Vibe authorization; if the guarantee also covers a native arg that independently activates a custom prompt, refuse on ambiguity instead of reporting unqualified “no charge”. Gate **before** creating/pointing at any Vibe carrier. In allowed WT plans keep carrier grant separate from the verified external-store grants: `--no-store-access` removes only store grant/env, deny removes only paid carrier; never use a store root to expose the carrier indirectly. Verify native support for repeated `--add-dir`; do not assume one path list or augment untrusted paths. The current WT source changes the bytes, never the consent owner. |
| Minimum comparison tests | Stub executable (no provider calls), identical allow/deny/unset/one-shot combinations for alias and direct agent, in-repo and stealth WT, normal and JSON/quiet/unattended/no-TTY; deterministic `--dry-run` and no executable invocation or files created; picker cancellation and selection independently; pre/post-delimiter flag cases and native values with spaces; config bytes unchanged after one-shot/preview/refusal; explicit `read`, failed verification, external store on/off and Windows path shape; assert actual child's argv/env and no stale paid carrier. |

## 4. Findings for the freeze

1. **HIGH · observed** — WT dry-run is guarded solely by `args.dry_run`, after a separate carrier planner (`crates/vibe-cli/src/commands/wt_exec.rs:231–295,347–360`). **assumed** — a consent check only in `agent/launch.rs` leaves WT/picker uncovered; an operator expecting `--json` to prevent execution could start a live process. Make the preview contract explicit.
2. **HIGH · observed** — ordinary launch rebuilds; WT resolves an existing file in priority order, starts with `SYSTEM.md`, permits fallback fragments and reads stealth overrides (`launch.rs:144–189`, `wt_exec.rs:90–129`). **assumed** — consent to an exact main-lane size cannot authorize substituting a different document; no paid launch when provenance/worker scope cannot be proven.
3. **HIGH · observed** — `load()` has no generic project/site grant, but source authority and durability differ between `save`, `save_to`, and optional explicit paths (`crates/vibe-core/src/user_config.rs:362–398,428–465,493–523`). **assumed** — use verified own-only reads and writes for persistence; invalid or unsafe location must not mint permission.
4. **MED · observed** — `AGENTS`, `HarnessKind::ALL`, preset/projection/specdoc sets and the **separate secret-harness list** have different invariants (section 2). **assumed** — separate a known name from permissions. Retain Gemini WT and preset for compatibility unless the owner explicitly elects removal; at minimum retain preset and entrypoints if only WT support is retired.
5. **MED · observed** — own binding records can have multiple identities; path moves do not update a literal common-dir automatically (`crates/vibe-cli/src/commands/user_override.rs:23–49,313–326`). **assumed** — defer scoped consent or require explicit rebind/retirement; don't choose `group/name` solely to make moves convenient.
6. **LOW · observed** — show-config's exact renderer fixture and hand-built report (`crates/vibe-cli/src/commands/show/config.rs:27–51,320–362`, `show/config/view.rs:239–322`) and fixed preset lists are real compatibility surfaces. **assumed** — test output and round trips separately from parse acceptance; keep `GEMINI.md` intact in both options.
7. **unknown** — selected Gemini retirement policy, Agy project-delivery default, per-project consent scope, live vs preview contract for JSON alone, and qualified native carrier/MCP/preset argv remain freeze or measurement decisions, not facts established by this source audit.

## Evidence index — direct matches, including deliberate non-changes

**observed** — baseline tracked text scan over `crates`, `docs`, `xtask`, `schemas`, `formats`, and canonical common/module/manual-test specs: 137 matched files. Rows index exact source lines for case-insensitive Gemini/Agy/Antigravity names, identity types (`AgentId`, `HarnessKind`, `HarnessTable`, `ExecAgent`, `CondAgent`), `REFERENCE_HARNESSES`, Hermes enum arms, and compact multi-harness lists. Line numbers in a row all belong to that path. This is a match inventory, **not** a proposed mass edit: examples, generated wires, entrypoint filenames, unrelated capabilities, and historical specifications can match without being affected. The decision table above also covers consumers without those literals. **unknown** — a literal search cannot prove completeness for arbitrary indirect references, external packaging, or untracked shell completions.

| Status | File | Lines |
|---|---|---|
| observed | `crates/vibe-agent-projection/src/agents.rs` | 230,234,235,238,239,240,241,242,243,244,245,250,264,277,283,293,304,320,334,402,427,442 |
| observed | `crates/vibe-agent-projection/src/agents/ambient_paths.rs` | 65,92,140,177,225,294,327,539 |
| observed | `crates/vibe-agent-projection/src/agents/home_paths.rs` | 37,38,56,131 |
| observed | `crates/vibe-agent-projection/src/agents/vocabulary_tests.rs` | 26,32 |
| observed | `crates/vibe-agent-projection/src/pkgskill/projection/tests.rs` | 91,475 |
| observed | `crates/vibe-app/src/agents/config.rs` | 446 |
| observed | `crates/vibe-app/src/agents/config/refusal_tests.rs` | 52 |
| observed | `crates/vibe-app/src/agents/mod.rs` | 170,171 |
| observed | `crates/vibe-app/src/agents/presets.rs` | 59,60,61,92,107,118 |
| observed | `crates/vibe-check/src/checks/redirect_block.rs` | 58,263,276 |
| observed | `crates/vibe-check/src/checks/redirect_block/discoverable.rs` | 9 |
| observed | `crates/vibe-check/src/checks/redirect_block/lost_block.rs` | 126,134 |
| observed | `crates/vibe-check/src/checks/redirect_block/neighbours.rs` | 165,171,218,228 |
| observed | `crates/vibe-check/src/lib.rs` | 112 |
| observed | `crates/vibe-cli/src/cli/wt.rs` | 31,32 |
| observed | `crates/vibe-cli/src/commands/agent.rs` | 252 |
| observed | `crates/vibe-cli/src/commands/agent/launch.rs` | 44,81,104,120,243,255,334,368,369,429,488,515 |
| observed | `crates/vibe-cli/src/commands/agent/launch/agent_types.rs` | 7,18,19,40,44 |
| observed | `crates/vibe-cli/src/commands/agent/launch/route.rs` | 14,150,152,160,168,176,184,192,202,205,206,207,208,209 |
| observed | `crates/vibe-cli/src/commands/agent/launch/worker_prefix.rs` | 9,40,45 |
| observed | `crates/vibe-cli/src/commands/agent/launchers.rs` | 29,37,56,68,75 |
| observed | `crates/vibe-cli/src/commands/agent/tests.rs` | 13 |
| observed | `crates/vibe-cli/src/commands/ai/diagnostics.rs` | 62 |
| observed | `crates/vibe-cli/src/commands/ai/setup.rs` | 131 |
| observed | `crates/vibe-cli/src/commands/ai/setup/native_settings.rs` | 76 |
| observed | `crates/vibe-cli/src/commands/ai/setup/native_settings/set.rs` | 24,35,307 |
| observed | `crates/vibe-cli/src/commands/init/helpers.rs` | 279 |
| observed | `crates/vibe-cli/src/commands/init/proposal.rs` | 61 |
| observed | `crates/vibe-cli/src/commands/mcp/install.rs` | 147,149,151 |
| observed | `crates/vibe-cli/src/commands/mcp/mod.rs` | 99,105,110 |
| observed | `crates/vibe-cli/src/commands/mcp/package_registration.rs` | 471 |
| observed | `crates/vibe-cli/src/commands/mcp/package_registration/lifecycle.rs` | 12 |
| observed | `crates/vibe-cli/src/commands/mcp/status.rs` | 57,125 |
| observed | `crates/vibe-cli/src/commands/mcp/uninstall.rs` | 64 |
| observed | `crates/vibe-cli/src/commands/mcp/upgrade.rs` | 67 |
| observed | `crates/vibe-cli/src/commands/prompt/flags.rs` | 23,78,165,166,290,300,309,350 |
| observed | `crates/vibe-cli/src/commands/prompt/harness_version.rs` | 39,105,110,117,124,125,131,211,230,240,282,301,311,322,376,386,392,437,444 |
| observed | `crates/vibe-cli/src/commands/prompt/supplied_base.rs` | 31,79,455,503,505,506,507,508,509,510,532 |
| observed | `crates/vibe-cli/src/commands/prompt/supplied_base/tests.rs` | 99,109,117 |
| observed | `crates/vibe-cli/src/commands/prompt/types.rs` | 10,58 |
| observed | `crates/vibe-cli/src/commands/refactor/convert_source.rs` | 281 |
| observed | `crates/vibe-cli/src/commands/wt/mod.rs` | 38 |
| observed | `crates/vibe-cli/src/commands/wt_exec.rs` | 18,30,31,32,35,40,41,42,43,242,243,246,258,265,269,284,291,292,307,308,311,316 |
| observed | `crates/vibe-cli/src/output.rs` | 318 |
| observed | `crates/vibe-cli/tests/adoption_eval_support/mig_ext.rs` | 30 |
| observed | `crates/vibe-cli/tests/cli_agent_launch.rs` | 635,637,643 |
| observed | `crates/vibe-cli/tests/cli_agent_preset_identity.rs` | 11,121,122,128 |
| observed | `crates/vibe-cli/tests/cli_ai_connections.rs` | 1032 |
| observed | `crates/vibe-cli/tests/cli_app_agents.rs` | 500 |
| observed | `crates/vibe-cli/tests/cli_common_package_inplace.rs` | 197 |
| observed | `crates/vibe-cli/tests/cli_common_package_maintenance.rs` | 93 |
| observed | `crates/vibe-cli/tests/cli_common_package_optional.rs` | 130 |
| observed | `crates/vibe-cli/tests/cli_common_package_optional/default_review.rs` | 1545,2015,2399 |
| observed | `crates/vibe-cli/tests/cli_common_package_optional/workspace.rs` | 67 |
| observed | `crates/vibe-cli/tests/cli_init.rs` | 47,71,75,77,238 |
| observed | `crates/vibe-cli/tests/cli_init/init_package_host_format.rs` | 118,208,238 |
| observed | `crates/vibe-cli/tests/cli_init/init_root_roles.rs` | 68 |
| observed | `crates/vibe-cli/tests/cli_init_detect.rs` | 125 |
| observed | `crates/vibe-cli/tests/cli_normal_directive_once.rs` | 191 |
| observed | `crates/vibe-cli/tests/cli_personal_boot.rs` | 282 |
| observed | `crates/vibe-cli/tests/cli_pkg_cycle.rs` | 139 |
| observed | `crates/vibe-cli/tests/cli_project_cancel.rs` | 146,161 |
| observed | `crates/vibe-cli/tests/cli_prompt.rs` | 463 |
| observed | `crates/vibe-cli/tests/cli_prompt_matrix.rs` | 133,177,188 |
| observed | `crates/vibe-cli/tests/cli_stealth_override.rs` | 108 |
| observed | `crates/vibe-cli/tests/cli_wt_exec.rs` | 14,153,217,363,364,376 |
| observed | `crates/vibe-cli/tests/common/guarded-update-publication.py` | 60 |
| observed | `crates/vibe-cli/tests/golden/display/init-wizard.txt` | 13 |
| observed | `crates/vibe-cli/tests/trinity_w0a_skill.rs` | 14 |
| observed | `crates/vibe-cli/tests/wave1_flow.rs` | 159 |
| observed | `crates/vibe-cli/tests/wave1_host_enrollment.rs` | 172,295 |
| observed | `crates/vibe-connections/src/default_scope.rs` | 63 |
| observed | `crates/vibe-core/src/agent_ids.rs` | 7,8,9,12,25,26,35,36,37,42,55,58,66,74,82,90,98,106,109,114,122,131,138,146,154,164,179,183,187,194,195,196,197,198,206 |
| observed | `crates/vibe-core/src/manifest/mod.rs` | 136 |
| observed | `crates/vibe-core/src/manifest/package.rs` | 75 |
| observed | `crates/vibe-core/src/manifest/package/system_prompt.rs` | 38,123,124,179,180,181,189,206,230,231 |
| observed | `crates/vibe-core/src/manifest/package/system_prompt/harness.rs` | 28,30,32,33,34,39,60,95 |
| observed | `crates/vibe-core/src/manifest/package/system_prompt/tests.rs` | 56,60 |
| observed | `crates/vibe-lifecycle/src/mechanism/client_vocabulary_tests.rs` | 4,23 |
| observed | `crates/vibe-lifecycle/src/mechanism/deploy/plugin/client.rs` | 11 |
| observed | `crates/vibe-lifecycle/src/mechanism/deploy/skill/client.rs` | 26 |
| observed | `crates/vibe-mcp/src/install.rs` | 249,252,267,281,287,299,312,320,321 |
| observed | `crates/vibe-mcp/src/pkg_servers.rs` | 95,127 |
| observed | `crates/vibe-mcp/src/skill_template.md` | 44,289 |
| observed | `crates/vibe-mcp/tests/agents.rs` | 233 |
| observed | `crates/vibe-secrets/src/lib.rs` | 18 |
| observed | `crates/vibe-secrets/src/references.rs` | 20,22,25,32 |
| observed | `crates/vibe-secrets/src/references/native_settings.rs` | 26,36,46 |
| observed | `crates/vibe-secrets/src/references/vocabulary_tests.rs` | 1,7,9 |
| observed | `crates/vibe-specdoc/src/doc.rs` | 386,402,424,425,426,427,428,429,430,431,437,438,439,440,441,442,455,470 |
| observed | `crates/vibe-specdoc/src/xml_doc_tests.rs` | 16,177,179,214 |
| observed | `crates/vibe-workflow/src/tracks/bridge.rs` | 183 |
| observed | `crates/vibe-workflow/src/tracks/deslop/skeptic.rs` | 16 |
| observed | `crates/vibe-workspace/src/boot_artifacts.rs` | 16,97,311 |
| observed | `crates/vibe-workspace/src/boot_artifacts/inverse_tests.rs` | 39,50 |
| observed | `crates/vibe-workspace/src/boot_artifacts/redirect.rs` | 2,28 |
| observed | `crates/vibe-workspace/src/boot_artifacts/transaction/journal.rs` | 179 |
| observed | `crates/vibe-workspace/src/boot_artifacts/transaction/roles.rs` | 38,66,89 |
| observed | `crates/vibe-workspace/src/boot_artifacts/transaction/selector.rs` | 32 |
| observed | `crates/vibe-workspace/src/errors.rs` | 379 |
| observed | `crates/vibe-workspace/src/install/bootgen/hybrid_emit.rs` | 241 |
| observed | `crates/vibe-workspace/src/install/bootgen/replay_publish/tests.rs` | 184 |
| observed | `crates/vibe-workspace/src/system_prompt.rs` | 105 |
| observed | `crates/vibe-workspace/src/system_prompt/constraints.rs` | 35,110,113,125,143,197 |
| observed | `crates/vibe-workspace/src/system_prompt/constraints/tests.rs` | 75,84,97,109 |
| observed | `crates/vibe-workspace/src/system_prompt/harness.rs` | 27,55,57,58,59,60,61,62,65,86,88,89,90,91,92,93,94,101,102,103,104,105,106,124,130,137,148,151,166,173,174,175,176,177,191,289,309,324,349,385,392 |
| observed | `crates/vibe-workspace/src/system_prompt/harness/notes.rs` | 22,179,181,182,186,193 |
| observed | `crates/vibe-workspace/src/system_prompt/harness/tests.rs` | 43,63,64,66,73,89,113,116,122,124,137,190,202,217,235,263,276,277,285,288,301,335,463,464,465,466,484,487 |
| observed | `crates/vibe-workspace/src/system_prompt/harness/workers.rs` | 11,18,20,24,25,26,27,28 |
| observed | `crates/vibe-workspace/src/system_prompt/tests.rs` | 186,192,197,200 |
| observed | `crates/vibe-workspace/src/system_prompt/verify.rs` | 27 |
| observed | `crates/vibe-workspace/src/user_project/stealth.rs` | 18 |
| observed | `crates/vibe-workspace/src/vibedeps/instruction_block.rs` | 3,92 |
| observed | `crates/vibe-workspace/tests/agent_vocabulary.rs` | 3,4,8,17 |
| observed | `crates/vibe-wt/src/cli/dispatch/selection.rs` | 99 |
| observed | `crates/vibe-wt/src/picker/mod.rs` | 26 |
| observed | `crates/vibe-wt/src/picker/model.rs` | 142 |
| observed | `crates/vibe-wt/src/picker/render.rs` | 163 |
| observed | `docs/system-prompt/README.md` | 115,409,412,426,428,750,753,758 |
| observed | `schemas/ai_native_settings.schema.json` | 68 |
| observed | `schemas/ai_native_settings_set.schema.json` | 87 |
| observed | `vibevm/vibespecs/common/PROP-000.xml` | 158 |
| observed | `vibevm/vibespecs/common/PROP-013-periodic-health-audit.xml` | 70 |
| observed | `vibevm/vibespecs/common/PROP-048-tokenomics.xml` | 41 |
| observed | `vibevm/vibespecs/common/PROP-051-refactor-umbrella.xml` | 99,177 |
| observed | `vibevm/vibespecs/common/PROP-055-chatgpt-campaign-execution.xml` | 43,46 |
| observed | `vibevm/vibespecs/common/PROP-056-scraped-project-export.xml` | 247,254 |
| observed | `vibevm/vibespecs/common/PROP-064-agent-hooks.xml` | 5,9 |
| observed | `vibevm/vibespecs/common/PROP-074-user-project.xml` | 84 |
| observed | `vibevm/vibespecs/common/PROP-076-system-prompt-prefix.xml` | 22,27,86,88,91,92,97,98,168 |
| observed | `vibevm/vibespecs/common/PROP-085-guest-coexistence.xml` | 5,12 |
| observed | `vibevm/vibespecs/common/PROP-094-host-adoption-neon-and-accelerators.xml` | 15,16 |
| observed | `vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml` | 30 |
| observed | `vibevm/vibespecs/modules/README.md` | 92 |
| observed | `vibevm/vibespecs/modules/vibe-workspace/PROP-009-loading-model.xml` | 77,81,174,209 |
| observed | `vibevm/vibespecs/modules/vibe-workspace/PROP-012-managed-redirect-block.xml` | 12,18,46,126,143 |
| observed | `vibevm/vibespecs/modules/vibe-workspace/PROP-053-clean-verb.xml` | 18 |
