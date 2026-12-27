// @vitest-environment jsdom
// What a title is drawn from: our template, a design saved in a style, or a placed graphic's own page.
import { GraphicRenderRequest } from '@scarlet/shared';
import { describe, expect, it } from 'vitest';
import { designSources, pageSource, ready, templateSource, titleRequest } from './source';
import { DEFAULT_LOOK, templateById } from './templates';

const guides = [
  {
    id: 'sty_1',
    name: 'news',
    graphics: [
      {
        id: 'gfx_1',
        name: 'Name card',
        duration: 7,
        html: '<div data-slot="name">Sample name</div><div data-slot="role">Role</div>',
      },
      { id: 'gfx_2', name: 'Logo', assetId: 'ast_1' },
      { id: 'gfx_3', name: 'Wipe', html: '<div>no words</div>' },
    ],
  },
];
const strict = (options: unknown) => GraphicRenderRequest.strict().parse(options);

describe('a built-in template', () => {
  const source = templateSource(templateById('title')!);

  it('needs its first field and nothing else', () => {
    expect(ready(source, {})).toBe(false);
    expect(ready(source, { title: '  ' })).toBe(false);
    expect(ready(source, { title: 'Hi' })).toBe(true);
  });

  it('sends a page named after its words', () => {
    const request = titleRequest(source, { title: 'Hi' }, DEFAULT_LOOK, 4);
    expect(strict(request.options)).toEqual({ name: 'Title: Hi', duration: 4 });
    expect(request.html).toContain('data-slot="title">Hi</div>');
  });

  it('keeps a long name inside what the engine takes', () => {
    const request = titleRequest(source, { title: 'x'.repeat(400) }, DEFAULT_LOOK, 4);
    expect(() => strict(request.options)).not.toThrow();
  });
});

describe('a saved design', () => {
  it('lists the designs with words to fill in', () => {
    const found = designSources(guides as never);
    expect(found.map((d) => [d.id, d.label])).toEqual([['sty_1/gfx_1', 'news: Name card']]);
    expect(found[0].source.values).toEqual({ name: 'Sample name', role: 'Role' });
    expect(found[0].source.seconds).toBe(7);
  });

  it('names the design and sends only the words that changed, never a page', () => {
    const { source } = designSources(guides as never)[0];
    const request = titleRequest(source, { name: 'Ada', role: 'Role' }, DEFAULT_LOOK, 7);
    expect(request.html).toBeUndefined();
    expect(strict(request.options)).toEqual({
      name: 'Name card',
      duration: 7,
      styleGuideId: 'sty_1',
      graphicId: 'gfx_1',
      fields: { name: 'Ada' },
    });
  });
});

describe('a placed graphic', () => {
  it('is drawn again from itself', () => {
    const source = pageSource(
      { fields: [{ name: 'name', label: 'Name' }], values: { name: 'Ada' } },
      'med_1',
      3
    );
    const request = titleRequest(source, { name: 'Grace' }, DEFAULT_LOOK, 3);
    expect(request.html).toBeUndefined();
    expect(strict(request.options)).toEqual({
      duration: 3,
      basedOn: 'med_1',
      fields: { name: 'Grace' },
    });
  });

  it('of ours is rebuilt from its template, on top of the old one', () => {
    const template = templateById('title')!;
    const source = pageSource(
      { template, look: DEFAULT_LOOK, fields: template.fields, values: { title: 'Old' } },
      'med_1',
      5
    );
    const request = titleRequest(source, { title: 'New' }, DEFAULT_LOOK, 5);
    expect(request.options.basedOn).toBe('med_1');
    expect(request.html).toContain('>New</div>');
  });
});
