<!-- What is marked on a clip: the subject the next mark is for, a word for it, and the marked frames. -->
<script lang="ts">
  import type { MediaClip } from '@scarlet/timeline';
  import type { MaskAbilities } from '#lib/api/generated/types.gen.js';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import Segmented from '#lib/components/ui/Segmented.svelte';
  import type { EditorSession } from '#lib/editor/session.svelte.js';
  import { formatTimestamp } from '#lib/format.js';
  import { markedTimes, withWords } from '#lib/masks/marks.js';
  import { findSentence, howToMark, markWords } from '#lib/masks/sentences.js';
  import { MICROS, momentAt, playedAt } from '#lib/masks/time.js';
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
  /** The longest description the service takes. */
  const MOST_CHARACTERS = 200;

  const fps = $derived(session.project?.settings.fps ?? 30);
  const moment = $derived(momentAt(clip, session.playhead, fps));
  const prompt = $derived(moment ? masking.prompt(moment.timeUs) : {});
  const found = $derived(moment ? masking.found.get(moment.timeUs) : undefined);
  const times = $derived(markedTimes(masking.marks));
  const subjects = $derived(
    [...new Set([...masking.marks.map((s) => s.object), masking.subject])].sort((a, b) => a - b)
  );
  const marksOf = (subject: number) => masking.marks.some((s) => s.object === subject);

  const said = $derived(prompt.text ?? '');
  /** What is typed; it starts as the words given for this frame and subject. */
  let words = $derived(said);

  function addSubject() {
    let next = 1;
    while (subjects.includes(next)) next += 1;
    masking.subject = next;
  }

  function say(event: SubmitEvent) {
    event.preventDefault();
    if (moment) masking.mark(moment.timeUs, (p) => withWords(p, words), abilities.find);
  }

  const whatIsMarked = (timeUs: number) =>
    masking.marks
      .flatMap((s) => s.prompts.filter((p) => p.time_us === timeUs).map((p) => markWords(p.prompt)))
      .join('; ');
</script>

{#if work.picking}
  {#if found?.state === 'failed' && moment}
    <ErrorState message={found.error} onretry={() => void masking.ask(moment.timeUs)} />
  {:else}
    <p class="text-meta text-fg-2">
      {moment
        ? findSentence(found, prompt, howToMark(abilities.prompts))
        : 'The playhead is off the clip. Move it back to mark the subject.'}
    </p>
  {/if}
  {#if abilities.prompts.includes('points')}
    <Segmented
      label="A click"
      showLabel
      options={[
        { value: 'keep', label: 'Keeps' },
        { value: 'leave', label: 'Leaves out' },
      ]}
      value={work.keep ? 'keep' : 'leave'}
      onchange={(value) => (work.keep = value === 'keep')}
    />
  {/if}
  {#if abilities.prompts.includes('text')}
    <form class="flex items-end gap-2" onsubmit={say}>
      <div class="min-w-0 flex-1">
        <label class="label" for="{id}-words">Or say what it is</label>
        <input
          id="{id}-words"
          type="text"
          class="input"
          placeholder="the dog"
          maxlength={MOST_CHARACTERS}
          bind:value={words}
        />
      </div>
      <button type="submit" class="btn-sm" disabled={!moment || words.trim() === said}>
        Find it
      </button>
    </form>
  {/if}
  <div class="flex flex-wrap items-center gap-2">
    {#if subjects.length > 1}
      <Segmented
        label="Marks are for subject"
        showLabel
        options={subjects.map((n) => ({ value: String(n), label: String(n) }))}
        value={String(masking.subject)}
        onchange={(value) => (masking.subject = Number(value))}
      />
    {/if}
    {#if subjects.length < abilities.max_objects && subjects.every(marksOf)}
      <button type="button" class="btn-sm" onclick={addSubject}>Add another subject</button>
    {/if}
  </div>
{/if}

{#if times.length}
  <ul class="flex flex-col gap-1" aria-label="Marked frames">
    {#each times as time (time)}
      {const at = $derived(playedAt(clip, time / MICROS))}
      {const label = $derived(formatTimestamp(at))}
      <li class="flex items-center gap-2 text-meta">
        <button
          type="button"
          class="btn-sm btn-ghost font-mono tabular-nums"
          aria-label="Go to the marks at {label}"
          onclick={() => session.seek(at)}
        >
          {label}
        </button>
        <span class="min-w-0 flex-1 truncate">{whatIsMarked(time)}</span>
        <button
          type="button"
          class="btn-sm btn-ghost btn-icon"
          aria-label="Remove the marks at {label}"
          onclick={() => masking.forget(time)}
        >
          <Icon name="x" />
        </button>
      </li>
    {/each}
  </ul>
  <button type="button" class="btn-sm self-start" onclick={() => masking.startOver()}>
    Remove all marks
  </button>
{/if}
