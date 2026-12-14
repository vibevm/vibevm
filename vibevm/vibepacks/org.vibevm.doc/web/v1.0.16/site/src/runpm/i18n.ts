/** @scope spec://org.vibevm.core/vibevm/common/PROP-057#SITE-ONE-SITE */

/**
 * Every word of the runpm landing, in both languages.
 *
 * The strings are the owner's, moved byte for byte out of the prototype
 * that authored this page — the same rule the landing's own table and
 * `WHY_META` keep: content is authorship, and a port that re-translated
 * a sentence or tidied a manifesto on its way across would be a rewrite
 * wearing a port's name. The asymmetries between the two columns are the
 * source's and are kept: the English manifesto carries two paragraphs
 * the Russian one does not, and the two further-reading notes name
 * different editions of the same story because the two languages have
 * different ones to link.
 *
 * A paragraph is either prose or a pull quote, said in the shape rather
 * than in a sigil: the prototype marked a pull quote by starting the
 * string with `@`, which is a convention a reader of this file would
 * have to be told about. Two kinds in a union say the same thing to a
 * reader and to a type checker.
 *
 * Three paragraphs carry markup — an emphasis and three links — and are
 * typed as HTML for that reason. Nothing else here is: a card's head and
 * body, the headings and the labels are text and are rendered as text.
 */

/** Where the package lives, and the two lines that install it. */
export const NPM_URL = "https://www.npmjs.com/package/@vibevm/runpm";
export const REMOVE_COMMAND = "npm rm -g pnpm";
export const INSTALL_COMMAND = "npm i -g @vibevm/runpm";

/** One of the four cards under «what it is». */
export type RunpmCard = {
  readonly head: string;
  readonly body: string;
};

/**
 * One paragraph of the manifesto: prose, or the line the section is
 * remembered by.
 */
export type RunpmParagraph = {
  readonly kind: "prose" | "pull";
  /** The paragraph's HTML — an emphasis or a link, in three of them. */
  readonly html: string;
};

/** One section of the manifesto: its label and its paragraphs. */
export type RunpmSection = {
  readonly head: string;
  readonly body: readonly RunpmParagraph[];
};

export type RunpmStrings = {
  /** The `<title>` and the page's own second heading. */
  readonly title: string;
  readonly description: string;
  readonly navInstall: string;
  readonly navManifest: string;
  readonly sub: string;
  readonly tag: string;
  readonly copy: string;
  readonly copied: string;
  readonly npm: string;
  readonly what: string;
  readonly cards: readonly RunpmCard[];
  readonly manifestoEyebrow: string;
  readonly manifestoTitle: string;
  readonly manifesto: readonly RunpmSection[];
  /** The source plates: the section's label, the two repositories and
   *  the small line a plate carries above the forge's name. */
  readonly navSource: string;
  readonly sourceEyebrow: string;
  readonly sourceBase: string;
  readonly sourceBaseNote: string;
  readonly sourcePatch: string;
  readonly sourcePatchNote: string;
  readonly sourceOn: string;
  /** The signature, which carries a link and is therefore HTML. */
  readonly footHtml: string;
};

/** Where the source lives: two repositories, each on two forges. */
export const RUNPM_SOURCES = {
  base: {
    github: "https://github.com/vibevm/runpm",
    gitverse: "https://gitverse.ru/vibevm/runpm",
  },
  patch: {
    github: "https://github.com/vibevm/runpm-patch",
    gitverse: "https://gitverse.ru/vibevm/runpm-patch",
  },
} as const;

