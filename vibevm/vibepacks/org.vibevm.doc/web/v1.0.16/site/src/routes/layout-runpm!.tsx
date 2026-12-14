/** @scope spec://org.vibevm.core/vibevm/common/PROP-057#SITE-ONE-SITE */

import { Slot, component$ } from "@qwik.dev/core";

/**
 * The frame the runpm addresses wear, which is no frame at all — and the
 * name of this file is the mechanism.
 *
 * Qwik Router gives a route the chain of `layout.tsx` files above it
 * unless the route asks for a named one: a file called `index@runpm`
 * takes `layout-runpm` instead. That is how `/runpm/`, `/ru/runpm/` and
 * `/ua/runpm/` sit in the same route tree as the documentation and the
 * rest of the landing while wearing neither the manual's chrome nor the
 * landing's.
 *
 * It is empty on purpose, and the emptiness is the whole content of the
 * decision. `layout-landing!.tsx` carries the way into the manual, the
 * two source mirrors and the language switch; this page carries its own
 * nav, its own language switch and its own signature, in its own face
 * and on its own white ground. A layout here would be a second header
 * above the one the page already has.
 *
 * The `!` says «this layout is the top» — the chain above it does not
 * run. The pinned beta does not honour that and says so on every build,
 * so `routes/layout.tsx` asks the one question it can answer without
 * knowing anything about this page — «is this address the
 * documentation's» — and steps aside for everything that is not. Both
 * halves of that arrangement go away together the day the router's own
 * mechanism works.
 */
export default component$(() => <Slot />);
