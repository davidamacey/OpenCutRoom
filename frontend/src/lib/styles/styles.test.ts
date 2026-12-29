import { describe, expect, it } from 'vitest';
import type { LearnSession, StyleGuideRecord, Task } from '@scarlet/shared';
import {
  framesNotice,
  learnedRules,
  projectStyle,
  projectStyleText,
  savedShots,
  studyState,
  videosChanged,
} from './styles';

const video = (status: 'ready' | 'preparing' | 'failed') => ({ id: status, status });
const session = (extra: object = {}) =>
  ({
    videos: [],
    styleDraft: { transitions: [], graphics: [], sounds: [], description: '', instructions: '' },
    skillDraft: { description: '', instructions: '' },
    ...extra,
  }) as unknown as LearnSession;
const task = (state: string) => ({ state }) as Task;

describe('studyState', () => {
  it('names each stage of a study', () => {
    const ready = session({ videos: [video('ready')] });
    expect(studyState(session()).label).toBe('No videos yet');
    expect(studyState(session({ videos: [video('preparing')] })).label).toBe('Preparing videos');
    expect(studyState(ready).label).toBe('Ready to study');
    expect(studyState(ready, task('queued')).label).toBe('Waiting to study');
    expect(studyState(ready, task('running')).label).toBe('Studying');
    expect(studyState(ready, task('waiting_for_user')).label).toBe('Has a question');
    expect(studyState(ready, task('failed')).label).toBe('Study failed');
    expect(
      studyState(session({ skillDraft: { description: '', instructions: 'cut fast' } })).label
    ).toBe('Draft ready');
    expect(
      studyState(session({ videos: [video('ready')], savedAt: '2026-01-01T00:00:00Z' })).label
    ).toBe('Saved');
  });

  it('says so when no video could be prepared', () => {
    expect(studyState(session({ videos: [video('failed')] }))).toEqual({
      label: 'Videos failed',
      tone: 'chip-danger',
    });
  });
});

describe('learnedRules', () => {
  const review = (finishedCount: number, choices: object[]) =>
    session({ review: { finishedCount, choices } });

  it('counts the videos that show each rule', () => {
    const rows = learnedRules(
      review(4, [
        { rule: 'Open directly.', videoIds: ['a', 'b', 'c'] },
        { rule: 'Cut the setup.', videoIds: ['b'], fromOriginal: true },
      ])
    );
    expect(rows).toEqual([
      { rule: 'Open directly.', support: 'in 3 of 4 videos' },
      { rule: 'Cut the setup.', support: 'in 1 of 4 videos · from the original' },
    ]);
  });

  it('leaves the count out when only one video was studied', () => {
    const rows = learnedRules(
      review(1, [
        { rule: 'Open directly.', videoIds: ['a'] },
        { rule: 'Cut the setup.', videoIds: ['a'], fromOriginal: true },
      ])
    );
    expect(rows.map((r) => r.support)).toEqual(['', 'from the original']);
  });

  it('has nothing for a study without a review', () => {
    expect(learnedRules(session())).toEqual([]);
  });
});

describe('videosChanged', () => {
  const skillDraft = { description: '', instructions: 'cut fast' };

  it('is said only of a draft made before the videos changed', () => {
    expect(videosChanged(session({ needsStudy: true, skillDraft }))).toBe(true);
    expect(videosChanged(session({ needsStudy: false, skillDraft }))).toBe(false);
    expect(videosChanged(session({ skillDraft }))).toBe(false);
    expect(videosChanged(session({ needsStudy: true }))).toBe(false);
  });
});

describe('framesNotice', () => {
  it('names the model and says when the footage leaves the server', () => {
    expect(framesNotice('Sonnet', false)).toMatch(/Frames.*\(Sonnet\).*leave this server/);
    expect(framesNotice('qwen', true)).toMatch(/model server of your own/);
    expect(framesNotice(undefined, false)).toMatch(/the chosen model\./);
  });
});

const guide = (id: string, name: string, shots?: object[]) =>
  ({ id, name, shots }) as unknown as StyleGuideRecord;

describe('project style', () => {
  const guides = [guide('sg_1', 'daylight'), guide('sg_2', 'night')];

  it('reads back the style that was picked, whatever it is called now', () => {
    const text = projectStyleText(guides[1]!);
    expect(text).toContain('@night');
    expect(projectStyle({ name: 'old-name', text }, guides)).toEqual({
      guideId: 'sg_2',
      other: undefined,
    });
  });

  it('keeps a guide written another way apart from a picked one', () => {
    expect(projectStyle(undefined, guides)).toEqual({ guideId: '', other: undefined });
    expect(projectStyle({ name: 'Brand book', text: 'Blue.' }, guides)).toEqual({
      guideId: '',
      other: 'Brand book',
    });
  });
});

describe('savedShots', () => {
  it('lists the shots of every style with the style they are in', () => {
    const rows = savedShots([guide('a', 'a'), guide('b', 'b', [{ id: 's1', name: 'Card' }])]);
    expect(rows.map((r) => [r.guide.name, r.shot.name])).toEqual([['b', 'Card']]);
  });
});