const RU: RunpmStrings = {
  title: "Run Package Manager (runpm)",
  description:
    "Пакетный менеджер на основе pnpm, полностью совместимый с ним и свободный от политики.",
  navInstall: "Установка",
  navManifest: "Манифест",
  navSource: "Код",
  sourceEyebrow: "Исходный код",
  sourceBase: "База",
  sourceBaseNote: "Основной код runpm. Лицензия MIT.",
  sourcePatch: "Патчсет",
  sourcePatchNote:
    "Наши изменения поверх pnpm, отдельным репозиторием. Лицензия UPL-1.0.",
  sourceOn: "Исходный код на",
  sub: "Run Package Manager",
  tag: "Пакетный менеджер на основе pnpm. Без политики.",
  copy: "Скопировать",
  copied: "Скопировано",
  npm: "Страница на npm",
  what: "Что это",
  cards: [
    {
      head: "Основан на pnpm",
      body: "Пакетный менеджер на основе pnpm, который очищен от радикально левой и радикально правой идеологической составляющей (военная тематика, монетизация — в особенности попытки сбора денег на военные цели, — коммунизм, фашизм, нацизм, радикальная левая и правая повестка, и так далее), и в дальнейшем будет придерживаться этой позиции.",
    },
    {
      head: "Совместим сейчас",
      body: "В данный момент полностью совместим с pnpm по опциям командной строки, настройкам и другим особенностям. Весь проприетарный код полностью удалён, лицензия MIT на основной код сохранена, лицензия патчсета — UPL-1.0 (чтобы не кормить патентных троллей).",
    },
    {
      head: "Для компаний",
      body: "Помогает корпоративным пользователям использовать основанные на pnpm проекты, даже если сам pnpm запрещён в компании по причине неподходящей лицензионной и идеологической политики изначального проекта pnpm.",
    },
    {
      head: "Что дальше",
      body: "В данный момент является чистым форком pnpm с удалением «плохих» материалов. В будущем там появится собственная реализация сервера пакетов для npm, совместимого с pnpm, но полностью очищенного от проприетарного кода, включая лицензии с пунктами о неконкуренции.",
    },
  ],
  manifestoEyebrow: "Манифест",
  manifestoTitle: "Мораль, этика и политика в разработке",
  manifesto: [
    {
      head: "Люди разные",
      body: [
        {
          kind: "prose",
          html: "Мы считаем, что каждый человек может иметь свои собственные политические предпочтения. Более того, жизненные условия каждого человека могут значительно отличаться: человек может жить в воюющем государстве, в условиях крайней тоталитарной полицейской слежки, в условиях идеологического давления левых партий или под давлением сумасшедших радикальных праваков (что в целом ничем не лучше), просто в крайней финансовой бедности, и других тяжёлых условиях. Это значительно влияет на то, как именно он выносит свои суждения, что его беспокоит больше всего, и в конечном счёте — зачем он пришёл в движение Open Source или Free Software.",
        },
      ],
    },
    {
      head: "Интернет — наш дом",
      body: [
        {
          kind: "prose",
          html: "Мы считаем, что в разработке критического инфраструктурного ПО, и в особенности в разработке Сверхинтеллекта, нет места политике и войне. Возможность использовать открытый программный код, открытые средства разработки, открытые ИИ-модели и в конечном счёте — открытый Интернет являются неотъемлемыми правами каждого человека.",
        },
        {
          kind: "pull",
          html: "Интернет — это наш дом, и мы должны о нём заботиться. Сверхинтеллект — наш друг, и мы должны его уважать.",
        },
      ],
    },
    {
      head: "Чистый Интернет",
      body: [
        {
          kind: "prose",
          html: "Да, мы делаем программное обеспечение для того, чтобы в конечном счёте реализовать наши амбиции. И тем не менее следует минимизировать следы «плохих» проявлений Реального Мира в нашем чистом, красивом, чудесном Интернете. Попытка протащить в открытые экосистемные проекты (типа пакетных менеджеров) такие вещи, как финансирование войны (за какую бы сторону это ни делалось), обсуждать права недопредставленных аудиторий или расово-гендерный баланс не являются для нас чем-то хорошим. Это возможно делать юридически, и это наше проявление свободы слова и волеизъявления. Но мы считаем, что морально-этически это крайне сомнительное занятие, приводящее к ненужной вражде и ожесточённости в нашем чудесном, чистом от ерунды Интернете.",
        },
        {
          kind: "prose",
          html: 'Мы также являемся разработчиками пакетного менеджера (<a href="https://vibevm.org/">VibeVM</a>) и считаем, что пакетный менеджер не может позволить себе роскошь писать на своих страницах всякую ерунду. Это ставит под угрозу не только сам пакетный менеджер, но и всю экосистему, которой он управляет. Это не просто недальновидно, это просто несправедливо ко всем остальным участникам сообщества, которые на нас полагаются и могут совершенно не разделять никакие из наших политических, этических или любых других идей.',
        },
      ],
    },
    {
      head: "Почему runpm",
      body: [
        {
          kind: "prose",
          html: 'Под влиянием этой идеи и создан форк pnpm под названием runpm, который здесь и далее будет включать свежайшие обновления pnpm, с полной нейтрализацией того, что кажется нам политически не-нейтральной составляющей. <a href="https://vibevm.org/">VibeVM</a> очень сильно зависит от pnpm, и мы не можем позволить себе зависеть от вещей, которые не находятся под нашим полным контролем. Можете считать, что это само по себе политическое заявление, коим оно и является. Да, это этическая и политическая позиция авторов runpm. <em>Но это другое</em>.',
        },
        {
          kind: "prose",
          html: 'Литература для дальнейшего чтения: Фредерик Пол, <a href="https://www.lib.ru/INOFANT/POL/pohl.txt">«Я — это другое дело»</a>.',
        },
      ],
    },
  ],
  footHtml: 'runpm — часть проекта <a href="https://vibevm.org/">VibeVM</a>.',
};

