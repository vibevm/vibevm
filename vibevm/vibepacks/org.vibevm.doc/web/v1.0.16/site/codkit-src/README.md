# Codkit landing and documentation — source

The pages under `site/public/codkit/`, `site/public/ru/codkit/` and
`site/public/ua/codkit/` are generated. Do not edit them by hand: change the
source here and rebuild.

- `build_codkit.py` — the generator: layout, styles, script and the base texts
  of the landing in English, Russian and Ukrainian.
- `owner_texts.py` — the owner's wording of the landing. It overrides the base
  texts; the Russian text is the original, English and Ukrainian follow it.
- `docs_src/<lang>/<slug>.json` — the documentation pages.
- `og/` — social preview cards, 1200×630.
- `assets/` — fonts and the GitVerse mark.
- `DOCS-BRIEF.md` — the brief the documentation was written to.

## Rebuild

```
python3 build_codkit.py
```

The result is written to `out/`, laid out like the site root. Copy its three
directories over the generated ones:

```
for d in codkit ru/codkit ua/codkit; do rsync -a --delete out/$d/ ../public/$d/; done
```
