/** @scope spec://org.vibevm.core/vibevm/common/PROP-057#SITE-ONE-SITE */

/**
 * The three addresses of the runpm landing, and the one place this page
 * disagrees with the rest of the domain about what a language is.
 *
 * The site has two languages — `landing/i18n.ts` says so in its `Locale`
 * type, and every helper built on it, from the chrome's switch to the
 * sitemap's weights, is a statement about those two. This page has
 * three, and widening `Locale` to accommodate one page would be the
 * tail wagging the dog: every address of the domain would acquire a
 * third spelling that nothing answers, and the language switch in the
 * header would offer a language the site is not written in.
 *
 * So the third language is held HERE, in the module that has it, and
 * nothing outside this directory learns about it except the one place
 * that cannot be told anything else — `entry.ssr.tsx`, which writes
 * `<html lang>` from the address before any component runs.
 *
 * **`ua` is an address and `uk` is a language.** The owner chose the
 * segment and the label a reader sees; `uk` is what BCP-47 calls the
 * Ukrainian language, and it is what `<html lang>` and every `hreflang`
 * must carry, because those two are read by machines that know the
 * register and not by people who know the country code. Keeping both is
 * not a redundancy — it is the whole reason this table exists, and the
 * one spelling of each.
 */

import { href } from "../lib/href.ts";

/** The three spellings of this page, in the order the switch offers them. */
export const RUNPM_LOCALES = ["en", "ru", "ua"] as const;

/** Which of the three a page is — an address, not a language tag. */
export type RunpmLocale = (typeof RUNPM_LOCALES)[number];

/**
 * The language each address is written in, as BCP-47 spells it.
 *
 * Two of the three are their own tag and the third is not: `ua` is the
 * country and `uk` is the language. Everything a machine reads — the
 * container's `lang`, every `hreflang` annotation, the Open Graph
 * locale — comes from this side of the table; everything a reader sees
 * comes from the other.
 */
export const RUNPM_LANGUAGE: Readonly<Record<RunpmLocale, string>> = {
  en: "en",
  ru: "ru",
  ua: "uk",
};

/** The same table read the other way: a language tag back to its address. */
export const RUNPM_LOCALE_OF_LANGUAGE: Readonly<Record<string, RunpmLocale>> = {
  en: "en",
  ru: "ru",
  uk: "ua",
};

/** What the switch in the corner prints, which is the address upper-cased. */
export const RUNPM_LABEL: Readonly<Record<RunpmLocale, string>> = {
  en: "EN",
  ru: "RU",
  ua: "UA",
};

/** Open Graph's spelling of each, which wants a territory and an underscore. */
export const RUNPM_OG_LOCALE: Readonly<Record<RunpmLocale, string>> = {
  en: "en_US",
  ru: "ru_RU",
  ua: "uk_UA",
};

/**
 * The path of the page inside its language, root-relative, without the
 * language in front and with the trailing slash every page address on
 * this site carries (`##SITE-TRAILING-SLASH`).
 */
export function runpmPath(): string {
  return "runpm/";
}

/**
 * The directory a language sits in, English at the root — the site's own
 * map (D-06), with a third row the site's own `localePath` has no reason
 * to carry.
 */
export function runpmLocalePath(locale: RunpmLocale): string {
  return locale === "en" ? "" : `${locale}/`;
}

/** The address a link to the page carries, in one language. */
export function runpmHref(locale: RunpmLocale): string {
  return href(`${runpmLocalePath(locale)}${runpmPath()}`);
}

/**
 * Which of the three addresses a served path is, or `null` when it is
 * not one of them at all.
 *
 * `entry.ssr.tsx` is the one caller: `<html lang>` is a container
 * attribute written before any component runs, so no route can set it
 * and the address is the only thing that knows the answer. Asking this
 * module rather than widening `localeFromPath` is what keeps the third
 * language inside the one page that has it.
 */
export function runpmLocaleOf(pathname: string): RunpmLocale | null {
  const wanted = `/${runpmPath()}`;
  for (const locale of RUNPM_LOCALES) {
    if (pathname === `/${runpmLocalePath(locale)}${runpmPath()}`) return locale;
  }
  return pathname === wanted ? "en" : null;
}