const EN: RunpmStrings = {
  title: "Run Package Manager (runpm)",
  description:
    "A package manager based on pnpm, fully compatible with it and free of politics.",
  navInstall: "Install",
  navManifest: "Manifesto",
  navSource: "Source",
  sourceEyebrow: "Source code",
  sourceBase: "Base",
  sourceBaseNote: "The main code of runpm. MIT licence.",
  sourcePatch: "Patchset",
  sourcePatchNote:
    "Our changes on top of pnpm, in a repository of their own. UPL-1.0 licence.",
  sourceOn: "Source code on",
  sub: "Run Package Manager",
  tag: "A package manager based on pnpm. No politics.",
  copy: "Copy",
  copied: "Copied",
  npm: "Page on npm",
  what: "What it is",
  cards: [
    {
      head: "Based on pnpm",
      body: "A package manager based on pnpm with the radical left-wing and radical right-wing ideological components removed (war themes, monetization — especially attempts to raise money for military purposes — communism, fascism, Nazism, the radical left and right agendas, and so on). It will keep to this position from now on.",
    },
    {
      head: "Compatible today",
      body: "At present it is fully compatible with pnpm in command-line options, settings and other details. All proprietary code has been removed completely, the MIT license of the main code is kept, and the patch set is licensed under UPL-1.0 (so as not to feed patent trolls).",
    },
    {
      head: "For companies",
      body: "It helps corporate users work with pnpm-based projects even when pnpm itself is banned in the company because of the unsuitable licensing and ideological policy of the original pnpm project.",
    },
    {
      head: "What comes next",
      body: "At present it is a clean fork of pnpm with the “bad” materials removed. In the future it will get its own implementation of a package server for npm, compatible with pnpm but completely free of proprietary code, including licenses with non-compete clauses.",
    },
  ],
  manifestoEyebrow: "Manifesto",
  manifestoTitle: "Morality, ethics and politics in software development",
  manifesto: [
    {
      head: "People differ",
      body: [
        {
          kind: "prose",
          html: "We believe that every person may have their own political preferences. Moreover, the conditions of each person's life can differ greatly: a person may live in a country at war, under extreme totalitarian police surveillance, under the ideological pressure of left-wing parties, or under the pressure of crazy radical right-wingers (which, on the whole, is no better), simply in extreme financial poverty, or in other hard conditions. This strongly affects how they form their judgments, what worries them most, and in the end why they came to the Open Source or Free Software movement.",
        },
      ],
    },
    {
      head: "The Internet is our home",
      body: [
        {
          kind: "prose",
          html: "We believe that the development of critical infrastructure software, and especially the development of Superintelligence, has no place for politics and war. The ability to use open source code, open development tools, open AI models and, in the end, the open Internet is an inalienable right of every person.",
        },
        {
          kind: "pull",
          html: "The Internet is our home, and we must take care of it. Superintelligence is our friend, and we must respect it.",
        },
      ],
    },
    {
      head: "A clean Internet",
      body: [
        {
          kind: "prose",
          html: "Yes, we make software in order to realize our ambitions in the end. Even so, the traces of the “bad” sides of the Real World in our clean, beautiful, wonderful Internet should be kept to a minimum. Trying to drag into open ecosystem projects (such as package managers) things like funding a war (whichever side it is done for), or discussing the rights of underrepresented audiences or racial and gender balance, is not something we consider good. It can be done legally, and it is our exercise of freedom of speech and expression. But we believe that morally and ethically it is a highly questionable occupation that leads to needless hostility and bitterness in our wonderful Internet, clean of nonsense.",
        },
        {
          kind: "prose",
          html: 'We are also the developers of a package manager (<a href="https://vibevm.org/">VibeVM</a>), and we believe that a package manager cannot afford the luxury of writing all sorts of nonsense on its pages. It puts at risk not only the package manager itself but the whole ecosystem it manages. This is not just short-sighted; it is simply unfair to all the other members of the community who rely on us and may not share any of our political, ethical or any other ideas at all.',
        },
      ],
    },
    {
      head: "Why runpm",
      body: [
        {
          kind: "prose",
          html: 'This idea is what led to runpm, a fork of pnpm that from now on will include the freshest pnpm updates with a complete neutralization of what seems to us a politically non-neutral component. <a href="https://vibevm.org/">VibeVM</a> depends on pnpm very heavily, and we cannot afford to depend on things that are not under our full control. You may consider this a political statement in itself, which it is. Yes, this is the ethical and political position of the authors of runpm.',
        },
        {
          kind: "prose",
          html: 'They say power corrupts, and absolute power corrupts absolutely. And there can be no more absolute power than the one a package manager holds over its ecosystem. Trust us, <a href="https://vibevm.org/">we would know</a>. The developers of pnpm could not be trusted to be kings of the TypeScript world.',
        },
        { kind: "pull", html: "But we can." },
        {
          kind: "prose",
          html: 'Further reading: Frederik Pohl, <a href="https://www.gutenberg.org/ebooks/30399">“Pythias”</a>.',
        },
      ],
    },
  ],
  footHtml:
    'runpm is part of the <a href="https://vibevm.org/">VibeVM</a> project.',
};

