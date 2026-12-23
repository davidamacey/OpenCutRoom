<!-- The transition into a clip from the one before it: a built-in style or an imported pack. -->
<script lang="ts">
  import {
    BUILTIN_TRANSITIONS,
    planTransitions,
    TransitionDirection,
    type Transition,
  } from '@scarlet/timeline';
  import type { Inspector } from '#lib/inspector/inspector.svelte.js';
  import { RANGES } from '#lib/inspector/numbers.js';
  import { transitionOps, type TransitionChoice } from '#lib/inspector/ops.js';
  import type { Placed } from '#lib/inspector/targets.js';
  import NumberField from './NumberField.svelte';

  let { inspector, placed }: { inspector: Inspector; placed: Placed | null } = $props();

  const clip = $derived(placed?.clip);
  const current = $derived(clip?.transitionIn);
  const info = $derived(BUILTIN_TRANSITIONS.find((t) => t.id === current?.type));
  /** 'cut', a built-in id, or 'pack:<id>'. */
  const selected = $derived(
    !current ? 'cut' : current.type === 'pack' ? `pack:${current.packId}` : current.type
  );
  // What the render will do with it, such as running shorter for want of footage.
  const note = $derived.by(() => {
    const timeline = inspector.timeline.base;
    if (!timeline || !clip?.transitionIn) return undefined;
    const plan = planTransitions(timeline, inspector.timeline.media, inspector.timeline.fps);
    return plan.joins.find((j) => j.clipId === clip.id)?.note;
  });
  const directions = $derived(
    TransitionDirection.options.filter((d) => {
      if (!info?.supportsDirection) return false;
      if (info.id === 'zoom') return d === 'in' || d === 'out';
      if (info.id === 'spin') return d === 'left' || d === 'right';
      return d !== 'in' && d !== 'out';
    })
  );

  const save = (id: string, choice: TransitionChoice | null) =>
    void inspector.apply(
      (t) => transitionOps(t, id, choice),
      choice ? 'Set a transition' : 'Remove a transition'
    );

  const asChoice = (t: Transition): TransitionChoice => ({
    type: t.type,
    duration: t.duration,
    direction: t.direction,
    color: t.color,
    ...(t.packId && {
      pack: { id: t.packId, name: t.packName ?? '', mode: t.packMode },
    }),
  });

  function choose(id: string, value: string) {
    if (value === 'cut') return save(id, null);
    const pack = inspector.packs.find((p) => `pack:${p.id}` === value);
    if (pack) {
      return save(id, {
        type: 'pack',
        duration: pack.duration,
        pack: { id: pack.id, name: pack.name, mode: pack.mode },
      });
    }
    const builtin = BUILTIN_TRANSITIONS.find((t) => t.id === value);
    if (builtin) save(id, { type: builtin.id });
  }
</script>

{#if clip && placed?.track.kind === 'video'}
  <div class="flex flex-col gap-3">
    <label>
      <span class="label">Into this clip</span>
      <select
        class="select"
        value={selected}
        onchange={(e) => choose(clip.id, e.currentTarget.value)}
      >
        <option value="cut">Straight cut</option>
        {#each BUILTIN_TRANSITIONS as t (t.id)}<option value={t.id}>{t.name}</option>{/each}
        {#each inspector.packs as pack (pack.id)}
          <option value="pack:{pack.id}">{pack.name}</option>
        {/each}
        {#if current?.type === 'pack' && !inspector.packs.some((p) => p.id === current.packId)}
          <option value={selected}>{current.packName ?? 'Custom transition'}</option>
        {/if}
      </select>
    </label>
    {#if current}
      {#if info}<p class="text-meta text-fg-2">{info.description}</p>{/if}
      <NumberField
        label="Length (s)"
        range={RANGES.transition}
        value={current.duration}
        onchange={(duration) => save(clip.id, { ...asChoice(current), duration })}
      />
      {#if directions.length}
        <label>
          <span class="label">Direction</span>
          <select
            class="select"
            value={current.direction}
            onchange={(e) =>
              save(clip.id, {
                ...asChoice(current),
                direction: TransitionDirection.parse(e.currentTarget.value),
              })}
          >
            {#each directions as direction (direction)}
              <option value={direction}>{direction}</option>
            {/each}
          </select>
        </label>
      {/if}
      {#if info?.supportsColor}
        <label>
          <span class="label">Colour</span>
          <input
            type="color"
            class="input h-10"
            value={current.color?.slice(0, 7) ?? '#000000'}
            onchange={(e) => save(clip.id, { ...asChoice(current), color: e.currentTarget.value })}
          />
        </label>
      {/if}
      {#if note}<p class="chip chip-warn whitespace-normal">{note}</p>{/if}
    {/if}
  </div>
{:else}
  <p class="text-meta text-fg-2">Select a picture clip to set how the video moves into it.</p>
{/if}
