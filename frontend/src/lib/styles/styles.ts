// What the Styles page says about a study, a project's style and saved shots.
import {
  hasLearnDraftContent,
  type LearnSession,
  type StyleGuideRecord,
  type StyleGuideShot,
  type Task,
  type TaskState,
} from '@scarlet/shared';

const ACTIVE: readonly TaskState[] = ['queued', 'claimed', 'running', 'waiting_for_user'];

export const isWorking = (task: Task | undefined): boolean => !!task && ACTIVE.includes(task.state);

export type Tone = '' | 'chip-accent' | 'chip-success' | 'chip-warn' | 'chip-danger';

export interface StudyState {
  label: string;
  tone: Tone;
}

/** Where a study stands. `task` is its latest run, known only for the study that is open. */
export function studyState(session: LearnSession, task?: Task): StudyState {
  if (task?.state === 'waiting_for_user') return { label: 'Has a question', tone: 'chip-warn' };
  if (task?.state === 'queued') return { label: 'Waiting to study', tone: 'chip-accent' };
  if (isWorking(task)) return { label: 'Studying', tone: 'chip-accent' };
  if (session.videos.some((v) => v.status === 'preparing')) {
    return { label: 'Preparing videos', tone: 'chip-accent' };
  }
  if (task?.state === 'failed') return { label: 'Study failed', tone: 'chip-danger' };
  if (session.videos.length && session.videos.every((v) => v.status === 'failed')) {
    return { label: 'Videos failed', tone: 'chip-danger' };
  }
  if (session.savedAt) return { label: 'Saved', tone: 'chip-success' };
  if (hasLearnDraftContent(session)) return { label: 'Draft ready', tone: 'chip-success' };
  if (!session.videos.length) return { label: 'No videos yet', tone: '' };
  return { label: 'Ready to study', tone: '' };
}

/** The videos a run can use. */
export const readyVideos = (session: LearnSession) =>
  session.videos.filter((v) => v.status === 'ready');

/** Whether there is a draft to read on the page. */
export function hasDraft(session: LearnSession): boolean {
  const { styleDraft: style, skillDraft: skill } = session;
  return !!(style?.description || style?.instructions || style?.preview || skill?.instructions);
}

/** A run leaves this false; adding or removing a video sets it again. */
export const videosChanged = (session: LearnSession) => !!session.needsStudy && hasDraft(session);

export interface LearnedRule {
  rule: string;
  /** What shows the rule, in words; empty when there is nothing to add. */
  support: string;
}

/** The rules of the last study. With one video there is nothing to count. */
export function learnedRules({ review }: LearnSession): LearnedRule[] {
  if (!review) return [];
  const { choices, finishedCount } = review;
  return choices.map(({ rule, videoIds, fromOriginal }) => ({
    rule,
    support: [
      finishedCount > 1 && `in ${videoIds.length} of ${finishedCount} videos`,
      fromOriginal && 'from the original',
    ]
      .filter(Boolean)
      .join(' · '),
  }));
}

/** What leaves this machine when a study runs, said beside the button. */
export function framesNotice(model: string | undefined, local: boolean): string {
  const who = model ? `the chosen model (${model})` : 'the chosen model';
  const where = local
    ? 'It runs on a model server of your own.'
    : 'That model belongs to a cloud provider, so they leave this server.';
  return `Frames from these videos, what is measured in them and what is said are sent to ${who}. ${where} Helper models set for watching and listening are sent them too.`;
}

/**
 * The engine keeps one style guide per project, as words it puts into every request there. Picking a saved style
 * writes a pointer to it, so later changes to the style are followed.
 */
export function projectStyleText(guide: Pick<StyleGuideRecord, 'id' | 'name'>): string {
  return `This project uses the saved style @${guide.name} (styleGuideId "${guide.id}"). Before any edit, open it with style_guide_get (name "@${guide.name}") and follow it for captions, graphics, transitions, sounds and colour, in place of the default style.`;
}

export interface ProjectStyle {
  /** The saved style the project points at, if it points at one. */
  guideId: string;
  /** The name of a guide written some other way (pasted or attached in chat). */
  other: string | undefined;
}

export function projectStyle(
  current: { name: string; text?: string } | undefined,
  guides: readonly StyleGuideRecord[]
): ProjectStyle {
  if (!current) return { guideId: '', other: undefined };
  const picked = guides.find((g) => current.text?.includes(`(styleGuideId "${g.id}")`));
  return picked ? { guideId: picked.id, other: undefined } : { guideId: '', other: current.name };
}

export interface SavedShotRow {
  shot: StyleGuideShot;
  guide: StyleGuideRecord;
}

export const savedShots = (guides: readonly StyleGuideRecord[]): SavedShotRow[] =>
  guides.flatMap((guide) => (guide.shots ?? []).map((shot) => ({ shot, guide })));
