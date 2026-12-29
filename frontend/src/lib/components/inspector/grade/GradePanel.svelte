<!--
  Hand colour grading of one clip, over Scarlet's `Grade`. A clip can carry several corrections, applied in order.
  While a control moves, the engine draws the paused frame with the change; the page has no colour engine of its own.
-->
<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import {
    clipEnd,
    mediaSourceAt,
    type Effect,
    type Grade,
    type Timeline,
  } from '@scarlet/timeline';
  import Segmented from '#lib/components/ui/Segmented.svelte';
  import { engine } from '#lib/engine/client.js';
  import { engineError } from '#lib/engine/errors.js';
  import { formatTimestamp } from '#lib/format.js';
  import {
    gradeLayers,
    pasteGrades,
    previewEffects,
    setLayerEnabled,
    untracked,
    WHEELS,
    withGradeLayer,
    type TripleKey,
  } from '#lib/inspector/grade.js';
  import { gradeClipboard } from '#lib/inspector/gradeClipboard.svelte.js';
  import { LatestStill } from '#lib/inspector/gradePreview.svelte.js';
  import { addStill, readStills, removeStill, type Still } from '#lib/inspector/gradeStills.js';
  import { askTrackWindow, trackInstruction } from '#lib/inspector/gradeTrack.js';
  import type { Inspector } from '#lib/inspector/inspector.svelte.js';
  import { lookOps } from '#lib/inspector/ops.js';
  import { fits, type LookClip, type Placed } from '#lib/inspector/targets.js';
  import { toast } from '#lib/stores/toast.svelte.js';
  import { NOT_INSIDE } from '#lib/timeline/compound.js';
  import Group from '../Group.svelte';
  import Toggle from '../Toggle.svelte';
  import ColorWheel from './ColorWheel.svelte';
  import CurveEditor from './CurveEditor.svelte';
  import GradeWindow from './GradeWindow.svelte';
  import HueBands from './HueBands.svelte';
  import Primaries from './Primaries.svelte';
  import Qualifier from './Qualifier.svelte';
  import StillGallery from './StillGallery.svelte';
  import type { Change } from './types.js';

  let { inspector, placed }: { inspector: Inspector; placed: Placed<LookClip> } = $props();

  const PREVIEW_WIDTH = 640;
  const STILL_WIDTH = 320;
  const WHEEL_GROUPS: [string, TripleKey[]][] = [
    ['Wheels', ['lift', 'gamma', 'gain', 'offset']],
    ['Tonal wheels', ['shadows', 'midtones', 'highlights']],
  ];

  const clip = $derived(placed.clip);
  const layers = $derived(gradeLayers(clip.effects));
  let chosen = $state(0);
  /** The correction being set; one past the last is a new one, not yet on the clip. */
  const layer = $derived(Math.min(chosen, layers.length));
  const grade = $derived<Grade>(layers[layer]?.grade ?? {});
  const corrections = $derived(
    Array.from({ length: Math.max(layers.length, layer + 1) }, (_, i) => ({
      value: String(i),
      label: String(i + 1),
    }))
  );

  /** The playhead while a frame of the clip is under it. */
  const time = $derived(
    inspector.localTime(clip.id) !== null && inspector.session.playhead < clipEnd(clip) - 1e-6
      ? inspector.session.playhead
      : null
  );
  /** The recording graded; an adjustment clip grades whatever plays under it. */
  const mediaId = $derived(clip.kind === 'media' ? clip.mediaId : '');
  const asset = $derived(inspector.timeline.media.get(mediaId));

  let draft = $state.raw<Grade | null>(null);
  /** The playhead at which a control last moved: elsewhere, no frame is asked for. */
  let watched = $state<number | null>(null);
  let matte = $state(false);
  const selects = $derived(!!(grade.mask || grade.qualifier));
  const showMatte = $derived(matte && selects);
  const still = new LatestStill();

  const change = (timeline: Timeline, id: string, effects: (old: Effect[]) => Effect[]) =>
    lookOps(timeline, id, (c) => ({ effects: effects(c.effects) }));
  const setEffects = (effects: (old: Effect[]) => Effect[], description: string) =>
    void inspector.apply((t) => change(t, clip.id, effects), description);

  function edit(next: Change) {
    draft = next(grade);
    watched = time;
  }

  function commit(next: Change, description: string) {
    const at = layer;
    draft = null;
    watched = time;
    setEffects(
      (effects) => withGradeLayer(effects, at, next(gradeLayers(effects)[at]?.grade ?? {})),
      description
    );
  }

  /** The engine's frame at `at` with `effects` on the clip, laid on the saved video and not saved. */
  async function draw(effects: Effect[], at: number, width: number, signal?: AbortSignal) {
    const { projectId, project, shown: timeline } = inspector.session;
    const { pictures } = await engine.timelinePictures(
      projectId,
      {
        version: timeline!.version,
        ...(project?.branch && { branch: project.branch }),
        ops: [{ op: 'updateClip', clipId: clip.id, patch: { effects } }],
        times: [at],
        width,
      },
      signal
    );
    return pictures[0]!.jpeg;
  }

  const wanted = $derived.by(() => {
    const at = time;
    const moved = showMatte || (at !== null && watched === at);
    if (!moved || at === null || inspector.session.playing || !inspector.session.shown) return null;
    const effects = previewEffects(clip.effects, layer, draft ?? grade, showMatte);
    return {
      subject: `${clip.id}@${at}`,
      drawn: JSON.stringify(effects),
      load: async (signal: AbortSignal) =>
        `data:image/jpeg;base64,${await draw(effects, at, PREVIEW_WIDTH, signal)}`,
    };
  });
  $effect(() => {
    const request = wanted;
    untrack(() => still.want(request));
  });
  onDestroy(() => still.want(null));

  // Stills.
  let stills = $state.raw<Still[]>(untrack(() => readStills(inspector.session.projectId)));
  let reference = $state<string | null>(null);
  const compared = $derived(stills.find((s) => s.id === reference));
  let keeping = $state(false);

  async function keep() {
    if (time === null) return;
    const at = time;
    keeping = true;
    try {
      const jpeg = await draw(clip.effects, at, STILL_WIDTH);
      stills = addStill(inspector.session.projectId, {
        // Not `crypto.randomUUID`: the page is often served over plain HTTP, where it is missing.
        id: `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`,
        time: at,
        mediaId,
        grades: layers.map((l) => l.effect),
        jpeg,
      });
    } catch (e) {
      toast.error(`The still was not kept. ${engineError(e)}`);
    } finally {
      keeping = false;
    }
  }

  // Copy and paste.
  const targets = $derived(
    inspector.selected.filter((c) => fits(c, 'picture', inspector.timeline.media))
  );

  function paste({ grades, mediaId: from }: { grades: Effect[]; mediaId: string }) {
    const ids = targets.map((t) => t.clip.id);
    const tracked = gradeLayers(grades).some((l) => l.grade.mask?.keyframes?.length);
    if (tracked && targets.some((t) => t.clip.kind === 'adjustment')) {
      toast.info('An adjustment clip follows no recording, so a tracked window stays still on it.');
    } else if (tracked && targets.some((t) => t.clip.kind === 'media' && t.clip.mediaId !== from)) {
      toast.info('The tracked window follows the recording it came from. Check it on this one.');
    }
    draft = null;
    void inspector.apply(
      (t) =>
        ids.flatMap((id) =>
          lookOps(t, id, (c) => ({
            effects: pasteGrades(c.effects, c.kind === 'media' ? grades : untracked(grades)),
          }))
        ),
      'Paste grade'
    );
  }

  function copy() {
    gradeClipboard.held = {
      grades: layers.map((l) => $state.snapshot(l.effect) as Effect),
      mediaId,
    };
    toast.success('Grade copied.');
  }

  // Tracking.
  const trackable = $derived(
    clip.kind === 'media' &&
      time !== null &&
      !!layers[layer]?.grade.mask &&
      asset?.kind !== 'image' &&
      !clip.freezeFrame &&
      !inspector.timeline.busy
  );

  async function track() {
    const at = layers[layer]?.at;
    if (clip.kind !== 'media' || at === undefined || time === null) return;
    const { projectId, project, playhead } = inspector.session;
    if (inspector.session.opened.length) return void toast.info(NOT_INSIDE);
    try {
      await askTrackWindow(
        engine,
        projectId,
        project?.chatModel,
        trackInstruction(clip, at, time),
        clip.id,
        { version: inspector.session.timeline?.version, playhead, range: null, clipIds: [] }
      );
      toast.success('Asked the assistant to track the window. Review its change when it is done.');
    } catch (e) {
      toast.error(engineError(e));
    }
  }
