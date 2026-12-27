<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import type { SettingsView } from '#lib/api/generated/index.js';
  import { apiGet, errorMessage } from '#lib/api/http.js';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import Segmented from '#lib/components/ui/Segmented.svelte';
  import { startFilms, type Quality } from './api.js';
  import JobStatus from './JobStatus.svelte';
  import { JobFollower } from '#lib/api/jobFollower.svelte.js';
  import { MAIN_MIX, mixLabel } from '#lib/mixes/mixes.js';
  import { SvelteSet } from 'svelte/reactivity';

  /** A mix a film can be made of: its saved version (none yet is `null`) and its shape. */
  interface Choice {
    name: string;
    head: string | null;
    shape: string;
  }

  /** The most films the server takes in one request. */
  const MAX_FILMS = 20;

  let {
    projectId,
    version,
    mix = MAIN_MIX,
    shape = '',
    others = [],
  }: {
    projectId: string;
    /** The version of the open mix. */
    version: string;
    /** The mix open in the editor, and its shape. */
    mix?: string;
    shape?: string;
    /** The project's other mixes. */
    others?: Choice[];
  } = $props();

  const choices = $derived<Choice[]>([{ name: mix, head: version, shape }, ...others]);
  // The open mix is ticked to begin with.
  const ticked = new SvelteSet<string>(untrack(() => [mix]));
  const chosen = $derived(choices.filter((c) => c.head && ticked.has(c.name)));
  const several = $derived(choices.length > 1);

  // Scarlet's three levels and its words for them.
  const LEVELS: { value: Quality; label: string; hint: string }[] = [
    {
      value: 'compressed',
      label: 'Compressed',
      hint: 'A smaller file for sharing a draft. Softer picture.',
    },
    {
      value: 'high',
      label: 'High',
      hint: 'Looks the same as the original, in a smaller file.',
    },
    {
      value: 'original',
      label: 'Original quality',
      hint: 'Matches the original footage, for re-editing or grading. About the size of the original.',
    },
  ];

  let quality = $state<Quality>('high');
  /** The owner's tick; it counts only while films can be sent. */
  let wanted = $state(true);
  let settings = $state<SettingsView | null>();
  const loaded = apiGet<SettingsView>('/settings').then(
    (s) => (settings = s),
    () => (settings = null)
  );
  const connected = $derived(!!(settings?.openprocessor_url && settings.openprocessor_key_set));
  // The server sends a film only with all four; without them it is left for the library's own scan.
  const sendable = $derived(connected && !!(settings?.op_project && settings.op_films_dir));
  const ingest = $derived(sendable && wanted);
  let runs = $state.raw<{ name: string; run: JobFollower }[]>([]);
  let starting = $state(false);
  let refused = $state<string | null>(null);
  const active = $derived(starting || runs.some(({ run }) => run.active));
  onDestroy(() => runs.forEach(({ run }) => run.stop()));

  async function start() {
    if (active || !chosen.length || chosen.length > MAX_FILMS) return;
    const films = chosen.map(({ name, head }) => ({ mix: name, version: head! }));
    runs.forEach(({ run }) => run.stop());
    runs = [];
    refused = null;
    starting = true;
    try {
      await loaded;
      const { jobs, not_queued } = await startFilms(projectId, { quality, ingest, mixes: films });
      runs = jobs.map((job, i) => {
        const run = new JobFollower();
        void run.start(async () => job);
        return { name: films[i]!.mix, run };
      });
      if (not_queued.length) {
        const names = not_queued.map((name) => mixLabel({ name })).join(', ');
        refused = `The queue is full. Not queued: ${names}. Export them when a film has finished.`;
      }
    } catch (e) {
      refused = errorMessage(e);
    } finally {
      starting = false;
    }
  }

  const hint = $derived(LEVELS.find((level) => level.value === quality)?.hint);
</script>

<section class="surface flex flex-col gap-3 p-4" aria-labelledby="film-title">
  <h2 id="film-title" class="text-title font-semibold">Film (MP4)</h2>
  <Segmented
    label="Quality"
    showLabel
    options={LEVELS}
    value={quality}
    onchange={(value) => (quality = value as Quality)}
  />
  <p class="text-meta text-fg-2">{hint}</p>
  {#if several}
    <fieldset class="flex flex-col gap-1">
      <legend class="label">Mixes</legend>
      {#each choices as choice (choice.name)}
        <label class="flex items-center gap-2 text-body">
          <input
            type="checkbox"
            checked={ticked.has(choice.name)}
            disabled={!choice.head}
            onchange={(e) =>
              e.currentTarget.checked ? ticked.add(choice.name) : ticked.delete(choice.name)}
          />
          <span class="min-w-0 break-words">{mixLabel(choice)} ({choice.shape})</span>
          {#if !choice.head}
            <span class="text-meta text-fg-3">nothing saved yet</span>
          {/if}
        </label>
      {/each}
    </fieldset>
  {/if}
  <div>
    <label class="flex items-center gap-2 text-body">
      <input
        type="checkbox"
        checked={ingest}
        disabled={!sendable}
        onchange={(e) => (wanted = e.currentTarget.checked)}
      />
      Send to OpenProcessor
    </label>
    {#if settings === null}
      <p class="mt-1 text-meta text-fg-3">
        The settings could not be read, so the film will not be sent.
      </p>
    {:else if settings && !connected}
      <p class="mt-1 text-meta text-fg-3">
        <a class="underline" href="/settings">Set up OpenProcessor in Settings</a> to send films there.
      </p>
    {:else if settings && !sendable}
      <p class="mt-1 text-meta text-fg-3">
        Sending also needs CUTROOM_OP_PROJECT and CUTROOM_OP_FILMS_DIR set on the server.
      </p>
    {/if}
  </div>
  <button
    type="button"
    class="btn btn-primary self-start"
    aria-disabled={active || !chosen.length || chosen.length > MAX_FILMS}
    onclick={start}
  >
    <Icon name="download" />
    {chosen.length > 1 ? `Export ${chosen.length} films` : 'Export film'}
  </button>
  {#if chosen.length > MAX_FILMS}
    <p class="text-meta text-danger-text" role="alert">Tick at most {MAX_FILMS} mixes.</p>
  {/if}
  {#if refused}
    <ErrorState message={refused} />
  {/if}
  {#each runs as { name, run } (name)}
    {#if several}
      <div class="flex flex-col gap-2" role="group" aria-label="Film of {mixLabel({ name })}">
        <h3 class="label mb-0">{mixLabel({ name })}</h3>
        <JobStatus {run} label="Film export progress: {mixLabel({ name })}" />
      </div>
    {:else}
      <JobStatus {run} label="Film export progress" />
    {/if}
  {/each}
</section>
