// What a title is drawn from, and the render request that draws it: one of our templates (its page is sent), a design
// saved in a style (named, with the changed words), or a placed graphic (drawn again from itself).
import type { StyleGuideRecord } from '@scarlet/shared';
import { textFields, titlePage, type ReadTitle, type TitleValues } from './page';
import type { DrawRequest } from './render';
import { DEFAULT_LOOK, type TitleField, type TitleLook, type TitleTemplate } from './templates';

export interface TitleSource {
  name: string;
  fields: TitleField[];
  /** What the form starts with. */
  values: TitleValues;
  seconds: number;
  template?: TitleTemplate;
  look?: TitleLook;
  design?: { styleGuideId: string; graphicId: string };
  /** The placed graphic this one replaces. */
  basedOn?: string;
}

/** A saved design with no length of its own. */
const DESIGN_SECONDS = 5;
/** The engine's longest media name (GraphicRenderRequest.name). */
const NAME_MAX = 200;

export const templateSource = (template: TitleTemplate): TitleSource => ({
  name: template.name,
  fields: template.fields,
  values: {},
  seconds: template.seconds,
  template,
  look: DEFAULT_LOOK,
});

export interface DesignChoice {
  id: string;
  label: string;
  source: TitleSource;
}

/** The style designs drawn from a page that has places for words. */
export function designSources(guides: StyleGuideRecord[]): DesignChoice[] {
  return guides.flatMap((guide) =>
    guide.graphics.flatMap((graphic) => {
      const { fields, values } = textFields(graphic.html ?? '');
      if (!fields.length) return [];
      const source = {
        name: graphic.name,
        fields,
        values,
        seconds: graphic.duration ?? DESIGN_SECONDS,
        design: { styleGuideId: guide.id, graphicId: graphic.id },
      };
      return [{ id: `${guide.id}/${graphic.id}`, label: `${guide.name}: ${graphic.name}`, source }];
    })
  );
}

export const pageSource = (read: ReadTitle, mediaId: string, seconds: number): TitleSource => ({
  name: read.template?.name ?? '',
  ...read,
  seconds,
  basedOn: mediaId,
});

/** A template's first field is its words; a design already holds some. */
export const ready = (source: TitleSource, values: TitleValues): boolean =>
  !source.template || !!values[source.template.fields[0].name]?.trim();

export function titleRequest(
  source: TitleSource,
  values: TitleValues,
  look: TitleLook,
  seconds: number
): DrawRequest {
  const { template, design, basedOn } = source;
  const about = { duration: seconds, ...(basedOn && { basedOn }) };
  if (template) {
    const words = values[template.fields[0].name]?.trim().replace(/\s+/g, ' ');
    const name = `${template.name}: ${words}`.slice(0, NAME_MAX);
    return {
      options: { name, ...about },
      html: titlePage(template, values, look, seconds),
    };
  }
  const changed = Object.entries(values).filter(([name, value]) => value !== source.values[name]);
  return {
    options: {
      ...(design && { name: source.name, ...design }),
      ...about,
      fields: Object.fromEntries(changed),
    },
  };
}