</script>

<Group title={layers.length ? `Colour grade (${layers.length})` : 'Colour grade'}>
  <div class="flex flex-wrap items-center gap-2">
    {#if layers.length > 1 || layer > 0}
      <Segmented
        label="Correction"
        showLabel
        options={corrections}
        value={String(layer)}
        onchange={(value) => {
          draft = null;
          chosen = Number(value);
        }}
      />
    {/if}
    <button
      type="button"
      class="btn-sm"
      disabled={layer >= layers.length}
      onclick={() => (chosen = layers.length)}
    >
      Add a correction
    </button>
    <button
      type="button"
      class="btn-sm"
      disabled={layer >= layers.length}
      onclick={() => {
        const at = layer;
        draft = null;
        setEffects((effects) => withGradeLayer(effects, at, null), 'Reset a grade');
      }}
    >
      Reset this correction
    </button>
    <button type="button" class="btn-sm" disabled={!layers.length} onclick={copy}>
      Copy grade
    </button>
    <button
      type="button"
      class="btn-sm"
      disabled={!gradeClipboard.held}
      onclick={() => gradeClipboard.held && paste(gradeClipboard.held)}
    >
      {targets.length > 1 ? `Paste onto ${targets.length} clips` : 'Paste grade'}
    </button>
  </div>
  {#if layers[layer]}
    <Toggle
      label="This correction is on"
      checked={layers[layer].effect.enabled}
      onchange={(on) => {
        const at = layer;
        setEffects((effects) => setLayerEnabled(effects, at, on), 'Switch a grade');
      }}
    />
  {/if}

  <div class="sticky top-0 z-10 flex flex-col gap-1 bg-surface-1 py-1">
    {#if time === null}
      <p class="text-meta text-fg-2">
        Move the playhead over the clip to see the frame as you grade.
      </p>
    {:else if still.image}
      <img
        src={still.image}
        alt="The frame at {formatTimestamp(time)} with this grade"
        class="w-full rounded-control bg-black"
      />
    {/if}
    {#if compared}
      <img
        src="data:image/jpeg;base64,{compared.jpeg}"
        alt="Reference still at {formatTimestamp(compared.time)}"
        class="w-full rounded-control bg-black"
      />
    {/if}
    <p class="text-meta text-fg-2" role="status">{still.loading ? 'Drawing the frame' : ''}</p>
    {#if still.error}<p class="text-meta text-danger-text" role="alert">{still.error}</p>{/if}
  </div>

  {#if grade.matte}
    <p class="text-meta text-warn-text">
      This correction is saved showing its selection, so the film would show it too.
    </p>
    <button
      type="button"
      class="btn-sm self-start"
      onclick={() => commit((g) => ({ ...g, matte: undefined }), 'Grade: hide the selection')}
    >
      Turn it off
    </button>
  {/if}
  <Toggle
    label="Show what is selected (not saved)"
    checked={showMatte}
    disabled={!selects}
    onchange={(on) => (matte = on)}
  />

  <Group title="Primaries" open>
    <Primaries {grade} {edit} {commit} />
  </Group>
  {#each WHEEL_GROUPS as [title, keys] (title)}
    <Group {title}>
      <div class="grid grid-cols-[repeat(auto-fit,minmax(11rem,1fr))] gap-3">
        {#each WHEELS.filter((w) => keys.includes(w.key)) as wheel (wheel.key)}
          <ColorWheel {wheel} {grade} {edit} {commit} />
        {/each}
      </div>
    </Group>
  {/each}
  <Group title="Curves"><CurveEditor {grade} {edit} {commit} /></Group>
  <Group title="Hue bands"><HueBands {grade} {edit} {commit} /></Group>
  <Group title="Colour selection"><Qualifier {grade} {edit} {commit} /></Group>
  <Group title="Window">
    <GradeWindow
      {grade}
      {edit}
      {commit}
      sourceTime={time === null || clip.kind !== 'media' ? null : mediaSourceAt(clip, time)}
      ontrack={trackable ? () => void track() : undefined}
    />
  </Group>

  <Group title="Stills">
    <button
      type="button"
      class="btn-sm self-start"
      disabled={time === null || !layers.length || keeping}
      onclick={() => void keep()}
    >
      Keep a still of this frame
    </button>
    <StillGallery
      {stills}
      {reference}
      onapply={paste}
      onremove={(s) => {
        stills = removeStill(inspector.session.projectId, s.id);
      }}
      onreference={(id) => (reference = id)}
    />
  </Group>
</Group>
