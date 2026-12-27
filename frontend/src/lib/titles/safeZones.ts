// Guides for phone formats, and the captions that leave them. A guide is the largest frame of its shape in the middle
// of the picture. In 9:16 the safe area keeps clear what Reels and Stories draw over (Meta's ad guidance: 14% at the
// top, 35% at the bottom, 6% at each side); 4:5 and 1:1 posts keep the 5% graphics margin of SMPTE ST 2046-1.
import { CaptionStyle, type CaptionClip, type Timeline, type Track } from '@scarlet/timeline';

export const GUIDES = ['9:16', '4:5', '1:1'] as const;
export type Guide = (typeof GUIDES)[number];

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

const SHAPES: Record<Guide, number> = { '9:16': 9 / 16, '4:5': 4 / 5, '1:1': 1 };
/** Kept clear at the top, bottom and each side, as shares of the guide's frame. */
const MARGINS: Record<Guide, [number, number, number]> = {
  '9:16': [0.14, 0.35, 0.06],
  '4:5': [0.05, 0.05, 0.05],
  '1:1': [0.05, 0.05, 0.05],
};

export function guideFrame(guide: Guide, width: number, height: number): Rect {
  const w = Math.min(width, height * SHAPES[guide]);
  const h = w / SHAPES[guide];
  return { x: (width - w) / 2, y: (height - h) / 2, width: w, height: h };
}

export function safeRect(guide: Guide, width: number, height: number): Rect {
  const frame = guideFrame(guide, width, height);
  const [top, bottom, side] = MARGINS[guide];
  return {
    x: frame.x + frame.width * side,
    y: frame.y + frame.height * top,
    width: frame.width * (1 - 2 * side),
    height: frame.height * (1 - top - bottom),
  };
}

export interface FontSpec {
  family: string;
  weight: number;
  sizePx: number;
}
export type Measure = (text: string, font: FontSpec) => number;

const WEIGHTS = { normal: 400, medium: 500, semibold: 600, bold: 700, black: 900 };

/**
 * Where a caption's box falls in the frame, as Scarlet lays it out (chromeCaptions.ts): centred on `y`, at most
 * `maxWidth` wide, lines 1.28 em apart, padded when it has a background. The text is measured here with this
 * browser's fonts, so a box is close rather than exact.
 */
export function captionBox(
  text: string,
  style: Partial<CaptionStyle>,
  width: number,
  height: number,
  measure: Measure
): Rect {
  const s = CaptionStyle.parse(style);
  const sizePx = Math.max(1, Math.round(s.fontSize * height));
  const boxed = !!s.backgroundColor || (s.backdropBlur ?? 0) > 0;
  const padX = boxed ? Math.max(4, Math.round(sizePx * 0.44)) : 0;
  const padY = boxed ? Math.max(2, Math.round(sizePx * 0.24)) : 0;
  const widest = s.maxWidth * width;
  const room = Math.max(1, widest - 2 * padX);
  const font = { family: s.fontFamily, weight: WEIGHTS[s.fontWeight ?? 'normal'], sizePx };
  let longest = 0;
  let rows = 0;
  for (const line of (s.uppercase ? text.toUpperCase() : text).split('\n')) {
    const wide = measure(line, font);
    longest = Math.max(longest, wide);
    rows += Math.max(1, Math.ceil(wide / room));
  }
  const w = Math.min(widest, longest + 2 * padX);
  const h = rows * sizePx * 1.28 + 2 * padY;
  const margin = (width - widest) / 2;
  const slack = widest - w;
  const x = margin + (s.align === 'left' ? 0 : s.align === 'right' ? slack : slack / 2);
  return { x, y: s.y * height - h / 2, width: w, height: h };
}

/** Whether `box` reaches outside `zone` by more than rounding. */
export function leaves(box: Rect, zone: Rect): boolean {
  return (
    box.x < zone.x - 1 ||
    box.y < zone.y - 1 ||
    box.x + box.width > zone.x + zone.width + 1 ||
    box.y + box.height > zone.y + zone.height + 1
  );
}

export interface OutsideCaption {
  clip: CaptionClip;
  track: Track;
  box: Rect;
}

/** The captions the video shows that reach outside `zone`. */
export function captionsOutside(
  timeline: Timeline,
  zone: Rect,
  width: number,
  height: number,
  measure: Measure
): OutsideCaption[] {
  const outside: OutsideCaption[] = [];
  for (const track of timeline.tracks) {
    if (track.kind !== 'caption' || track.hidden) continue;
    for (const clip of track.clips) {
      if (clip.kind !== 'caption' || clip.enabled === false || !clip.text.trim()) continue;
      const style = { ...timeline.captionStyle, ...track.captionStyle, ...clip.style };
      const box = captionBox(clip.text, style, width, height, measure);
      if (leaves(box, zone)) outside.push({ clip, track, box });
    }
  }
  return outside;
}

/** Text width by the browser's own canvas; an average letter's where there is none. */
export function canvasMeasure(): Measure {
  const context = document.createElement('canvas').getContext('2d');
  return (text, { family, weight, sizePx }) => {
    if (!context) return text.length * sizePx * 0.55;
    context.font = `${weight} ${sizePx}px "${family.replace(/["\\]/g, '')}", sans-serif`;
    return context.measureText(text).width;
  };
}
