/** @scope spec://org.vibevm.core/vibevm/common/PROP-057#SITE-ONE-SITE */

/**
 * The track under the hero: a field of grey packages standing still and
 * five coloured ones running.
 *
 * The prototype drew it in the browser, from a seeded generator, into an
 * empty `<svg>`. Here it is computed once while the page is rendered and
 * written into the document as shapes — the same numbers out of the same
 * seed, and nothing to run on arrival.
 *
 * That is not a shortcut, it is the site's own rule. Every drawing on
 * the marketing half is markup the server already wrote (`why/zap`,
 * `roadmap`, the landing's field): a picture that needs JavaScript is a
 * picture a reader without it does not get, and one that is generated
 * after hydration is a picture that arrives late on the slowest
 * connection — which is the one that most needs the page to be finished.
 * The generator is deterministic, so a drawing computed here and a
 * drawing computed in a browser are the same drawing.
 *
 * The seed is the prototype's and must stay: change it and the field
 * rearranges itself, which is a visual change nobody asked for.
 */

/** The viewBox the hero's `<svg>` is drawn in. */
export const TRACK_WIDTH = 2400;
export const TRACK_HEIGHT = 300;

/** Where the ground is — the line every package stands on. */
const GROUND = 262;

/** The seed the prototype drew this field with. */
const SEED = 20261214;

/** The ground itself: the band the field stands on. */
export const TRACK_GROUND = {
  d: `M0 ${GROUND}H${TRACK_WIDTH}V${TRACK_HEIGHT}H0Z`,
  fill: "#f5f5f7",
} as const;

/** One face of a package: the front, the lid, the side, the tape. */
export type TrackRect = {
  readonly kind: "rect";
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
  /** The front's corner radius; the tape has none. */
  readonly rx: number | null;
  readonly fill: string;
  readonly opacity: number | null;
};

export type TrackPolygon = {
  readonly kind: "polygon";
  readonly points: string;
  readonly fill: string;
  readonly opacity: number | null;
};

export type TrackShape = TrackRect | TrackPolygon;

/** The speed lines behind a package that is running. */
export type TrackLines = {
  readonly stroke: string;
  readonly strokeWidth: number;
  readonly paths: readonly { readonly d: string; readonly opacity: number }[];
};

/** The shadow a running package throws on the ground. */
export type TrackShadow = {
  readonly cx: number;
  readonly cy: number;
  readonly rx: number;
  readonly ry: number;
};

/** One package of the field, with everything that belongs to it. */
export type TrackBox = {
  /** The tilt a running package is drawn at; `null` when it stands. */
  readonly transform: string | null;
  readonly shapes: readonly TrackShape[];
  readonly lines: TrackLines | null;
  readonly shadow: TrackShadow | null;
};

/**
 * The prototype's generator, kept exactly — a 32-bit mix whose output is
 * the field's arrangement.
 *
 * It is written out rather than replaced by anything nicer because the
 * numbers it produces ARE the drawing: a different generator with the
 * same statistics would be a different field, and the only honest way to
 * move a seeded picture is to move the seed and the arithmetic with it.
 */
function generator(): () => number {
  let state = SEED;
  return () => {
    state =
      Math.imul(state ^ (state >>> 15), 2246822507) ^
      Math.imul(state ^ (state >>> 13), 3266489909);
    state ^= state >>> 16;
    return (state >>> 0) / 4294967296;
  };
}

/** A polygon's `points`, in the order and the spelling the prototype wrote. */
function points(corners: readonly (readonly [number, number])[]): string {
  return corners.map((corner) => corner.join(" ")).join(" ");
}

/** The three speed lines: how high, how long, how strong. */
const SPEED_LINES: readonly (readonly [number, number, number])[] = [
  [0.86, 0.95, 0.95],
  [0.56, 0.6, 0.6],
  [0.26, 0.82, 0.35],
];

/** One package: the four faces, the tape, and a runner's lines and shadow. */
function box(x: number, size: number, fill: string, run: boolean): TrackBox {
  const depth = size * 0.3;
  const y = GROUND - (run ? size * 0.16 : 0);
  const lid = points([
    [x, y - size],
    [x + depth, y - size - depth],
    [x + size + depth, y - size - depth],
    [x + size, y - size],
  ]);
  const side = points([
    [x + size, y - size],
    [x + size + depth, y - size - depth],
    [x + size + depth, y - depth],
    [x + size, y],
  ]);
  /* The tape: across the top, a short tongue down the front. */
  const tape = size * 0.16;
  const centre = x + size / 2;

  const shapes: readonly TrackShape[] = [
    {
      kind: "rect",
      x,
      y: y - size,
      width: size,
      height: size,
      rx: size * 0.04,
      fill,
      opacity: null,
    },
    { kind: "polygon", points: lid, fill, opacity: null },
    { kind: "polygon", points: lid, fill: "#fff", opacity: 0.38 },
    { kind: "polygon", points: side, fill, opacity: null },
    { kind: "polygon", points: side, fill: "#000", opacity: 0.09 },
    {
      kind: "polygon",
      points: points([
        [centre - tape / 2, y - size],
        [centre - tape / 2 + depth, y - size - depth],
        [centre + tape / 2 + depth, y - size - depth],
        [centre + tape / 2, y - size],
      ]),
      fill: "#fff",
      opacity: 0.55,
    },
    {
      kind: "rect",
      x: centre - tape / 2,
      y: y - size,
      width: tape,
      height: size * 0.2,
      rx: null,
      fill: "#fff",
      opacity: 0.45,
    },
  ];

  if (!run) {
    return { transform: null, shapes, lines: null, shadow: null };
  }
  return {
    transform: `rotate(-9 ${x + size / 2} ${y})`,
    shapes,
    lines: {
      stroke: fill,
      strokeWidth: Math.max(2.5, size * 0.065),
      paths: SPEED_LINES.map(([height, length, opacity]) => ({
        d: `M${x - size * 0.22} ${y - size * height}h${-size * length}`,
        opacity,
      })),
    },
    shadow: { cx: centre + depth / 2, cy: GROUND + 3, rx: size * 0.5, ry: 3 },
  };
}

/** Where the five running packages stand, and in which colour. */
const RUNNERS: readonly (readonly [number, string, number])[] = [
  [330, "var(--rp-run-4)", 70],
  [760, "var(--rp-run-3)", 82],
  [1180, "var(--rp-run-0)", 100],
  [1560, "var(--rp-run-1)", 78],
  [1990, "var(--rp-run-2)", 66],
];

/**
 * The whole field, in document order: the standing packages from left to
 * right, then the five that run.
 *
 * The runners are drawn last and therefore on top, which is the only
 * thing about the order that matters to the picture — and the order the
 * prototype wrote them in.
 */
export function trackBoxes(): readonly TrackBox[] {
  const random = generator();
  const boxes: TrackBox[] = [];
  for (let x = 10; x < TRACK_WIDTH;) {
    const far = random() < 0.55;
    const size = far ? 12 + random() * 18 : 24 + random() * 30;
    boxes.push(box(x, size, far ? "#ececef" : "#dedee3", false));
    x += size * 1.3 + 8 + random() * 34;
  }
  for (const [x, fill, size] of RUNNERS) {
    boxes.push(box(x, size, fill, true));
  }
  return boxes;
}
