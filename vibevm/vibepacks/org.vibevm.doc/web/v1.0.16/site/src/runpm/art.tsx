/** @scope spec://org.vibevm.core/vibevm/common/PROP-057#SITE-ONE-SITE */

import { component$, type JSXOutput } from "@qwik.dev/core";

import {
  TRACK_GROUND,
  TRACK_HEIGHT,
  TRACK_WIDTH,
  trackBoxes,
  type TrackShape,
} from "./track.ts";

/**
 * The two drawings of the runpm page, both written by the server.
 *
 * Neither hydrates and neither can: a mark is a path and a field of
 * packages is a list of them, and a reader with no JavaScript sees both
 * exactly as a reader with it does.
 */

/**
 * The mark: three chevrons gathering speed. A chevron is also the shell
 * prompt, which is where the word «run» is typed.
 */
export const RunpmMark = component$(() => (
  <svg viewBox="0 0 138 100" aria-hidden="true" focusable="false">
    <g
      fill="none"
      stroke="var(--rp-accent)"
      stroke-width="17"
      stroke-linecap="round"
      stroke-linejoin="round"
    >
      <path d="M14 16 46 50 14 84" opacity=".22" />
      <path d="M52 16 84 50 52 84" opacity=".52" />
      <path d="M90 16 122 50 90 84" />
    </g>
  </svg>
));

/**
 * One face of one package.
 *
 * A plain function and not a `component$`: the field is some two hundred
 * packages of seven faces each, and a lazy component per face would ask
 * the framework to keep a boundary around a `<rect>` that will never
 * change. The drawing is markup, so it is written as markup.
 */
function face(shape: TrackShape, key: number): JSXOutput {
  if (shape.kind === "rect") {
    return (
      <rect
        key={key}
        x={shape.x}
        y={shape.y}
        width={shape.width}
        height={shape.height}
        {...(shape.rx === null ? {} : { rx: shape.rx })}
        fill={shape.fill}
        {...(shape.opacity === null ? {} : { opacity: shape.opacity })}
      />
    );
  }
  return (
    <polygon
      key={key}
      points={shape.points}
      fill={shape.fill}
      {...(shape.opacity === null ? {} : { opacity: shape.opacity })}
    />
  );
}

/**
 * The track: the field the hero stands on, computed from the seed and
 * written out as shapes.
 *
 * `preserveAspectRatio="xMidYMax slice"` keeps the ground on the bottom
 * edge at every width, which is the one thing the composition needs from
 * the viewBox.
 */
export const RunpmTrack = component$(() => (
  <svg
    class="rp-track"
    viewBox={`0 0 ${TRACK_WIDTH} ${TRACK_HEIGHT}`}
    preserveAspectRatio="xMidYMax slice"
    aria-hidden="true"
  >
    <path d={TRACK_GROUND.d} fill={TRACK_GROUND.fill} />
    {trackBoxes().map((one, at) => (
      <g key={at}>
        <g {...(one.transform === null ? {} : { transform: one.transform })}>
          {one.shapes.map((shape, which) => face(shape, which))}
        </g>
        {one.lines === null ? null : (
          <g
            stroke={one.lines.stroke}
            stroke-linecap="round"
            stroke-width={one.lines.strokeWidth}
            fill="none"
          >
            {one.lines.paths.map((line, which) => (
              <path key={which} d={line.d} opacity={line.opacity} />
            ))}
          </g>
        )}
        {one.shadow === null ? null : (
          <ellipse
            cx={one.shadow.cx}
            cy={one.shadow.cy}
            rx={one.shadow.rx}
            ry={one.shadow.ry}
            fill="#000"
            opacity=".07"
          />
        )}
      </g>
    ))}
  </svg>
));
