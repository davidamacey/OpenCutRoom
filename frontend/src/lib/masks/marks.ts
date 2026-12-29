// What the user marked: per subject the clicks, box or words on each frame, in the shape a follow sends. Every change
// answers a new list; a frame or a subject left with nothing goes.
import type {
  FollowedSubject,
  MaskBox,
  MaskPoint,
  MaskPrompt,
  MaskSubject,
} from '#lib/api/generated/types.gen.js';

export type Marks = readonly FollowedSubject[];

const isEmpty = (prompt: MaskPrompt) => !prompt.points?.length && !prompt.box && !prompt.text;

export const promptAt = (marks: Marks, object: number, timeUs: number): MaskPrompt =>
  marks.find((s) => s.object === object)?.prompts.find((p) => p.time_us === timeUs)?.prompt ?? {};

/** `marks` with the prompt of one subject on one frame replaced; the frames stay in order. */
export function withPrompt(
  marks: Marks,
  object: number,
  timeUs: number,
  prompt: MaskPrompt
): FollowedSubject[] {
  const others = (marks.find((s) => s.object === object)?.prompts ?? []).filter(
    (p) => p.time_us !== timeUs
  );
  const prompts = isEmpty(prompt) ? others : [...others, { time_us: timeUs, prompt }];
  prompts.sort((a, b) => a.time_us - b.time_us);
  return [...marks.filter((s) => s.object !== object), { object, prompts }]
    .filter((s) => s.prompts.length)
    .sort((a, b) => a.object - b.object);
}

export const withPoint = (prompt: MaskPrompt, point: MaskPoint): MaskPrompt => ({
  ...prompt,
  points: [...(prompt.points ?? []), point],
});

export const withBox = (prompt: MaskPrompt, box: MaskBox | undefined): MaskPrompt => ({
  ...prompt,
  box,
});

export const withWords = (prompt: MaskPrompt, words: string): MaskPrompt => ({
  ...prompt,
  text: words.trim() || undefined,
});

/** Without the last click, else without the box, else without the words. */
export function withoutLast(prompt: MaskPrompt): MaskPrompt {
  if (prompt.points?.length) return { ...prompt, points: prompt.points.slice(0, -1) };
  return prompt.box ? withBox(prompt, undefined) : {};
}

/** What to find in one frame: the subjects that are marked there with more than what to leave out. */
export const subjectsAt = (marks: Marks, timeUs: number): MaskSubject[] =>
  marks.flatMap(({ object, prompts }) => {
    const prompt = prompts.find((p) => p.time_us === timeUs)?.prompt;
    const says = prompt && (prompt.box || prompt.text || prompt.points?.some((p) => p.keep));
    return says ? [{ object, prompt }] : [];
  });

/** The frames with a mark, earliest first. */
export const markedTimes = (marks: Marks): number[] =>
  [...new Set(marks.flatMap((s) => s.prompts.map((p) => p.time_us)))].sort((a, b) => a - b);

export const withoutTime = (marks: Marks, timeUs: number): FollowedSubject[] =>
  marks
    .map((s) => ({ ...s, prompts: s.prompts.filter((p) => p.time_us !== timeUs) }))
    .filter((s) => s.prompts.length);
