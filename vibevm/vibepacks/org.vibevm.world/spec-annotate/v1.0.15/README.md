# Annotate specifications in place {#root}

Use `vibe-annotate-specs` to give each decision a stable address while keeping the document usable by its original tools. The skill covers native VibeVM Markdown, OpenSpec 2.2 and SpecKit 1.4. No code annotation is required.

## Install {#INSTALL}

Add this entry to the consumer's `vibe.toml`:

```toml
[requires.packages]
"flow:org.vibevm.world/spec-annotate" = "=1.0.15"
```

From the consumer root, install the package, then project its skill for Codex:

```sh
vibe install --offline --registry <registry-dir>
vibe skill install --offline --skill vibe-annotate-specs --agent codex --yes
```

Start at `.agents/skills/vibe-annotate-specs/SKILL.md`; the four guides in `references/` give worked examples.
