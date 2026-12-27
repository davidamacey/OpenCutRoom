<!--
  Ask for a picture or a video: from words, from a frame of the cut (image to video), as another take of a clip, or to
  fill a gap. The Sound tab asks for music and sound effects. The models, sizes and lengths come from
  `GET /api/gen/models`.
-->
<script lang="ts">
  import { errorMessage } from '#lib/api/http.js';
  import { onMount, untrack } from 'svelte';
  import { timelineDuration } from '@scarlet/timeline';
  import AiMadeNote from './AiMadeNote.svelte';
  import CutFrame from './CutFrame.svelte';
  import LicenceNote from './LicenceNote.svelte';
  import SoundForm from './SoundForm.svelte';
  import EmptyState from '#lib/components/ui/EmptyState.svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import Segmented from '#lib/components/ui/Segmented.svelte';
  import Skeleton from '#lib/components/ui/Skeleton.svelte';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { formatTimestamp } from '#lib/format.js';
  import { genModels } from '#lib/gen/api.js';
  import {
    buildRequest,
    findGaps,
    gapKey,
    modelsOfKind,
    pickModel,
    pickSize,
    type Target,
  } from '#lib/gen/form.js';
  import type { GenQueue } from '#lib/gen/queue.svelte.js';
  import type { ModelsResponse } from '#lib/gen/types.js';

  let { queue, clipId = null }: { queue: GenQueue; clipId?: string | null } = $props();

  const session = editorSession();
  const uid = $props.id();

  let answer = $state.raw<ModelsResponse | null>(null);
  let loadError = $state<string | null>(null);
  let kind = $state('video');
  let prompt = $state('');
  let wantedModel = $state('');
  let wantedSize = $state('');
  let wantedSeconds = $state<number | null>(null);
  let useFrame = $state(false);
  let enhance = $state(false);
  let targetType = $state(untrack(() => (clipId ? 'take' : 'file')));
  let wantedGap = $state('');
  let sending = $state(false);

  const video = $derived(kind === 'video');
  const models = $derived(modelsOfKind(answer?.items ?? [], video ? 'video' : 'image'));
  const model = $derived(pickModel(models, wantedModel));
  const settings = $derived(session.project?.settings);
  const size = $derived(
    model ? pickSize(model, wantedSize, settings?.width ?? 16, settings?.height ?? 9) : ''
  );
  const seconds = $derived(
    Math.min(wantedSeconds ?? model?.default_seconds ?? 1, model?.max_seconds ?? 1)
  );
  const duration = $derived(session.timeline ? timelineDuration(session.timeline) : 0);
  const gaps = $derived(findGaps(session.timeline));
  const gap = $derived(gaps.find((g) => gapKey(g) === wantedGap) ?? gaps[0]);
  const clip = $derived(clipId ?? session.selectedClipIds[0] ?? null);
  const target = $derived.by<Target>(() => {
    if (targetType === 'take' && clip) return { type: 'take', clipId: clip };
    if (targetType === 'gap' && gap) return { type: 'gap', gap };
    return { type: 'file' };
  });
  const canStartFromFrame = $derived(
    video && target.type !== 'gap' && duration > 0 && !!model?.capabilities.includes('i2v')
  );
  const frameTime = $derived(Math.min(session.playhead, Math.max(0, duration - 0.05)));
  const ready = $derived(!!model && prompt.trim().length > 0 && !sending && answer?.available);

  async function load() {
    loadError = null;
    try {
      answer = await genModels();
    } catch (e) {
      loadError = errorMessage(e);
    }
  }

  async function send(event: SubmitEvent) {
    event.preventDefault();
    if (!model) return;
    sending = true;
    await queue.submit(
      buildRequest({
        video,
        prompt,
        model,
        size,
        seconds,
        frameTime: canStartFromFrame && useFrame ? frameTime : null,
        // Read only for a video that starts from a frame, which needs a timeline to take it from.
        version: session.timeline?.version ?? '',
        enhance: enhance && !!answer?.chat_model,
        branch: session.project?.branch,
        target,
      })
    );
    sending = false;
  }

  onMount(() => void load());
</script>

