<!--
  "Draft it in the library": the sentence is sent to OpenProcessor, which makes a memory of it. Shown only with the
  write key. One press is one request.
-->
<script lang="ts">
  import { onMount } from 'svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import { cancelJob, type Job } from '#lib/api/jobs.js';
  import { engineError } from '#lib/engine/client.js';
  import { plural } from '#lib/format.js';
  import { draftMemory, followJob, type MemoryDraft } from '#lib/suite/make.js';

  let {
    library,
    url,
    words,
    seconds,
  }: {
    library: { id: string; name: string };
    url: string;
    words: string;
    seconds: number | null;
  } = $props();

  let sending = $state(false);
  let jobId = $state<string | null>(null);
  let made = $state.raw<MemoryDraft | null>(null);
  let failure = $state<string | null>(null);
  /** The same words asked again go under the same id, so the library makes one memory of them. */
  let last = { asked: '', id: '' };
  const left = new AbortController();

  function requestId(): string {
    const asked = JSON.stringify([library.id, words, seconds]);
    if (asked !== last.asked) {
      // `crypto.randomUUID` needs HTTPS, which a home server may not have.
      const bytes = crypto.getRandomValues(new Uint8Array(16));
      last = { asked, id: Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('') };
    }
    return last.id;
  }

  async function send() {
    if (sending || !words) return;
    sending = true;
    made = null;
    failure = null;
    try {
      const { id } = await draftMemory(library.id, words, seconds, requestId());
      jobId = id;
      const job: Job | null = await followJob(id, left.signal);
      if (left.signal.aborted) return;
      if (!job) {
        failure = 'The server no longer knows that job.';
        return;
      }
      const draft = job.result as MemoryDraft | null;
      if (job.state === 'succeeded') made = draft;
      else failure = [job.error, draft?.note].filter(Boolean).join(' ') || 'Cancelled.';
    } catch (e) {
      failure = engineError(e);
    } finally {
      sending = false;
      jobId = null;
    }
  }

  onMount(() => () => left.abort());
</script>

<div class="flex flex-col gap-2 border-t border-line pt-3">
  <p class="text-meta text-fg-3">
    Sends your sentence, and nothing else, to the library {library.name} at {url}, which makes a
    memory of it.
  </p>
  <div class="flex flex-wrap items-center gap-2">
    <button type="button" class="btn" disabled={sending || !words} onclick={send}>
      Draft it in the library
    </button>
    {#if jobId}
      <span class="text-meta text-fg-2" role="status">The library is making the memory</span>
      <button type="button" class="btn-sm btn-ghost" onclick={() => jobId && cancelJob(jobId)}>
        Stop waiting
      </button>
    {/if}
  </div>
  {#if made}
    <p class="text-body" role="status">
      The library made the memory “{made.title}” with {plural(made.photos ?? 0, 'picture')}. Find it
      under From album, Memories.
    </p>
  {/if}
  {#if failure}<ErrorState message={failure} />{/if}
</div>
