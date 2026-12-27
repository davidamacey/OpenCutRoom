// Our six title templates: a page each, drawn by the engine at the project's size. Words go into `data-slot` elements,
// which the engine's own template code fills as text (Scarlet graphicTemplate.ts), so the assistant can change them too.
// Sizes are in viewport units, so one page serves landscape and portrait.

export interface TitleLook {
  /** `sans-serif`, `serif`, `monospace` or the name of a font installed with the engine. */
  font: string;
  color: string;
  accent: string;
}

export interface TitleField {
  name: string;
  label: string;
  /** Several lines, each drawn on its own. */
  lines?: boolean;
}

export interface TitleTemplate {
  id: string;
  name: string;
  /** How long it lasts unless said otherwise. */
  seconds: number;
  /** The first one must be filled in; the others are left out when empty. */
  fields: TitleField[];
  css: string;
  body: string;
}

export const DEFAULT_LOOK: TitleLook = { font: 'sans-serif', color: '#ffffff', accent: '#ffb020' };

export const GENERIC_FONTS = ['sans-serif', 'serif', 'monospace'];

const slot = (name: string, kind: string) => `<div class="${kind}" data-slot="${name}"></div>`;
const lines = (name: string, kind: string) =>
  `<div class="${kind}" data-slot-lines="${name}"><div></div></div>`;

const CENTRED = `.card{position:absolute;inset:0;display:flex;flex-direction:column;justify-content:center;
align-items:center;text-align:center;padding:0 8vw;gap:2vmin}`;

export const TITLE_TEMPLATES: TitleTemplate[] = [
  {
    id: 'title',
    name: 'Title',
    seconds: 4,
    fields: [
      { name: 'title', label: 'Title' },
      { name: 'subtitle', label: 'Subtitle' },
    ],
    css: `${CENTRED}.big{font-size:9vmin;font-weight:700;line-height:1.15}
.small{font-size:4.5vmin;color:var(--accent)}`,
    body: `<div class="card">${slot('title', 'big')}${slot('subtitle', 'small')}</div>`,
  },
  {
    id: 'lower-third',
    name: 'Lower third',
    seconds: 5,
    fields: [
      { name: 'name', label: 'Name' },
      { name: 'role', label: 'Role' },
    ],
    css: `.card{position:absolute;left:7vw;bottom:10vh;max-width:80vw;padding:1.5vmin 3vmin;
border-left:1vmin solid var(--accent);background:rgba(0,0,0,.55)}
.big{font-size:6vmin;font-weight:700}.small{font-size:4vmin;color:var(--accent)}
@media (orientation:portrait){.card{bottom:36vh}}`,
    body: `<div class="card">${slot('name', 'big')}${slot('role', 'small')}</div>`,
  },
  {
    id: 'chapter',
    name: 'Chapter card',
    seconds: 3,
    fields: [
      { name: 'title', label: 'Chapter title' },
      { name: 'chapter', label: 'Chapter number' },
    ],
    css: `${CENTRED}.card{background:#101014}
.small{font-size:4.5vmin;letter-spacing:.3em;color:var(--accent)}.big{font-size:9vmin;font-weight:700}
.card::after{content:"";width:14vmin;height:.8vmin;background:var(--accent)}`,
    body: `<div class="card">${slot('chapter', 'small')}${slot('title', 'big')}</div>`,
  },
  {
    id: 'place-date',
    name: 'Place and date',
    seconds: 4,
    fields: [
      { name: 'place', label: 'Place' },
      { name: 'date', label: 'Date' },
    ],
    css: `.card{position:absolute;left:7vw;top:16vh;max-width:80vw}
.big{font-size:6vmin;font-weight:700}
.small{font-size:4vmin;color:var(--accent);border-top:.4vmin solid var(--accent);padding-top:1vmin;margin-top:1vmin}`,
    body: `<div class="card">${slot('place', 'big')}${slot('date', 'small')}</div>`,
  },
  {
    id: 'quote',
    name: 'Quote',
    seconds: 6,
    fields: [
      { name: 'quote', label: 'Quote', lines: true },
      { name: 'author', label: 'Said by' },
    ],
    css: `${CENTRED}.card{background:rgba(0,0,0,.6)}
.card::before{content:"\\201C";font-size:18vmin;line-height:.6;color:var(--accent)}
.words{font-size:6vmin;font-style:italic;line-height:1.3}.small{font-size:4vmin;color:var(--accent)}`,
    body: `<div class="card">${lines('quote', 'words')}${slot('author', 'small')}</div>`,
  },
  {
    id: 'credits',
    name: 'Closing credits',
    seconds: 12,
    fields: [
      { name: 'names', label: 'Names, one a line', lines: true },
      { name: 'heading', label: 'Heading' },
    ],
    css: `body{background:#000}
.roll{position:absolute;left:8vw;right:8vw;top:0;text-align:center;animation:roll var(--d) linear both}
.big{font-size:6vmin;font-weight:700;color:var(--accent);margin-bottom:4vmin}
.words{font-size:4.5vmin;line-height:1.8}
@keyframes roll{from{transform:translateY(100vh)}to{transform:translateY(-100%)}}`,
    body: `<div class="roll">${slot('heading', 'big')}${lines('names', 'words')}</div>`,
  },
];

export const templateById = (id: string): TitleTemplate | undefined =>
  TITLE_TEMPLATES.find((t) => t.id === id);

// The look is written into the style sheet, so only a plain font name and a `#rrggbb` colour get there.
const FONT_NAME = /^[\p{L}\p{N}][\p{L}\p{N} _-]{0,63}$/u;
const COLOR = /^#[0-9a-f]{6}$/i;

export const isFontName = (name: string): boolean => FONT_NAME.test(name);

/** The look with anything that is not a font name or a colour replaced by the default. */
export function safeLook({ font, color, accent }: TitleLook): TitleLook {
  return {
    font: GENERIC_FONTS.includes(font) || isFontName(font) ? font : DEFAULT_LOOK.font,
    color: COLOR.test(color) ? color : DEFAULT_LOOK.color,
    accent: COLOR.test(accent) ? accent : DEFAULT_LOOK.accent,
  };
}

const cssFont = (font: string): string =>
  GENERIC_FONTS.includes(font) ? font : `"${font}",sans-serif`;

/** A template's page with its slots still empty, `seconds` long: it rises in and fades out at the end. */
export function blankPage(template: TitleTemplate, look: TitleLook, seconds: number): string {
  const { font, color, accent } = safeLook(look);
  return `<!doctype html><html><head><meta charset="utf-8"><style>
:root{--d:${seconds}s;--accent:${accent}}
html,body{margin:0;width:100%;height:100%;overflow:hidden;background:transparent}
body{font-family:${cssFont(font)};color:${color};
text-shadow:0 .3vmin 1vmin rgba(0,0,0,.6);overflow-wrap:break-word}
@keyframes rise{from{opacity:0;transform:translateY(2vmin)}to{opacity:1;transform:none}}
@keyframes leave{to{opacity:0}}
.card{animation:rise .6s ease both,leave .5s ease calc(var(--d) - .5s) forwards}
${template.css}
</style></head><body>${template.body}</body></html>`;
}
