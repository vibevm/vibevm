/** @scope spec://org.vibevm.core/vibevm/common/PROP-057#SITE-ONE-SITE */

import { component$ } from "@qwik.dev/core";
import type { DocumentHead } from "@qwik.dev/router";

import { Runpm } from "../../../runpm/index.tsx";
import { runpmHead } from "../../../runpm/head.ts";

/**
 * `https://vibevm.org/ua/runpm/` — the Ukrainian page for runpm, and the
 * only `/ua/` address this domain has.
 *
 * The segment is `ua` and the language is `uk`: the owner chose what a
 * reader types and sees, and BCP-47 decides what `<html lang>` and every
 * `hreflang` carry. Both live in `runpm/paths.ts`, which is also the
 * reason this third language does not appear in the site's own `Locale`
 * — see the note there.
 */
export default component$(() => <Runpm locale="ua" />);

export const head: DocumentHead = runpmHead("ua");
