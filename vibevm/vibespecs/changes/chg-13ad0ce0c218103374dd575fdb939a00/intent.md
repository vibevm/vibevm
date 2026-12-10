# Intent — Unified Vibe SpecDoc Grammar in OpenSpec & SpecKit Dialects

Enable OpenSpec (`openspec/2.2`) and SpecKit (`speckit/1.4`) specifications to author the full VibeVM Markdown specification grammar (`##FACT-ID` / `@fact:FACT-ID`, `@fact/code:FACT-ID` + bound code fences, `@status:<stage>/<state>` / `@<stage>[/<state>]` / `<status .../>`, `@requires:<kind>[,...]`, section `@relates:<verb> <spec_uri>`, and `{#id kind=... key="..." label="..."}` heading attributes on eligible non-structural headings) via `vibe-specdoc` / `progress-core`, while preserving 100% zero-breaking backward compatibility with vanilla upstream OpenSpec CLI and GitHub Spec Kit repositories and wiring full end-to-end support across `vibe-facts` / `FactsSyncCheck`, `vibe where`, `vibe coverage`, `specmap`, and Normal / Isolated Stealth / Overlay Stealth / linked Git worktree topologies.

Spec anchors:
- `spec://org.vibevm.core/vibevm/common/PROP-081#UNIFIED-SPECDOC-IN-DIALECTS`
- `spec://org.vibevm.core/vibevm/common/PROP-082#OPENSPEC-VIBESPECDOC-ENRICHMENT`
- `spec://org.vibevm.core/vibevm/common/PROP-083#SPECKIT-VIBESPECDOC-ENRICHMENT`