<section aria-label="Generate" class="surface flex flex-col gap-3 p-4">
  {#if loadError}
    <ErrorState message={loadError} onretry={load} />
  {:else if !answer}
    <Skeleton count={1} height="h-40" />
  {:else if !answer.configured}
    <EmptyState
      icon="wand-sparkles"
      title="Generation is not set up"
      description={answer.reason ?? 'Add a generation server in Settings.'}
    >
      {#snippet action()}<a class="btn" href="/settings">Open Settings</a>{/snippet}
    </EmptyState>
  {:else if !answer.available}
    <ErrorState message={answer.reason ?? 'Generation is not available.'} onretry={load} />
    <a class="self-start text-meta underline" href="/settings">Check the connection in Settings</a>
  {:else}
    <Segmented
      label="What to make"
      options={[
        { value: 'video', label: 'Video' },
        { value: 'image', label: 'Picture' },
        { value: 'sound', label: 'Sound' },
      ]}
      value={kind}
      onchange={(value) => (kind = value)}
    />
  {/if}
  {#if answer?.available && kind === 'sound'}
    <SoundForm {queue} models={answer.items} {clipId} />
  {:else if answer?.available}
    <form class="flex flex-col gap-3" onsubmit={send}>
      <div>
        <label class="label" for="{uid}-prompt">Prompt</label>
        <textarea
          id="{uid}-prompt"
          class="input"
          rows="4"
          maxlength="4000"
          bind:value={prompt}
          placeholder={video ? 'What happens in the shot' : 'What is in the picture'}></textarea>
        {#if answer.chat_model}
          <label class="mt-1 flex items-center gap-2 text-control">
            <input type="checkbox" bind:checked={enhance} />
            Let {answer.chat_model} write a fuller prompt
          </label>
        {/if}
      </div>

      <div>
        <span class="label" id="{uid}-target">Where it goes</span>
        <Segmented
          label="Where it goes"
          options={[
            { value: 'file', label: 'New file' },
            { value: 'take', label: 'Take of a clip', disabled: !clip },
            { value: 'gap', label: 'Fill a gap', disabled: gaps.length === 0 },
          ]}
          value={target.type}
          onchange={(value) => (targetType = value)}
        />
        {#if target.type === 'take'}
          <p class="mt-1 text-meta text-fg-2">
            Added to the clip's takes; the cut changes only when you use it.
          </p>
        {/if}
      </div>

      {#if target.type === 'gap' && gap}
        <div>
          <label class="label" for="{uid}-gap">Gap</label>
          <select
            id="{uid}-gap"
            class="select"
            value={gapKey(gap)}
            onchange={(e) => (wantedGap = e.currentTarget.value)}
          >
            {#each gaps as g (gapKey(g))}
              <option value={gapKey(g)}>
                {formatTimestamp(g.start)} to {formatTimestamp(g.end)}
              </option>
            {/each}
          </select>
          <div class="mt-2 flex gap-2">
            {#if gap.start > 0}
              <CutFrame time={gap.start - 1 / (settings?.fps ?? 30)} label="Before" />
            {/if}
            {#if gap.end < duration}
              <CutFrame time={gap.end} label="After" />
            {/if}
          </div>
        </div>
      {/if}

      <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <div>
          <label class="label" for="{uid}-model">Model</label>
          <select
            id="{uid}-model"
            class="select"
            value={model?.id ?? ''}
            onchange={(e) => (wantedModel = e.currentTarget.value)}
          >
            {#each models as m (m.id)}
              <option value={m.id} disabled={!m.available}>
                {m.name}{m.available ? '' : ` (${m.reason ?? 'not available'})`}
              </option>
            {/each}
          </select>
          {#if model?.best_for}<p class="mt-1 text-meta text-fg-2">{model.best_for}</p>{/if}
          {#if model}<div class="mt-1"><LicenceNote licence={model.licence} /></div>{/if}
        </div>
        <div>
          <label class="label" for="{uid}-size">Size</label>
          <select
            id="{uid}-size"
            class="select"
            value={size}
            onchange={(e) => (wantedSize = e.currentTarget.value)}
          >
            {#each model?.sizes ?? [] as s (s)}
              <option value={s}>{s}</option>
            {/each}
          </select>
        </div>
      </div>

      {#if video && target.type !== 'gap' && model?.max_seconds}
        <div>
          <label class="label" for="{uid}-seconds">Length: {seconds} s</label>
          <input
            id="{uid}-seconds"
            class="range"
            type="range"
            min="1"
            max={model.max_seconds}
            step="1"
            value={seconds}
            oninput={(e) => (wantedSeconds = e.currentTarget.valueAsNumber)}
          />
        </div>
      {/if}

      {#if canStartFromFrame}
        <div>
          <label class="flex items-center gap-2 text-control">
            <input type="checkbox" bind:checked={useFrame} />
            Start from a frame of the cut
          </label>
          {#if useFrame}
            <input
              class="range"
              type="range"
              aria-label="Frame time"
              min="0"
              max={duration}
              step={1 / (settings?.fps ?? 30)}
              value={frameTime}
              oninput={(e) => session.seek(e.currentTarget.valueAsNumber)}
            />
            <div class="flex max-w-sm"><CutFrame time={frameTime} label="First frame" /></div>
          {/if}
        </div>
      {/if}

      <button type="submit" class="btn btn-primary self-start" disabled={!ready}>
        <Icon name="wand-sparkles" /> Generate
      </button>
    </form>
  {/if}
  {#if answer?.available}<AiMadeNote />{/if}
</section>