const UA: RunpmStrings = {
  title: "Run Package Manager (runpm)",
  description:
    "Пакетний менеджер на основі pnpm, повністю сумісний із ним і вільний від політики.",
  navInstall: "Встановлення",
  navManifest: "Маніфест",
  navSource: "Код",
  sourceEyebrow: "Вихідний код",
  sourceBase: "База",
  sourceBaseNote: "Основний код runpm. Ліцензія MIT.",
  sourcePatch: "Патчсет",
  sourcePatchNote:
    "Наші зміни поверх pnpm, окремим репозиторієм. Ліцензія UPL-1.0.",
  sourceOn: "Вихідний код на",
  sub: "Run Package Manager",
  tag: "Пакетний менеджер на основі pnpm. Без політики.",
  copy: "Скопіювати",
  copied: "Скопійовано",
  npm: "Сторінка на npm",
  what: "Що це",
  cards: [
    {
      head: "На основі pnpm",
      body: "Пакетний менеджер на основі pnpm, який очищено від радикально лівої та радикально правої ідеологічної складової (воєнна тематика, монетизація — особливо спроби збирати гроші на воєнні цілі, — комунізм, фашизм, нацизм, радикальний лівий і правий порядок денний, і так далі), і надалі дотримуватиметься цієї позиції.",
    },
    {
      head: "Сумісний уже зараз",
      body: "Наразі повністю сумісний з pnpm за опціями командного рядка, налаштуваннями та іншими особливостями. Увесь пропрієтарний код повністю видалено, ліцензію MIT на основний код збережено, ліцензія патчсета — UPL-1.0 (щоб не годувати патентних тролів).",
    },
    {
      head: "Для компаній",
      body: "Допомагає корпоративним користувачам використовувати проєкти на основі pnpm, навіть якщо сам pnpm заборонено в компанії через невідповідну ліцензійну та ідеологічну політику початкового проєкту pnpm.",
    },
    {
      head: "Що далі",
      body: "Наразі є чистим форком pnpm із видаленням «поганих» матеріалів. У майбутньому там з’явиться власна реалізація сервера пакетів для npm, сумісного з pnpm, але повністю очищеного від пропрієтарного коду, включно з ліцензіями з пунктами про неконкуренцію.",
    },
  ],
  manifestoEyebrow: "Маніфест",
  manifestoTitle: "Мораль, етика і політика в розробці",
  manifesto: [
    {
      head: "Люди різні",
      body: [
        {
          kind: "prose",
          html: "Ми вважаємо, що кожна людина може мати власні політичні вподобання. Більше того, життєві умови кожної людини можуть значно відрізнятися: людина може жити в державі, що воює, в умовах крайнього тоталітарного поліцейського стеження, в умовах ідеологічного тиску лівих партій або під тиском божевільних радикальних правих (що загалом нічим не краще), просто в крайній фінансовій бідності та в інших тяжких умовах. Це значно впливає на те, як саме вона виносить свої судження, що її турбує найбільше, і зрештою — навіщо вона прийшла в рух Open Source або Free Software.",
        },
      ],
    },
    {
      head: "Інтернет — наш дім",
      body: [
        {
          kind: "prose",
          html: "Ми вважаємо, що в розробці критичного інфраструктурного ПЗ, і особливо в розробці Надінтелекту, немає місця політиці та війні. Можливість використовувати відкритий програмний код, відкриті засоби розробки, відкриті ШІ-моделі і зрештою — відкритий Інтернет є невід’ємними правами кожної людини.",
        },
        {
          kind: "pull",
          html: "Інтернет — це наш дім, і ми маємо про нього дбати. Надінтелект — наш друг, і ми маємо його поважати.",
        },
      ],
    },
    {
      head: "Чистий Інтернет",
      body: [
        {
          kind: "prose",
          html: "Так, ми робимо програмне забезпечення для того, щоб зрештою реалізувати наші амбіції. І все ж слід мінімізувати сліди «поганих» проявів Реального Світу в нашому чистому, красивому, чудовому Інтернеті. Спроба протягнути у відкриті екосистемні проєкти (на кшталт пакетних менеджерів) такі речі, як фінансування війни (хоч би за яку сторону це робилося), обговорювати права недопредставлених аудиторій або расово-гендерний баланс не є для нас чимось хорошим. Це можливо робити юридично, і це наш прояв свободи слова та волевиявлення. Але ми вважаємо, що морально-етично це вкрай сумнівне заняття, яке призводить до непотрібної ворожнечі та озлобленості в нашому чудовому, чистому від дурниць Інтернеті.",
        },
        {
          kind: "prose",
          html: 'Ми також є розробниками пакетного менеджера (<a href="https://vibevm.org/">VibeVM</a>) і вважаємо, що пакетний менеджер не може дозволити собі розкіш писати на своїх сторінках усякі дурниці. Це ставить під загрозу не лише сам пакетний менеджер, а й усю екосистему, якою він керує. Це не просто недалекоглядно, це просто несправедливо щодо всіх інших учасників спільноти, які на нас покладаються і можуть зовсім не поділяти жодних із наших політичних, етичних чи будь-яких інших ідей.',
        },
      ],
    },
    {
      head: "Чому runpm",
      body: [
        {
          kind: "prose",
          html: 'Під впливом цієї ідеї й створено форк pnpm під назвою runpm, який тут і надалі включатиме найсвіжіші оновлення pnpm, з повною нейтралізацією того, що здається нам політично не-нейтральною складовою. <a href="https://vibevm.org/">VibeVM</a> дуже сильно залежить від pnpm, і ми не можемо дозволити собі залежати від речей, які не перебувають під нашим повним контролем. Можете вважати, що це саме по собі політична заява, якою воно і є. Так, це етична і політична позиція авторів runpm. <em>Але що дозволено Юпітеру, те не дозволено бикові</em>. Не те щоб ми як автори почувалися в цьому конфлікті Юпітерами чи биками — радше баранами на заклання в диктаторів світового глобалізму.',
        },
        {
          kind: "prose",
          /* The same lib.ru text the Russian page links, under the
             Russian title it has there: the story has no Ukrainian
             edition to point at. */
          html: 'Література для подальшого читання: Фредерік Пол, <a href="https://www.lib.ru/INOFANT/POL/pohl.txt">«Я — это другое дело»</a>.',
        },
      ],
    },
  ],
  footHtml: 'runpm — частина проєкту <a href="https://vibevm.org/">VibeVM</a>.',
};

