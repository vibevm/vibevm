/** @scope spec://org.vibevm.core/vibevm/common/PROP-057#SEO-CANONICAL-HREFLANG */

/**
 * What the runpm page promises that nothing else on this site can check
 * for it.
 *
 * Three things here are unusual enough to be worth asserting. The page
 * has a third language the site's own types do not carry, and the whole
 * arrangement rests on `ua` being an address and `uk` being a language —
 * a confusion that would show up as a page a Ukrainian search index
 * silently ignores, months later, with nothing red anywhere. Its field
 * of packages is drawn from a seed rather than written out, so «the
 * same drawing every time» is a property and not an observation. And its
 * `hreflang` set is composed here rather than by the shared builder, so
 * the reciprocity the rest of the domain gets for free has to be
 * demonstrated.
 */

import assert from "node:assert/strict";
import test from "node:test";

import { runpmHead } from "./head.ts";
import { RUNPM_BAR, RUNPM_STRINGS } from "./i18n.ts";
import {
  RUNPM_LABEL,
  RUNPM_LANGUAGE,
  RUNPM_LOCALES,
  type RunpmLocale,
  runpmHref,
  runpmLocaleOf,
} from "./paths.ts";
import { trackBoxes } from "./track.ts";

test("the three addresses are the site's map with a third row", () => {
  assert.deepEqual([...RUNPM_LOCALES], ["en", "ru", "ua"]);
  assert.equal(runpmHref("en"), "/runpm/");
  assert.equal(runpmHref("ru"), "/ru/runpm/");
  assert.equal(runpmHref("ua"), "/ua/runpm/");
});

test("`ua` is an address and `uk` is the language", () => {
  /* The segment and the label a reader sees are the owner's; the tag a
     machine reads is BCP-47's. Mixing them is the one mistake here that
     nothing downstream would catch. */
  assert.equal(RUNPM_LABEL.ua, "UA");
  assert.equal(RUNPM_LANGUAGE.ua, "uk");
  assert.equal(RUNPM_LANGUAGE.en, "en");
  assert.equal(RUNPM_LANGUAGE.ru, "ru");
  assert.equal(runpmHref("ua").includes("/uk/"), false);
});

test("the address says which language a page is in", () => {
  assert.equal(runpmLocaleOf("/runpm/"), "en");
  assert.equal(runpmLocaleOf("/ru/runpm/"), "ru");
  assert.equal(runpmLocaleOf("/ua/runpm/"), "ua");
  /* Everything else on the domain is somebody else's question. */
  assert.equal(runpmLocaleOf("/"), null);
  assert.equal(runpmLocaleOf("/ru/"), null);
  assert.equal(runpmLocaleOf("/why/zap/"), null);
  assert.equal(runpmLocaleOf("/doc/"), null);
  assert.equal(runpmLocaleOf("/runpm"), null);
});

test("every page names every page, and English is the default", () => {
  for (const locale of RUNPM_LOCALES) {
    const head = runpmHead(locale);
    const links = head.links ?? [];
    const alternates = links.filter((link) => link.rel === "alternate");
    const tags = alternates
      .map((link) => link.hreflang)
      .filter((tag) => tag !== undefined);
    assert.deepEqual(tags, ["en", "ru", "uk", "x-default"]);
    for (const other of RUNPM_LOCALES) {
      const named = alternates.find(
        (link) => link.hreflang === RUNPM_LANGUAGE[other],
      );
      assert.equal(named?.href?.endsWith(runpmHref(other)), true);
    }
    const fallback = alternates.find((link) => link.hreflang === "x-default");
    assert.equal(fallback?.href?.endsWith(runpmHref("en")), true);
    /* Its own address, and no other page's. */
    const canonical = links.find((link) => link.rel === "canonical");
    assert.equal(canonical?.href?.endsWith(runpmHref(locale)), true);
  }
});

