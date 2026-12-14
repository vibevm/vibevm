/** @scope spec://org.vibevm.core/vibevm/common/PROP-057#SITE-ONE-SITE */

import { component$ } from "@qwik.dev/core";
import type { DocumentHead } from "@qwik.dev/router";

import { Runpm } from "../../../runpm/index.tsx";
import { runpmHead } from "../../../runpm/head.ts";

/** `https://vibevm.org/ru/runpm/` — the Russian page for runpm. */
export default component$(() => <Runpm locale="ru" />);

export const head: DocumentHead = runpmHead("ru");
