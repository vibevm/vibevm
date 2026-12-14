/** @scope spec://org.vibevm.core/vibevm/common/PROP-057#SEO-CANONICAL-HREFLANG */

/**
 * What a runpm page declares about itself.
 *
 * It is the same contract every marketing address of this domain keeps —
 * `canonical`, a reciprocal `hreflang` set, `x-default` on the English
 * address, Open Graph, the Twitter card, a `WebPage` graph, the icon,
 * the agent index and the analytics tag — written here rather than taken
 * from `landing/head.ts`, and the reason is one word long: three.
 *
 * The shared builder is a statement about a site with two languages. Its
 * `Locale` is `"en" | "ru"`, its `hreflang` set is a pair, and every
 * helper built on it — the chrome's switch, the sitemap's weights,
 * `localePath` — says the same thing. This page has a third language,
 * and the owner's instruction is that the third stays inside this page
 * rather than being pushed through the site's own types: widening them
 * for one address would give every other address a third spelling that
 * nothing answers, and would put a language in the header's switch that
 * the site is not written in.
 *
 * So the tags are composed here, out of the same parts — `SITE`,
 * `href`, `analytics`, the identity table — and the one thing that
 * differs from the shared builder's output is the size of the `hreflang`
 * set. Two further differences are deliberate and are this page's own:
 *
 * No `theme-color`. The shared builder paints the browser's chrome with
 * the site's ink, and this page is white: a dark strip over a paper page
 * is the design system reaching a page that stepped out of it.
 *
 * Its own font preloads. The builder preloads what the LANDING's first
 * screen is made of — Spectral and Inter — and this page's is made of
 * Geologica and Inter. A preload of a face the page never sets is a
 * download nobody uses; a face the first screen does set without one is
 * the flash preloads exist to prevent. Cyrillic is preloaded only where
 * the first screen is in it, and only for Inter: the word in the hero is
 * `runpm` in every language, so the display face is wanted in Latin on
 * all three pages, and Geologica's Cyrillic is first needed below the
 * fold.
 */

import type { DocumentHeadValue } from "@qwik.dev/router";

import { SITE } from "../config.ts";
import { PROJECT_NAME } from "../landing/identity.ts";
import { href } from "../lib/href.ts";
import { analytics } from "../seo/analytics.ts";
import { RUNPM_META } from "./meta.ts";
import {
  RUNPM_LANGUAGE,
  RUNPM_LOCALES,
  RUNPM_OG_LOCALE,
  type RunpmLocale,
  runpmHref,
} from "./paths.ts";

/** The absolute address of one of the three pages. */
function absolute(locale: RunpmLocale): string {
  return `${SITE.origin}${runpmHref(locale)}`;
}

/** The faces this page's first screen is actually made of. */
function fontPreloads(locale: RunpmLocale): readonly string[] {
  const shared = ["Geologica-latin.woff2", "Inter-latin.woff2"];
  if (locale === "en") return shared;
  return [...shared, "Inter-cyrillic.woff2"];
}

/**
 * The smaller true thing a subpage says about itself.
 *
 * The site graph — the `SoftwareApplication`, the languages, the
 * website — belongs to the root and is published there once
 * (`landing/head.ts`). A page of the site says that it is a page, what
 * it is called, which language it is in, and whose site it is part of.
 */
function pageGraph(locale: RunpmLocale): string {
  const meta = RUNPM_META[locale];
  return JSON.stringify({
    "@context": "https://schema.org",
    "@type": "WebPage",
    name: meta.title,
    url: absolute(locale),
    description: meta.description,
    inLanguage: RUNPM_LANGUAGE[locale],
    isPartOf: { "@type": "WebSite", name: PROJECT_NAME, url: SITE.origin },
  });
}

/** The head of one runpm page. */
export function runpmHead(locale: RunpmLocale): DocumentHeadValue {
  const meta = RUNPM_META[locale];
  const canonical = absolute(locale);
  // One card per language, drawn from this page's own header: the mark,
  // the word, the tag line in the reader's language and the install line.
  // The domain's `og.png` is the dark VibeVM card and says nothing of runpm.
  const image = `${SITE.origin}${href(`runpm/og-${locale}.png`)}`;
  const title = meta.title;

  return {
    title,
    meta: [
      { name: "description", content: meta.description },
      { property: "og:type", content: "website" },
      { property: "og:site_name", content: PROJECT_NAME },
      { property: "og:locale", content: RUNPM_OG_LOCALE[locale] },
      { property: "og:url", content: canonical },
      { property: "og:title", content: title },
      { property: "og:description", content: meta.description },
      { property: "og:image", content: image },
      { property: "og:image:type", content: "image/png" },
      { property: "og:image:width", content: "1200" },
      { property: "og:image:height", content: "630" },
      { property: "og:image:alt", content: `runpm — ${meta.description}` },
      { name: "twitter:card", content: "summary_large_image" },
      { name: "twitter:title", content: title },
      { name: "twitter:description", content: meta.description },
      { name: "twitter:image", content: image },
      { name: "twitter:image:alt", content: `runpm — ${meta.description}` },
    ],
    links: [
      { rel: "canonical", href: canonical },
      ...RUNPM_LOCALES.map((one) => ({
        rel: "alternate",
        hreflang: RUNPM_LANGUAGE[one],
        href: absolute(one),
      })),
      /* English is `x-default` because it is the address the other two
         are directories under — the site's own map, and the one a reader
         of a fourth language is sent to. */
      { rel: "alternate", hreflang: "x-default", href: absolute("en") },
      { rel: "icon", href: href("favicon.svg"), type: "image/svg+xml" },
      {
        rel: "alternate",
        type: "text/plain",
        href: href("llms.txt"),
        title: "llms.txt",
      },
      ...fontPreloads(locale).map((face) => ({
        rel: "preload",
        href: href(`fonts/${face}`),
        as: "font",
        type: "font/woff2",
        crossorigin: "",
      })),
    ],
    scripts: [
      {
        type: "application/ld+json",
        dangerouslySetInnerHTML: pageGraph(locale),
      },
      ...analytics(),
    ],
  };
}