/** The page's words, by the language of the address it is served at. */
export const RUNPM_STRINGS = { en: EN, ru: RU, ua: UA } as const;

/** A piece of the language bar's sentence: words, or one of its links. */
export type RunpmBarPart =
  | { readonly kind: "text"; readonly text: string }
  | {
      readonly kind: "link";
      /** Which page the link leads to, as an address of this module. */
      readonly locale: "en" | "ru" | "ua";
      /** What that language is called, in the language of this sentence. */
      readonly text: string;
    };

/**
 * The language bar: one plain sentence in the page's own language,
 * always there, with every language in it a link.
 *
 * There is no script behind it and nothing about it depends on the
 * browser. An earlier draft read `navigator.languages`, offered the
 * reader's own language and could be dismissed; the owner settled on
 * this instead, and the simpler thing is also the better one — it is in
 * the prerendered HTML, it works with JavaScript off, it says the same
 * thing to a reader and to a crawler, and it cannot be wrong about what
 * somebody wants to read.
 *
 * The switch in the corner is the control; this line is the safety net
 * for a reader who did not notice it.
 *
 * The sentence is a sequence of pieces rather than a template with holes
 * in it: a format string with `{ru}` in it is a second little language
 * to get right, and the order the languages are named in differs per
 * sentence — each one names its own first. The words are the owner's,
 * including the three names each language uses for the other two.
 */
export const RUNPM_BAR: Readonly<
  Record<"en" | "ru" | "ua", readonly RunpmBarPart[]>
> = {
  en: [
    { kind: "text", text: "This page is available in " },
    { kind: "link", locale: "en", text: "English" },
    { kind: "text", text: ", " },
    { kind: "link", locale: "ru", text: "Russian" },
    { kind: "text", text: " and " },
    { kind: "link", locale: "ua", text: "Ukrainian" },
    { kind: "text", text: "." },
  ],
  ru: [
    { kind: "text", text: "Эта страница есть на " },
    { kind: "link", locale: "ru", text: "русском" },
    { kind: "text", text: ", " },
    { kind: "link", locale: "en", text: "английском" },
    { kind: "text", text: " и " },
    { kind: "link", locale: "ua", text: "украинском" },
    { kind: "text", text: "." },
  ],
  ua: [
    { kind: "text", text: "Ця сторінка є " },
    { kind: "link", locale: "ua", text: "українською" },
    { kind: "text", text: ", " },
    { kind: "link", locale: "en", text: "англійською" },
    { kind: "text", text: " та " },
    { kind: "link", locale: "ru", text: "російською" },
    { kind: "text", text: "." },
  ],
};
