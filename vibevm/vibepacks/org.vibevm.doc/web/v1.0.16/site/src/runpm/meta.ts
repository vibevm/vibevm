/** @scope spec://org.vibevm.core/vibevm/common/PROP-057#SEO-STRUCTURED-DATA */

/**
 * What the runpm page tells a crawler it is: the `<title>` and the
 * `description`, in both languages.
 *
 * They live beside the address map for the reason `WHY_META` and
 * `NEWS_META` do: a route composes its head from one table, and nothing
 * else about the page's head is a decision the route takes. Both values
 * are the page's own — the title it heads itself with and the sentence
 * it opens with — moved across unchanged.
 *
 * The structured data is the default `WebPage` the shared head builder
 * gives every subpage. That is deliberate: the site graph belongs to the
 * root and is published there once, and a second `SoftwareApplication`
 * here would be a second answer to «what is this product».
 */

import { RUNPM_STRINGS } from "./i18n.ts";
import type { RunpmLocale } from "./paths.ts";

export type RunpmMeta = {
  readonly title: string;
  readonly description: string;
};

/**
 * Read out of the page's own strings rather than typed a second time:
 * the tab and the search result say what the page says, and a copy here
 * would be a second spelling to keep in step.
 */
export const RUNPM_META: Readonly<Record<RunpmLocale, RunpmMeta>> = {
  en: {
    title: RUNPM_STRINGS.en.title,
    description: RUNPM_STRINGS.en.description,
  },
  ru: {
    title: RUNPM_STRINGS.ru.title,
    description: RUNPM_STRINGS.ru.description,
  },
  ua: {
    title: RUNPM_STRINGS.ua.title,
    description: RUNPM_STRINGS.ua.description,
  },
};
