<!-- The AI mask of a clip's subject: ask for it, see it, correct it, use it. -->
<script lang="ts">
  import { untrack } from 'svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Segmented from '#lib/components/ui/Segmented.svelte';
  import type { Inspector } from '#lib/inspector/inspector.svelte.js';
  import type { Placed } from '#lib/inspector/targets.js';
  import { momentAt } from '#lib/masks/time.js';
  import { maskWork, type MaskView } from '#lib/masks/work.svelte.js';
  import FollowSubject from '../masks/FollowSubject.svelte';
  import PickSubject from '../masks/PickSubject.svelte';
  import WornMask from '../masks/WornMask.svelte';
  import Proposed from '../voice/Proposed.svelte';
  import Group from './Group.svelte';

  let { inspector, placed }: { inspector: Inspector; placed: Placed } = $props();

  const session = untrack(() => inspector.session);
  const work = maskWork(session);

  const clip = $derived(placed.clip);
  const clipId = $derived(clip.id);
  const video = $derived(inspector.timeline.media.get(clip.mediaId)?.kind === 'video');
  const blocked = $derived(inspector.noTools(clip) !== null);
  const worn = $derived(clip.subjectMask);
  const masking = $derived(work.of(clip));
  const run = $derived(masking.run);
  const abilities = $derived(work.status?.ready ? work.status.abilities : null);

  $effect(() => work.show(clipId));
  $effect(() => {
    if (video && !blocked && untrack(() => !work.status)) void work.check();
  });

  function pick() {
    const fps = session.project?.settings.fps ?? 30;
    if (!work.picking && !momentAt(clip, session.playhead, fps)) session.seek(clip.timelineIn);
    work.pick(!work.picking);
  }
</script>

{#if video && (worn || !blocked)}
  <Group title="Subject mask">
    {#if worn}
      <WornMask {inspector} {clip} mask={worn} />
    {/if}
    {#if worn || work.picking || masking.result}
      <Segmented
        label="Show the mask"
        showLabel
        options={[
          { value: 'picture', label: 'Off' },
          { value: 'tint', label: 'Tint' },
          { value: 'matte', label: 'Black and white' },
        ]}
        value={work.view}
        onchange={(value) => (work.view = value as MaskView)}
      />
    {/if}
    {#if blocked}
      <!-- The inspector says why at the top. -->
    {:else if abilities}
      <button type="button" class="btn-sm self-start" aria-pressed={work.picking} onclick={pick}>
        {worn ? 'Fix from here' : 'Pick on the picture'}
      </button>
      {#if worn && work.picking && !masking.marks.length}
        <p class="text-meta text-fg-2">
          The marks this mask was made from are not kept on this page, so it is made again from what
          you mark now.
        </p>
      {/if}
      <PickSubject {clip} {session} {work} {masking} {abilities} />
      {#if work.picking || masking.marks.length}
        <FollowSubject {clip} {session} {work} {masking} {abilities} />
      {/if}
      {#if run.active}
        <p class="text-meta text-fg-2">
          Following the subject. You can go on editing; the mask comes back as a change to review.
        </p>
      {:else if run.job?.state === 'cancelled'}
        <p class="text-meta text-fg-2" role="status">Cancelled. Your marks are kept.</p>
      {/if}
      <Proposed
        {run}
        done={run.job?.state === 'succeeded'
          ? 'The mask went to Review. Keep it there to put it on the clip.'
          : null}
        {session}
      />
      <p class="text-meta text-fg-3">
        Masks are made by {abilities.model}. Only this clip’s file is sent to it.
      </p>
    {:else if work.error}
      <ErrorState message={work.error} onretry={() => void work.check()} />
    {:else if work.status}
      <p class="text-meta text-fg-2">
        {work.status.reason ?? 'AI masks are off.'}
        <a class="underline" href="/settings">Open Settings</a>
      </p>
      <button type="button" class="btn-sm self-start" onclick={() => void work.check()}>
        Check again
      </button>
    {:else}
      <p class="text-meta text-fg-2" role="status">Asking whether masks can be made</p>
    {/if}
  </Group>
{/if}
