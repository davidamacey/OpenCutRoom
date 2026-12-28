<!--
  Lies over the programme's picture: takes the clicks and the box that say what to mask, from the pointer or the
  keyboard, and shows what was found. `covered` is true while another monitor lies over the programme.
-->
<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { announce } from '#lib/announce.svelte.js';
  import type { MaskPrompt } from '#lib/api/generated/types.gen.js';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { timelineController } from '#lib/editor/shared.js';
  import { mediaClip } from '#lib/inspector/targets.js';
  import {
    canvasPoint,
    placePicture,
    toPicture,
    toPictureBox,
    type Point,
  } from '#lib/masks/geometry.js';
  import { withBox, withoutLast, withPoint } from '#lib/masks/marks.js';
  import { findSentence, howToMark } from '#lib/masks/sentences.js';
  import { MICROS, momentAt } from '#lib/masks/time.js';
  import { maskWork } from '#lib/masks/work.svelte.js';
  import type { PlayerController } from '#lib/player/controller.svelte.js';
  import { DRAG_SLOP_PX } from '#lib/timeline/controller.svelte.js';
  import MaskPicture from './MaskPicture.svelte';

  let { player, covered }: { player: PlayerController; covered: boolean } = $props();

  const session = editorSession();
  const timeline = timelineController();
  const work = maskWork(session);
  onDestroy(() => work.dispose());

  /** A key moves the cross this share of the canvas's width; ten times as far with Shift. */
  const STEP = 0.01;

  const canvas = $derived(session.project?.settings);
  const clip = $derived(
    work.clipId && timeline.base ? mediaClip(timeline.base, work.clipId)?.clip : undefined
  );
  const masking = $derived(clip && work.of(clip));
  const moment = $derived(clip && canvas ? momentAt(clip, session.playhead, canvas.fps) : null);
  const placement = $derived.by(() => {
    const { width, height } = (clip && timeline.media.get(clip.mediaId)) ?? {};
    if (!clip || !canvas || !moment || !width || !height) return null;
    return placePicture(clip, moment.local, { width, height }, canvas);
  });
  const picking = $derived(work.picking && !covered && !!clip);

  const abilities = $derived(work.status?.abilities);
  const prompts = $derived(abilities?.prompts ?? []);
  const prompt = $derived((moment && masking?.prompt(moment.timeUs)) || {});
  const found = $derived(moment ? masking?.found.get(moment.timeUs) : undefined);

  /** The mask on the clip, else the one that waits for review. */
  const followed = $derived.by(() => {
    if (!clip || !moment) return null;
    const { subjectMask } = clip;
    const made = masking?.result;
    const from = subjectMask
      ? { mediaId: subjectMask.mediaId, start: subjectMask.sourceStart }
      : made && { mediaId: made.media_id, start: made.start_us / MICROS };
    if (!from) return null;
    const time = moment.source - from.start;
    const length = timeline.media.get(from.mediaId)?.duration ?? Infinity;
    return time >= 0 && time < length ? { mediaId: from.mediaId, time } : null;
  });

  /** Where a press began and is now; it draws a box once it has moved. */
  let press = $state<{ from: Point; to: Point; dragged: boolean } | null>(null);
  let cross = $state<Point | null>(null);
  /** The box's first corner, set from the keyboard. */
  let corner = $state<Point | null>(null);
  let missed = $state(false);

  const drawing = $derived.by(() => {
    if (!placement) return null;
    if (press?.dragged) return toPictureBox(placement, press.from, press.to);
    return corner && cross && toPictureBox(placement, corner, cross);
  });
  const says = $derived.by(() => {
    if (!moment) return 'The playhead is off the clip. Move it back to mark the subject.';
    if (!placement) return 'The size of this file is not known yet, so it cannot be marked.';
    if (missed) return 'That is outside the clip’s picture.';
    if (corner) return 'Move the cross to the opposite corner and press B again.';
    return findSentence(found, prompt, howToMark(prompts));
  });

  $effect(() => {
    if (picking) untrack(() => player.pause());
    else {
      press = null;
      cross = null;
      corner = null;
      missed = false;
    }
  });

  function mark(change: (prompt: MaskPrompt) => MaskPrompt): void {
    if (moment && masking) masking.mark(moment.timeUs, change, !!abilities?.find);
  }

  function markPoint(at: Point, other: boolean): void {
    const point = placement && prompts.includes('points') ? toPicture(placement, at) : null;
    missed = !point;
    if (!point) return;
    const keep = work.keep !== other;
    mark((p) => withPoint(p, { ...point, keep }));
    announce(keep ? 'Marked as the subject' : 'Marked as not the subject');
  }

  function markBox(from: Point, to: Point): void {
    const box = placement && prompts.includes('box') ? toPictureBox(placement, from, to) : null;
    missed = !box;
    if (!box) return;
    mark((p) => withBox(p, box));
    announce('Drew a box around the subject');
  }

  const pointAt = (e: PointerEvent & { currentTarget: HTMLElement }) =>
    canvasPoint(e.currentTarget.getBoundingClientRect(), canvas!, e.clientX, e.clientY);

  function onpointerdown(e: PointerEvent & { currentTarget: HTMLElement }) {
    if (e.button !== 0 || !e.isPrimary || !canvas) return;
    cross = null;
    corner = null;
    if (player.playing) return player.pause();
    e.currentTarget.setPointerCapture(e.pointerId);
    const from = pointAt(e);
    press = { from, to: from, dragged: false };
  }

  function onpointermove(e: PointerEvent & { currentTarget: HTMLElement }) {
    if (!press || !canvas) return;
    const { width, height } = e.currentTarget.getBoundingClientRect();
    const pixels = Math.min(width / canvas.width, height / canvas.height);
    const to = pointAt(e);
    const moved = Math.hypot(to.x - press.from.x, to.y - press.from.y) * pixels;
    press = { ...press, to, dragged: press.dragged || moved > DRAG_SLOP_PX };
  }

  function onpointerup(e: PointerEvent & { currentTarget: HTMLElement }) {
    if (!press) return;
    if (press.dragged) markBox(press.from, press.to);
    else markPoint(press.from, e.shiftKey);
    press = null;
  }

  /** What a key does here; false leaves it to the player and the timeline. */
  function takeKey(e: KeyboardEvent): boolean {
    if (!canvas || e.ctrlKey || e.metaKey || e.altKey) return false;
    const at = cross ?? { x: canvas.width / 2, y: canvas.height / 2 };
    const step = canvas.width * STEP * (e.shiftKey ? 10 : 1);
    const moves: Record<string, [number, number]> = {
      ArrowLeft: [-step, 0],
      ArrowRight: [step, 0],
      ArrowUp: [0, -step],
      ArrowDown: [0, step],
    };
    const move = moves[e.key];
    if (move) {
      cross = {
        x: Math.min(canvas.width, Math.max(0, at.x + move[0])),
        y: Math.min(canvas.height, Math.max(0, at.y + move[1])),
      };
      missed = false;
    } else if (e.key === 'Enter') {
      cross = at;
      markPoint(at, e.shiftKey);
    } else if (e.key.toLowerCase() === 'b') {
      cross = at;
      if (corner) markBox(corner, at);
      corner = corner ? null : at;
    } else if (e.key === 'Backspace' || e.key === 'Delete') {
      mark(withoutLast);
      announce('Took back the last mark');
    } else if (e.key === ',' || e.key === '.') {
      player.step(e.key === ',' ? -1 : 1);
    } else if (e.key === ' ') {
      player.toggle();
    } else if (e.key === 'Escape') {
      if (corner) corner = null;
      else work.pick(false);
    } else return false;
    return true;
  }

  function onkeydown(e: KeyboardEvent) {
    if (!takeKey(e)) return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

{#if !covered && canvas && placement && moment && !player.playing}
  {#if picking || work.view !== 'picture'}
    <MaskPicture
      {canvas}
      {placement}
      view={work.view}
      file={picking && clip ? { mediaId: clip.mediaId, time: moment.source } : null}
      found={found?.state === 'found' ? found.frame : null}
      {followed}
      subject={masking?.subject ?? 1}
      prompt={picking ? prompt : {}}
      {drawing}
      {cross}
    />
  {/if}
{/if}
{#if picking}
  <!-- The whole monitor, so that a click beside the picture is answered and does not play the cut. -->
  <button
    type="button"
    aria-label="Pick the subject on the picture"
    aria-describedby="mask-pick-keys"
    class="absolute inset-0 cursor-crosshair touch-none select-none focus-visible:outline-2 focus-visible:-outline-offset-2"
    {@attach (node) => node.focus({ preventScroll: true })}
    {onpointerdown}
    {onpointermove}
    {onpointerup}
    onpointercancel={() => (press = null)}
    {onkeydown}
  ></button>
  <p id="mask-pick-keys" class="sr-only">
    The arrow keys move a cross over the picture, with Shift in larger steps. Enter marks the
    subject there and Shift with Enter what to leave out. B sets one corner of a box, and B again
    the other. Backspace takes back the last mark. Comma and full stop go one frame back and on.
    Space plays. Escape ends picking.
  </p>
  <div
    class="absolute bottom-2 left-1/2 flex max-w-full -translate-x-1/2 items-center gap-2 rounded-control bg-black/75 px-2 py-1"
  >
    <p role="status" class="text-meta text-fg-1">{says}</p>
    <button type="button" class="btn-sm" onclick={() => work.pick(false)}>Done picking</button>
  </div>
{/if}