test("the head declares the faces the first screen is made of", () => {
  const preloads = (locale: RunpmLocale): string[] =>
    (runpmHead(locale).links ?? [])
      .filter((link) => link.rel === "preload")
      .map((link) => link.href ?? "");
  assert.deepEqual(preloads("en"), [
    "/fonts/Geologica-latin.woff2",
    "/fonts/Inter-latin.woff2",
  ]);
  for (const locale of ["ru", "ua"] as const) {
    assert.equal(
      preloads(locale).includes("/fonts/Inter-cyrillic.woff2"),
      true,
    );
  }
});

test("the page carries no inline script of its own", () => {
  /* The field is drawn by the server and the Copy buttons are the
     framework's own lazy chunks. An inline script appearing here would
     be a hash the Content-Security-Policy has to grow for a page that
     does not need one. */
  for (const locale of RUNPM_LOCALES) {
    const inline = (runpmHead(locale).scripts ?? []).filter(
      (script) => "dangerouslySetInnerHTML" in script,
    );
    assert.equal(inline.length, 1);
    const only = JSON.parse(
      String(inline[0]?.dangerouslySetInnerHTML ?? ""),
    ) as { "@type"?: unknown };
    assert.equal(only["@type"], "WebPage");
  }
});

test("the language bar is one sentence naming all three languages", () => {
  const sentence = (locale: RunpmLocale): string =>
    RUNPM_BAR[locale].map((part) => part.text).join("");
  assert.equal(
    sentence("en"),
    "This page is available in English, Russian and Ukrainian.",
  );
  assert.equal(
    sentence("ru"),
    "Эта страница есть на русском, английском и украинском.",
  );
  assert.equal(
    sentence("ua"),
    "Ця сторінка є українською, англійською та російською.",
  );
  for (const locale of RUNPM_LOCALES) {
    /* Every language is a link, the one being read included: the bar
       ranks none of them (owner). */
    const targets = RUNPM_BAR[locale].flatMap((part) =>
      part.kind === "link" ? [part.locale] : [],
    );
    assert.deepEqual([...targets].sort(), ["en", "ru", "ua"]);
    assert.equal(targets[0], locale);
  }
});

test("the field is drawn from a seed and is the same drawing twice", () => {
  const once = trackBoxes();
  const again = trackBoxes();
  assert.deepEqual(once, again);
  /* Five packages run and the rest stand. A runner is the only one with
     a tilt, speed lines and a shadow, and the three travel together. */
  const running = once.filter((box) => box.transform !== null);
  assert.equal(running.length, 5);
  for (const box of once) {
    const runs = box.transform !== null;
    assert.equal(box.lines !== null, runs);
    assert.equal(box.shadow !== null, runs);
    assert.equal(box.shapes.length, 7);
  }
  assert.equal(once.length > running.length, true);
});

test("both languages of the manifesto keep their own asymmetries", () => {
  /* The English manifesto carries two paragraphs the others do not, and
     the Ukrainian further-reading note points at the Russian text under
     its Russian title because the story has no Ukrainian edition. They
     are the owner's words; a port that evened them out would be a
     rewrite. */
  const why = (locale: RunpmLocale) =>
    RUNPM_STRINGS[locale].manifesto[3]?.body ?? [];
  assert.equal(why("en").length, 4);
  assert.equal(why("ru").length, 2);
  assert.equal(why("ua").length, 2);
  assert.equal(
    why("en").some(
      (part) => part.kind === "pull" && part.html === "But we can.",
    ),
    true,
  );
  assert.equal(why("ua")[1]?.html.includes("«Я — это другое дело»"), true);
  assert.equal(why("ru")[1]?.html.includes("«Я — это другое дело»"), true);
  /* The project is named and linked in the last section of all three,
     and in all three signatures. */
  for (const locale of RUNPM_LOCALES) {
    assert.equal(why(locale)[0]?.html.includes(">VibeVM</a>"), true);
    assert.equal(RUNPM_STRINGS[locale].footHtml.includes(">VibeVM</a>"), true);
  }
});
