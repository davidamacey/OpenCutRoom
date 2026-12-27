// @vitest-environment jsdom
// Words typed into a title stay words, and a placed title can be read back to be changed.
import { describe, expect, it } from 'vitest';
import { instantiateGraphicTemplate } from '@scarlet/shared';
import { readTitle, titlePage } from './page';
import { DEFAULT_LOOK, TITLE_TEMPLATES, templateById } from './templates';

const parse = (html: string) => new DOMParser().parseFromString(html, 'text/html');

/** Every field of a template filled with `text`. */
const filled = (id: string, text: string) =>
  Object.fromEntries(templateById(id)!.fields.map((f) => [f.name, text]));

describe('the built-in templates', () => {
  it('are the six of the plan', () => {
    expect(TITLE_TEMPLATES.map((t) => t.name)).toEqual([
      'Title',
      'Lower third',
      'Chapter card',
      'Place and date',
      'Quote',
      'Closing credits',
    ]);
  });

  it.each(TITLE_TEMPLATES.map((t) => [t.id]))('%s keeps a script as plain text', (id) => {
    const attack = '<script>alert(1)</script><img src=x onerror=alert(2)>';
    const html = titlePage(templateById(id)!, filled(id, attack), DEFAULT_LOOK, 4);
    const page = parse(html);
    expect(page.querySelectorAll('script, img')).toHaveLength(0);
    for (const field of templateById(id)!.fields) {
      const slot = page.querySelector(
        `[data-slot="${field.name}"], [data-slot-lines="${field.name}"]`
      );
      expect(slot?.textContent?.trim()).toBe(attack);
    }
  });

  it('hides a field left empty', () => {
    const html = titlePage(templateById('title')!, { title: 'Hello' }, DEFAULT_LOOK, 4);
    const subtitle = parse(html).querySelector<HTMLElement>('[data-slot="subtitle"]');
    expect(subtitle?.getAttribute('style')).toContain('display:none');
    expect(subtitle?.textContent).toBe('');
  });

  it('gives each credit its own line', () => {
    const html = titlePage(
      templateById('credits')!,
      { heading: 'With', names: 'Ada\n\nGrace & Co' },
      DEFAULT_LOOK,
      12
    );
    const lines = parse(html).querySelectorAll('[data-slot-lines="names"] > *');
    expect([...lines].map((l) => l.textContent)).toEqual(['Ada', 'Grace & Co']);
  });

  it('times itself by the length asked for', () => {
    const html = titlePage(templateById('title')!, { title: 'x' }, DEFAULT_LOOK, 7.5);
    expect(html).toContain('--d:7.5s');
  });

  it('refuses a font name or colour that would write styles', () => {
    const template = templateById('title')!;
    const bad = [
      { ...DEFAULT_LOOK, font: 'x"} body{background:url(//evil)} </style><script>' },
      { ...DEFAULT_LOOK, color: 'red;} body{display:none' },
      { ...DEFAULT_LOOK, accent: 'url(x)' },
    ];
    for (const look of bad) {
      const html = titlePage(template, { title: 'x' }, look, 4);
      expect(html).not.toContain('evil');
      expect(html).not.toContain('display:none}');
      expect(html).not.toContain('url(');
      expect(parse(html).querySelectorAll('script')).toHaveLength(0);
    }
  });

  it('asks for a chosen font first and falls back to sans serif', () => {
    const template = templateById('title')!;
    const look = { ...DEFAULT_LOOK, font: 'Open Sans' };
    expect(titlePage(template, { title: 'x' }, look, 4)).toContain('"Open Sans",sans-serif');
  });
});

describe('reading a placed title', () => {
  const look = { font: 'serif', color: '#112233', accent: '#445566' };

  it('gives back the template, the look and the words as typed', () => {
    const values = { quote: 'To be {{or}} not (url("x"))\nthat is <b>it</b>', author: 'W. S.' };
    const read = readTitle(titlePage(templateById('quote')!, values, look, 6));
    expect(read?.template?.id).toBe('quote');
    expect(read?.look).toEqual(look);
    expect(read?.values).toEqual(values);
  });

  it('follows words the assistant changed through the engine', () => {
    const page = titlePage(templateById('title')!, { title: 'Old' }, look, 4);
    const revised = instantiateGraphicTemplate(page, { fields: { title: 'New' } }).html;
    expect(readTitle(revised)?.values.title).toBe('New');
  });

  it('offers the text slots of another design', () => {
    const read = readTitle('<div data-slot="authorName">Ada</div><p>{{city}}</p>');
    expect(read?.template).toBeUndefined();
    expect(read?.fields.map((f) => [f.name, f.label])).toEqual([
      ['authorName', 'Author name'],
      ['city', 'City'],
    ]);
    expect(read?.values).toEqual({ authorName: 'Ada', city: '' });
  });

  it('gives nothing for a graphic with no words to fill in', () => {
    expect(readTitle('<div>fixed</div>')).toBeNull();
  });

  it('does not take a damaged note for a template', () => {
    const html =
      '<meta name="opencutroom-title" content="%7Bnot json"><div data-slot="title">A</div>';
    expect(readTitle(html)?.template).toBeUndefined();
  });
});
