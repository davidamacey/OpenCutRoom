// What the page says about a question to the mask service, and what is marked, in words.
import type { MaskPrompt, PromptKind } from '#lib/api/generated/types.gen.js';
import { plural } from '#lib/format.js';
import type { Found } from './work.svelte';

export function howToMark(prompts: readonly PromptKind[]): string {
  const ways = [
    prompts.includes('points') && 'Click the subject; Shift-click what to leave out.',
    prompts.includes('box') && 'Drag to draw a box around it.',
  ];
  return ways.filter(Boolean).join(' ') || 'This model takes only words.';
}

export function findSentence(found: Found | undefined, prompt: MaskPrompt, how: string): string {
  if (!found) {
    return prompt.points?.length
      ? 'Marked what to leave out. The mask shows once the subject has been followed again.'
      : how;
  }
  if (found.state === 'asking') return 'Looking for the subject';
  if (found.state === 'failed') return found.error;
  const missing = found.frame.objects.filter((o) => !o.seen).map((o) => o.object);
  if (!missing.length) return 'Found. Click what is missing, or Shift-click what does not belong.';
  if (missing.length === found.frame.objects.length) {
    return 'Nothing was found here. Click the middle of the subject, or draw a box around it.';
  }
  return `Subject ${missing.join(' and ')} was not found here.`;
}

export const markWords = ({ points = [], box, text }: MaskPrompt): string =>
  [points.length && plural(points.length, 'click'), box && 'a box', text && `"${text}"`]
    .filter(Boolean)
    .join(', ');
