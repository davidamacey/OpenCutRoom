<!--
  Ask for music or a sound effect. The length and the tempo start as the cut's (or the chosen clip's), and what comes
  back is heard in the queue before it is added.
-->
<script lang="ts">
  import { untrack } from 'svelte';
  import LicenceNote from './LicenceNote.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import Segmented from '#lib/components/ui/Segmented.svelte';
  import type { SoundKind } from '#lib/api/generated/types.gen.js';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { engine, engineError } from '#lib/engine/client.js';
  import { pickModel } from '#lib/gen/form.js';
  import type { GenQueue } from '#lib/gen/queue.svelte.js';
  import {
    buildSoundRequest,
    cutSpan,
    cutTempo,
    fitSeconds,
    musicIn,
    soundModels,
  } from '#lib/gen/sound.js';
  import type { GenModel } from '#lib/gen/types.js';

  let {
    queue,
    models: all,
    clipId = null,
  }: { queue: GenQueue; models: GenModel[]; clipId?: string | null } = $props();

  const session = editorSession();
  const uid = $props.id();

  let sound = $state<SoundKind>('music');
  let prompt = $state('');
  let wantedModel = $state('');
  /** Undefined follows the cut; null is a box being retyped. */
  let wantedSeconds = $state<number | null | undefined>(undefined);
  let bpm = $state<number | null>(null);
  let count = $state(1);
  let tempoNote = $state('');
  let matching = $state(false);
  let sending = $state(false);

  const models = $derived(soundModels(all, sound));
  const model = $derived(pickModel(models, wantedModel));
  const limits = $derived(model?.limits ?? null);
  const clip = $derived(clipId ?? session.selectedClipIds[0] ?? null);
  const span = $derived(cutSpan(session.timeline, clip));
  const usual = $derived(sound === 'music' ? 30 : 5);
  const fitted = $derived(limits ? fitSeconds(span ? span.to - span.from : usual, limits) : usual);
  const seconds = $derived(wantedSeconds === undefined ? fitted : wantedSeconds);
  const takesTempo = $derived(sound === 'music' && !!limits?.accepts.includes('bpm'));
  const music = $derived(
    span ? musicIn(session.timeline, session.project?.media ?? [], span, clip) : null
  );
  const ready = $derived(!!limits && seconds !== null && prompt.trim().length > 0 && !sending);

  async function matchTempo() {
    if (!music || !limits) return;
    const [played, range] = [music, limits.bpm];
    matching = true;
    tempoNote = '';
    try {
      const reading = await engine.musicBeats(session.projectId, played.mediaId, {
        from: played.sourceIn,
        to: played.sourceOut,
      });
      const tempo = cutTempo(played, reading, range);
      if ('bpm' in tempo) bpm = tempo.bpm;
      else tempoNote = tempo.why;
    } catch (e) {
      tempoNote = `Could not read the beats: ${engineError(e)}`;
    } finally {
      matching = false;
    }
  }

  // Once, when the cut and a model that takes a tempo are both there.
  let matched = false;
  $effect(() => {
    if (matched || !takesTempo || !music) return;
    matched = true;
    untrack(() => void matchTempo());
  });

  async function send(event: SubmitEvent) {
    event.preventDefault();
    if (!model || !limits || seconds === null) return;
    sending = true;
    await queue.submit(
      buildSoundRequest({
        sound,
        prompt,
        model,
        seconds: fitSeconds(seconds, limits),
        bpm,
        count,
        branch: session.project?.branch,
      })
    );
    sending = false;
  }
</script>

<form class="flex flex-col gap-3" onsubmit={send}>
  <Segmented
    label="Kind of sound"
    options={[
      { value: 'music', label: 'Music' },
      { value: 'sound_effect', label: 'Sound effect' },
    ]}
    value={sound}
    onchange={(value) => (sound = value as SoundKind)}
  />

  <div>
    <label class="label" for="{uid}-prompt">Prompt</label>
    <textarea
      id="{uid}-prompt"
      class="input"
      rows="3"
      maxlength="2000"
      bind:value={prompt}
      placeholder={sound === 'music' ? 'Mood, style and instruments' : 'What is heard'}></textarea>
  </div>

  <div>
    <label class="label" for="{uid}-model">Model</label>
    <select
      id="{uid}-model"
      class="select"
      value={model?.id ?? ''}
      onchange={(e) => (wantedModel = e.currentTarget.value)}
    >
      {#each models as m (m.id)}
        <option value={m.id} disabled={!m.available}>{m.name}</option>
      {/each}
    </select>
    {#each models.filter((m) => !m.available) as m (m.id)}
      <p class="mt-1 text-meta break-words text-fg-3">{m.name}: {m.reason ?? 'not available'}</p>
    {/each}
    {#if !models.length}
      <p class="mt-1 text-meta text-fg-2">
        The generation server has no model for this. It needs OpenSoundRoom behind Hearth.
      </p>
    {/if}
    {#if model?.licence}<div class="mt-1"><LicenceNote licence={model.licence} /></div>{/if}
  </div>

  <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
    <div>
      <label class="label" for="{uid}-seconds">Length (seconds)</label>
      <input
        id="{uid}-seconds"
        class="input"
        type="number"
        step="any"
        min={limits?.min_seconds}
        max={limits?.max_seconds}
        bind:value={() => seconds, (typed) => (wantedSeconds = typed)}
      />
      <button
        type="button"
        class="btn-sm mt-1"
        disabled={!span}
        onclick={() => (wantedSeconds = undefined)}
      >
        {span?.clip ? 'Fit the selected clip' : 'Fit the cut'}
      </button>
      {#if limits}
        <p class="mt-1 text-meta text-fg-3">
          This model makes {limits.min_seconds} to {limits.max_seconds} s.
        </p>
      {/if}
    </div>
    {#if takesTempo}
      <div>
        <label class="label" for="{uid}-bpm">Tempo (BPM, optional)</label>
        <input
          id="{uid}-bpm"
          class="input"
          type="number"
          step="1"
          min={limits?.bpm?.min}
          max={limits?.bpm?.max}
          bind:value={bpm}
        />
        <button
          type="button"
          class="btn-sm mt-1"
          disabled={!music || matching}
          onclick={matchTempo}
        >
          {matching ? 'Listening' : 'Match this cut'}
        </button>
        <p class="mt-1 text-meta break-words text-fg-3">
          {tempoNote || (music ? 'A wish: the result is measured.' : 'The cut has no music.')}
        </p>
      </div>
    {/if}
  </div>

  {#if (limits?.max_count ?? 1) > 1}
    <div>
      <label class="label" for="{uid}-count">Versions</label>
      <select id="{uid}-count" class="select" bind:value={count}>
        {#each Array.from({ length: limits?.max_count ?? 1 }, (_, i) => i + 1) as n (n)}
          <option value={n}>{n}</option>
        {/each}
      </select>
    </div>
  {/if}

  <p class="text-meta text-fg-2">Listen under Queue, then add the one you like to the cut.</p>
  <button type="submit" class="btn btn-primary self-start" disabled={!ready}>
    <Icon name="wand-sparkles" /> Generate
  </button>
</form>
