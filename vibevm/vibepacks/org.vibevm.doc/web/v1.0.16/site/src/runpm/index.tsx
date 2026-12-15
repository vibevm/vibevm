/** @scope spec://org.vibevm.core/vibevm/common/PROP-057#SITE-ONE-SITE */

import { component$, useSignal, useStyles$ } from "@qwik.dev/core";

import { href } from "../lib/href.ts";
import { GithubMark, GitverseMark, RunpmMark, RunpmTrack } from "./art.tsx";
import {
  INSTALL_COMMAND,
  NPM_URL,
  REMOVE_COMMAND,
  RUNPM_BAR,
  RUNPM_SOURCES,
  RUNPM_STRINGS,
} from "./i18n.ts";
import {
  RUNPM_LABEL,
  RUNPM_LANGUAGE,
  RUNPM_LOCALES,
  type RunpmLocale,
  runpmHref,
} from "./paths.ts";
import styles from "./styles.css?inline";

/**
 * Put a command on the clipboard, with the way that worked before the
 * clipboard had an API.
 *
 * The modern call needs a secure context and a permission; the old one
 * needs a focused selection in the document. Either can be the one that
 * works on a reader's machine, so both are here, in that order — the
 * same two in the same order the prototype used, because a Copy button
 * that silently does nothing is worse than no Copy button.
 */
async function copyCommand(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    const field = document.createElement("textarea");
    field.value = text;
    document.body.appendChild(field);
    field.select();
    document.execCommand("copy");
    field.remove();
  }
}

type InstallLineProps = {
  /** The command the line shows and the button copies. */
  readonly command: string;
  readonly copy: string;
  readonly copied: string;
  /**
   * Whether this is the quiet line. The first of the two takes pnpm off
   * the machine and the second installs runpm: one is housekeeping and
   * one is the point, and the page says so in their weight.
   */
  readonly quiet: boolean;
};

/**
 * One install line: a command, and a button that is the whole line.
 *
 * It is the only thing on this page that hydrates, and the only thing
 * that has to — a clipboard write is an action, and an action needs a
 * handler. Everything else here, the field of packages included, is
 * markup the server already wrote.
 *
 * The label and the class come off one signal rather than two. The
 * prototype toggled a class and set a text node separately, which is two
 * spellings of one fact; a state that said «copied» in its class and
 * «Copy» in its label would be a state nobody could see was wrong.
 */
const InstallLine = component$<InstallLineProps>((props) => {
  const done = useSignal(false);
  return (
    <button
      class={{
        "rp-install": true,
        "rp-was": props.quiet,
        "rp-done": done.value,
      }}
      type="button"
      onClick$={async () => {
        await copyCommand(props.command);
        done.value = true;
        setTimeout(() => {
          done.value = false;
        }, 1600);
      }}
    >
      <span>
        <i>$</i> {props.command}
      </span>
      <em>{done.value ? props.copied : props.copy}</em>
    </button>
  );
});

export type RunpmProps = {
  readonly locale: RunpmLocale;
};

/**
 * `/runpm/`, `/ru/runpm/` and `/ua/runpm/` — the landing for the Run
 * Package Manager, in three languages.
 *
 * The page is a port of a standalone prototype and wears none of the
 * site's chrome: no header, no footer, no theme switch, no tokens. That
 * is the design and not an oversight of the port — runpm is a product
 * with a voice of its own, and this page is white, light-only and drawn
 * in a display face the rest of the domain does not use. It asks for its
 * own layout by name (`routes/layout-runpm!.tsx`), which is how a route
 * of this site steps out of the chrome its neighbours wear.
 *
 * The composition is the prototype's, section for section: a language
 * bar, a hero with the mark, the word, the tag line, the two install
 * lines and the track of packages beneath them; four cards saying what
 * runpm is; the manifesto in sections on hairlines; and a signature.
 *
 * Nothing on it moves except what a reader asked to move. The hero
 * arrives in CSS, over elements the server wrote, and all of it is off
 * for a reader who asked for stillness.
 */
