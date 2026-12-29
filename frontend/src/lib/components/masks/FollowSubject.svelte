<!-- Follow the marked subject through the clip: how far, which way and what for. It ends in a change to review. -->
<script lang="ts">
  import type { MediaClip } from '@scarlet/timeline';
  import type {
    FollowDirection,
    MaskAbilities,
    MaskQuality,
    MaskUse,
  } from '#lib/api/generated/types.gen.js';
  import Segmented from '#lib/components/ui/Segmented.svelte';
  import type { EditorSession } from '#lib/editor/session.svelte.js';
  import type { ClipMasking, MaskWork } from '#lib/masks/work.svelte.js';

  let {
    clip,
    session,
    work,
    masking,
    abilities,
  }: {
    clip: MediaClip;
    session: EditorSession;
    work: MaskWork;
    masking: ClipMasking;
    abilities: MaskAbilities;
  } = $props();

  const id = $props.id();
  const QUALITIES: Record<MaskQuality, string> = { better: 'Better', fast: 'Fast' };

  const quality = $derived(
    abilities.qualities.includes(masking.quality)
      ? masking.quality
      : (abilities.qualities[0] ?? masking.quality)
  );
  const problem = $derived(masking.problem(clip, session.range, abilities.max_range_us));

  async function follow() {
    // A mask that is made again stays what the clip uses it for.
    const use = clip.subjectMask?.use ?? masking.use;
    const { id: clipId } = clip;
    const waits = await masking.follow(clip, session, { use, quality });
    // Another clip can be picked on by then.
    if (waits && work.clipId === clipId) work.pick(false);
  }
</script>

{#if !abilities.follow}
  <p class="text-meta text-fg-2">
    This mask service finds a subject in one picture but cannot follow it through a clip.
  </p>
{:else}
  <Segmented
    label="Follow"
    showLabel
    options={[
      { value: 'clip', label: 'Whole clip' },
      { value: 'range', label: 'Marked range' },
    ]}
    value={masking.ranged ? 'range' : 'clip'}
    onchange={(value) => (masking.ranged = value === 'range')}
  />
  <Segmented
    label="Direction"
    showLabel
    options={[
      { value: 'both', label: 'Both ways' },
      { value: 'forward', label: 'Forward' },
      { value: 'back', label: 'Back' },
    ]}
    value={masking.direction}
    onchange={(value) => (masking.direction = value as FollowDirection)}
  />
  {#if abilities.qualities.length > 1}
    <Segmented
      label="Quality"
      showLabel
      options={abilities.qualities.map((value) => ({ value, label: QUALITIES[value] }))}
      value={quality}
      onchange={(value) => (masking.quality = value as MaskQuality)}
    />
  {/if}
  {#if !clip.subjectMask}
    <Segmented
      label="Use it to"
      showLabel
      options={[
        { value: 'cutout', label: 'Cut out' },
        { value: 'effects', label: 'Blur or grade this' },
      ]}
      value={masking.use}
      onchange={(value) => (masking.use = value as MaskUse)}
    />
    <p class="text-meta text-fg-2">
      To blur or grade the rest instead, choose that here once the mask is on the clip.
    </p>
  {/if}
  <button
    type="button"
    class="btn btn-primary self-start"
    disabled={!!problem || masking.run.active}
    aria-describedby={problem ? `${id}-problem` : undefined}
    onclick={() => void follow()}
  >
    Mask
  </button>
  {#if problem}
    <p id="{id}-problem" class="text-meta text-fg-2">{problem}</p>
  {/if}
{/if}
