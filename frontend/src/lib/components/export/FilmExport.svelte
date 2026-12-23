<script lang="ts">
  import { onDestroy } from 'svelte';
  import type { SettingsView } from '#lib/api/generated/index.js';
  import { apiGet } from '#lib/api/http.js';
  import Icon from '#lib/components/ui/Icon.svelte';
  import Segmented from '#lib/components/ui/Segmented.svelte';
  import { startFilm, type Quality } from './api.js';
  import JobStatus from './JobStatus.svelte';
  import { JobFollower } from '#lib/api/jobFollower.svelte.js';

  let { projectId, version }: { projectId: string; version: string } = $props();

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
  const run = new JobFollower();
  onDestroy(() => run.stop());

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
    aria-disabled={run.active}
    onclick={() =>
      run.start(async () => {
        await loaded;
        return startFilm(projectId, { version, quality, ingest });
      })}
  >
    <Icon name="download" /> Export film
  </button>
  <JobStatus {run} label="Film export progress" />
</section>
