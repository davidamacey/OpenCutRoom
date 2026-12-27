<!--
  "Send to the library": footage of this project goes to OpenProcessor, which keeps and analyses it. Shown only with
  the write key. Nothing is ticked for the editor, and one press is one request.
-->
<script lang="ts">
  import { onMount } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import Modal from '#lib/components/Modal.svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { cancelJob, type Job } from '#lib/api/jobs.js';
  import { engineError } from '#lib/engine/client.js';
  import { plural } from '#lib/format.js';
  import { suite } from '#lib/suite/api.js';
  import {
    followJob,
    librarySettings,
    sendToLibrary,
    type SendReport,
    type SendState,
  } from '#lib/suite/make.js';
  import type { Library } from '#lib/suite/types.js';

  let { projectId, media }: { projectId: string; media: readonly { id: string; name: string }[] } =
    $props();

  const SAID: [SendState, string][] = [
    ['analysed', 'analysed'],
    ['in_library', 'in the library'],
    ['waiting', 'waiting'],
    ['refused', 'not sent'],
    ['failed', 'failed'],
  ];

  let url = $state('');
  let open = $state(false);
  let libraries = $state.raw<Library[]>([]);
  let libraryId = $state('');
  const ticked = new SvelteSet<string>();
  let sending = $state(false);
  let job = $state.raw<Job | null>(null);
  let jobId = $state<string | null>(null);
  let failure = $state<string | null>(null);
  let closed = new AbortController();

  const library = $derived(libraries.find((l) => l.id === libraryId));
  const report = $derived(job?.result as SendReport | null | undefined);
  const summary = $derived(
    SAID.map(([state, words]) => {
      const n = report?.items.filter((i) => i.state === state).length;
      return n ? `${n} ${words}` : '';
    })
      .filter(Boolean)
      .join(', ')
  );
  const problems = $derived(report?.items.filter((i) => i.note) ?? []);
  const nameOf = (id: string) => media.find((m) => m.id === id)?.name ?? id;

  async function show() {
    open = true;
    closed = new AbortController();
    failure = null;
    try {
      libraries = (await suite.libraries()).items;
      libraryId ||= libraries[0]?.id ?? '';
    } catch (e) {
      failure = engineError(e);
    }
  }

  function close() {
    closed.abort();
    open = false;
    sending = false;
    job = null;
    jobId = null;
    ticked.clear();
  }

  function toggle(id: string) {
    if (!ticked.delete(id)) ticked.add(id);
  }

  async function send() {
    if (sending || !library || !ticked.size) return;
    sending = true;
    job = null;
    failure = null;
    const { signal } = closed;
    try {
      const ids = media.filter((m) => ticked.has(m.id)).map((m) => m.id);
      const { id } = await sendToLibrary(projectId, library.id, ids);
      if (signal.aborted) return;
      jobId = id;
      const ended = await followJob(id, signal, (now) => (job = now));
      if (signal.aborted) return;
      if (!ended) {
        failure = 'The server no longer knows that job.';
        return;
      }
      job = ended;
      if (ended.state === 'failed') failure = ended.error ?? 'It did not work.';
    } catch (e) {
      failure = engineError(e);
    } finally {
      if (!signal.aborted) {
        sending = false;
        jobId = null;
      }
    }
  }

  onMount(() => {
    // Where the settings cannot be read there is no offer to make.
    librarySettings().then(
      (set) => (url = set.write ? set.url : ''),
      () => undefined
    );
    return () => closed.abort();
  });
</script>

{#if url && media.length}
  <button type="button" class="btn-sm btn-ghost self-start" onclick={show}>
    <Icon name="upload" size={14} /> Send to the library
  </button>
{/if}

{#if open}
  <Modal title="Send to the library" onclose={close}>
    <div class="flex flex-col gap-3">
      {#if libraries.length > 1}
        <label class="block">
          <span class="label">Library</span>
          <select class="select" bind:value={libraryId} disabled={sending}>
            {#each libraries as option (option.id)}
              <option value={option.id}>{option.name}</option>
            {/each}
          </select>
        </label>
      {/if}
      {#if library}
        <p class="text-meta text-fg-2">
          The files you tick are sent to the library {library.name} at {url}. It keeps them and
          analyses them: faces, places, objects and what is said.
        </p>
        <button
          type="button"
          class="btn-sm self-start"
          disabled={sending}
          onclick={() => media.forEach((m) => ticked.add(m.id))}
        >
          Select all
        </button>
        <ul class="max-h-60 overflow-y-auto" aria-label="Project files">
          {#each media as file (file.id)}
            <li>
              <label class="flex min-h-9 items-center gap-2 text-body">
                <input
                  type="checkbox"
                  checked={ticked.has(file.id)}
                  disabled={sending}
                  onchange={() => toggle(file.id)}
                />
                <span class="min-w-0 truncate">{file.name}</span>
              </label>
            </li>
          {/each}
        </ul>
      {/if}
      {#if sending && job}
        <progress class="progress" value={job.progress} max="1" aria-label="Sending">
          {Math.round(job.progress * 100)}%
        </progress>
      {/if}
      {#if summary}<p class="text-body" role="status">{summary}</p>{/if}
      {#each problems as item (item.media_id)}
        <p class="text-meta text-fg-2 break-words">{nameOf(item.media_id)}: {item.note}</p>
      {/each}
      {#if report?.note && !sending}<p class="text-meta text-fg-3">{report.note}</p>{/if}
      {#if failure}<ErrorState message={failure} />{/if}
      <div class="flex justify-end gap-2">
        {#if jobId}
          <button type="button" class="btn" onclick={() => jobId && cancelJob(jobId)}>
            Cancel sending
          </button>
        {/if}
        <button
          type="button"
          class="btn btn-primary"
          disabled={sending || !library || !ticked.size}
          onclick={send}
        >
          Send {plural(ticked.size, 'file')}
        </button>
      </div>
    </div>
  </Modal>
{/if}