export const Runpm = component$<RunpmProps>((props) => {
  useStyles$(styles);
  const locale = props.locale;
  const t = RUNPM_STRINGS[locale];

  return (
    <div class="runpm">
      {/* The language bar: one sentence, in this page's own language,
          with all three languages in it as links. No script reads it and
          no browser setting changes it — the switch in the corner is the
          control, and this line is the safety net for a reader who did
          not notice it. */}
      <div class="rp-bar">
        {RUNPM_BAR[locale].map((part, at) =>
          part.kind === "text" ? (
            <span key={at}>{part.text}</span>
          ) : (
            <a
              key={at}
              href={runpmHref(part.locale)}
              hreflang={RUNPM_LANGUAGE[part.locale]}
            >
              {part.text}
            </a>
          ),
        )}
      </div>

      <header class="rp-hero" id="top">
        <nav class="rp-nav" aria-label="runpm">
          <a class="rp-mark" href={href("")}>
            VibeVM
          </a>
          <a href="#install-line">{t.navInstall}</a>
          <a href="#manifest">{t.navManifest}</a>
          <a href="#source">{t.navSource}</a>
          <a href={NPM_URL}>npm</a>
        </nav>
        <div class="rp-lang" aria-label="Language">
          {RUNPM_LOCALES.map((one) =>
            one === locale ? (
              <span key={one}>{RUNPM_LABEL[one]}</span>
            ) : (
              <a
                key={one}
                href={runpmHref(one)}
                hreflang={RUNPM_LANGUAGE[one]}
                lang={RUNPM_LANGUAGE[one]}
              >
                {RUNPM_LABEL[one]}
              </a>
            ),
          )}
        </div>
        <div class="rp-sky">
          <h1 class="rp-logo" aria-label="runpm">
            <RunpmMark />
            <span class="rp-word">
              run<b>pm</b>
            </span>
          </h1>
          <p class="rp-sub">{t.sub}</p>
          <p class="rp-tag">{t.tag}</p>
          {/* The deck: what to type on the left, where the code lives
              on the right. Two columns of two rows each, so a command
              and a repository face one another across the block. */}
          <div class="rp-deck">
            <div class="rp-deck-col" id="install-line">
              <p class="rp-deck-label">{t.navInstall}</p>
              <div class="rp-steps">
                <InstallLine
                  command={REMOVE_COMMAND}
                  copy={t.copy}
                  copied={t.copied}
                  quiet={true}
                />
                <InstallLine
                  command={INSTALL_COMMAND}
                  copy={t.copy}
                  copied={t.copied}
                  quiet={false}
                />
              </div>
            </div>
            <div class="rp-deck-col" id="source">
              <p class="rp-deck-label">{t.sourceEyebrow}</p>
              <div class="rp-plates">
                {(
                  [
                    ["base", t.sourceBase],
                    ["patch", t.sourcePatch],
                  ] as const
                ).map(([which, name]) => [
                  <a
                    class="rp-plate"
                    key={`${which}-github`}
                    href={RUNPM_SOURCES[which].github}
                  >
                    <GithubMark />
                    <span>
                      <small>{name}</small>
                      <b>GitHub</b>
                    </span>
                  </a>,
                  <a
                    class="rp-plate"
                    key={`${which}-gitverse`}
                    href={RUNPM_SOURCES[which].gitverse}
                  >
                    <GitverseMark />
                    <span>
                      <small>{name}</small>
                      <b>GitVerse</b>
                    </span>
                  </a>,
                ])}
              </div>
            </div>
          </div>
          <p class="rp-links">
            <a href={NPM_URL}>{t.npm}</a>
            <a href="#manifest">{t.navManifest}</a>
          </p>
        </div>
        <RunpmTrack />
      </header>

      <section class="rp-what" id="what">
        <div class="rp-wrap">
          <p class="rp-eyebrow">{t.what}</p>
          <h2 class="rp-h2">{t.title}</h2>
          <div class="rp-grid">
            {t.cards.map((card, at) => (
              <div class="rp-card" key={card.head}>
                <span class="rp-n">{String(at + 1).padStart(2, "0")}</span>
                <h3>{card.head}</h3>
                <p>{card.body}</p>
              </div>
            ))}
          </div>
        </div>
      </section>

      <section class="rp-manifest" id="manifest">
        <div class="rp-inner">
          <p class="rp-eyebrow">{t.manifestoEyebrow}</p>
          <h2>{t.manifestoTitle}</h2>
          {t.manifesto.map((part) => (
            <section key={part.head}>
              <h3>{part.head}</h3>
              <div>
                {part.body.map((paragraph, at) => (
                  /* The manifesto's paragraphs carry an emphasis and
                     three links, which is why they are HTML rather than
                     text. They are the owner's words and are written out
                     as they stand (`i18n.ts`); nothing on this page
                     composes a sentence. */
                  <p
                    key={at}
                    {...(paragraph.kind === "pull" ? { class: "rp-pull" } : {})}
                    dangerouslySetInnerHTML={paragraph.html}
                  />
                ))}
              </div>
            </section>
          ))}
        </div>
      </section>

      <footer class="rp-foot">
        <div class="rp-wrap">
          {/* The signature names the project and links it, so it is
              HTML like the manifesto's paragraphs are. */}
          <span dangerouslySetInnerHTML={t.footHtml} />
          <span>
            <a href={NPM_URL}>npm: @vibevm/runpm</a>
          </span>
        </div>
      </footer>
    </div>
  );
});
