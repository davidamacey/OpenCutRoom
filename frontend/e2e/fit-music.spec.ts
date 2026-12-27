/**
 * Fit music: a song longer than the picture loses whole bars out of its middle, once the change is kept.
 * fixtures/clicks.m4a is 32 s of clicks at 120 bpm in bars of four (2 s each), the first beat of each bar low:
 * ffmpeg -f lavfi -i "aevalsrc='if(lt(mod(t,0.5),0.08),if(lt(mod(t,2),0.5),0.9*sin(2*PI*80*t),
 *   0.25*sin(2*PI*1000*t))*exp(-30*mod(t,0.5)),0)':s=22050:d=32" -ac 1 -c:a aac -b:a 48k clicks.m4a
 */
import { clipDuration } from '@scarlet/timeline';
import { append, clipBlock, lane, openReview, panel } from './support/editor';
import { expect, test } from './support/test';

const BAR_S = 2;
/** How far a time is from the nearest bar line of the fixture. */
const offBar = (seconds: number) => Math.abs(seconds - Math.round(seconds / BAR_S) * BAR_S);

test('a long song is cut on its bars to end with the picture', async ({ page, cut }) => {
  await cut.upload('clicks.m4a');
  await append(page, cut, 'clicks.m4a', 'A1');
  const song = await cut.clip('A1');
  expect(song.timelineIn).toBe(0);
  expect(clipDuration(song)).toBeGreaterThan(30);
  const picture = clipDuration(await cut.clip('V1'));

  await clipBlock(page, song).click();
  await page.getByRole('tab', { name: 'Clip', exact: true }).click();
  const inspector = page.getByRole('region', { name: 'Inspector' });
  await inspector.getByRole('tab', { name: 'Sound', exact: true }).click();
  await inspector.getByRole('button', { name: 'Fit music' }).click();
  await expect(inspector.getByRole('status')).toContainText('waits in Review', { timeout: 90_000 });

  // Nothing changes until the editor keeps it.
  expect(await cut.clips('A1')).toHaveLength(1);
  await openReview(page);
  await panel(page, 'Review').getByRole('button', { name: 'Keep', exact: true }).first().click();

  await expect.poll(async () => (await cut.clips('A1')).length).toBe(2);
  await expect(lane(page, 'A1').locator('button[data-clip]')).toHaveCount(2);
  const [intro, ending] = await cut.clips('A1');
  expect(intro.timelineIn).toBe(0);
  expect(intro.sourceIn).toBe(0);
  // The song's own ending stays, and it ends within half a bar of the picture.
  expect(ending.sourceOut).toBeCloseTo(song.sourceOut, 2);
  expect(Math.abs(ending.timelineIn + clipDuration(ending) - picture)).toBeLessThan(
    BAR_S / 2 + 0.1
  );
  // One jump, from a bar line to a later one, with the short crossfade centred on it.
  const fade = intro.audioFadeOut ?? 0;
  expect(fade).toBeGreaterThan(0);
  expect(offBar(intro.sourceOut - fade / 2)).toBeLessThan(0.1);
  expect(offBar(ending.sourceIn + fade / 2)).toBeLessThan(0.1);
  expect(ending.sourceIn - intro.sourceOut).toBeGreaterThan(BAR_S);
  expect([intro.speed ?? 1, ending.speed ?? 1]).toEqual([1, 1]);
});
