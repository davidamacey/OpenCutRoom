// A title's page: built from a template and the words, and read back from a placed graphic so it can be changed.
import { extractGraphicSlots, instantiateGraphicTemplate } from '@scarlet/shared';
import {
  blankPage,
  safeLook,
  templateById,
  type TitleField,
  type TitleLook,
  type TitleTemplate,
} from './templates';

/** The note a title keeps of its template and look. The words are read from the page itself. */
const NOTE = 'opencutroom-title';

export type TitleValues = Record<string, string>;

export function titlePage(
  template: TitleTemplate,
  values: TitleValues,
  look: TitleLook,
  seconds: number
): string {
  // Every field is named, so an empty one is hidden rather than left as it was.
  const fields = Object.fromEntries(template.fields.map((f) => [f.name, values[f.name] ?? '']));
  const { html } = instantiateGraphicTemplate(blankPage(template, look, seconds), { fields });
  // Percent-encoded, brackets too, so nothing in it is taken for markup, a placeholder or a link to a file.
  const note = encodeURIComponent(JSON.stringify({ template: template.id, look: safeLook(look) }))
    .replaceAll('(', '%28')
    .replaceAll(')', '%29');
  return html.replace('<head>', () => `<head><meta name="${NOTE}" content="${note}">`);
}

export interface ReadTitle {
  /** Set when the page is one of ours. */
  template?: TitleTemplate;
  look?: TitleLook;
  fields: TitleField[];
  values: TitleValues;
}

function readNote(html: string): { template: TitleTemplate; look: TitleLook } | null {
  const content = new DOMParser()
    .parseFromString(html, 'text/html')
    .querySelector(`meta[name="${NOTE}"]`)
    ?.getAttribute('content');
  if (!content) return null;
  try {
    const note = JSON.parse(decodeURIComponent(content));
    const template = templateById(String(note.template));
    const { font, color, accent } = note.look;
    if (!template || ![font, color, accent].every((v) => typeof v === 'string')) return null;
    return { template, look: { font, color, accent } };
  } catch {
    return null;
  }
}

/** `authorName` as "Author name". */
const labelOf = (name: string): string => {
  const words = name
    .replace(/([a-z])([A-Z])/g, '$1 $2')
    .replace(/[_-]+/g, ' ')
    .toLowerCase();
  return words.charAt(0).toUpperCase() + words.slice(1);
};

/** The words a design has places for, and what each holds now. */
export function textFields(html: string): { fields: TitleField[]; values: TitleValues } {
  const fields: TitleField[] = [];
  const values: TitleValues = {};
  for (const { name, kind, sample } of extractGraphicSlots(html)) {
    if (kind !== 'text' && kind !== 'lines') continue;
    fields.push({ name, label: labelOf(name), ...(kind === 'lines' && { lines: true }) });
    const held = Array.isArray(sample) ? sample.join('\n') : String(sample);
    // A blank nothing filled yet reads as its own `{{name}}`; a picture's slot is not words.
    values[name] = /^\{\{.*\}\}$/.test(held) || held === '(sample image)' ? '' : held;
  }
  return { fields, values };
}

/** A placed graphic's page as a form, or null when it has no words to fill in. */
export function readTitle(html: string): ReadTitle | null {
  const read = textFields(html);
  const note = readNote(html);
  if (note) {
    const values = Object.fromEntries(
      note.template.fields.map((f) => [f.name, read.values[f.name] ?? ''])
    );
    return { ...note, fields: note.template.fields, values };
  }
  return read.fields.length ? read : null;
}
