<!--
  An approved run, step by step: the project, its footage, the song and the request to the assistant. Each shows,
  can be cancelled, and is picked up again after a reload. A step that cannot go on waits for the editor.
-->
<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import FilePicker from '#lib/components/ui/FilePicker.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import type { Job } from '#lib/api/jobs.js';
  import { engine, engineError } from '#lib/engine/client.js';
  import {
    followJob,
    needsSong,
    reelModel,
    runMake,
    saveRun,
    type MakeRun,
    type StepId,
  } from '#lib/suite/make.js';

  let {
    run,
    files,
    onclose,
    onproject,
  }: {
    run: MakeRun;
    /** The files chosen before the approval, by name. */
    files: ReadonlyMap<string, File>;
    onclose: () => void;
    onproject?: () => void;
  } = $props();

  let now = $state.raw(untrack(() => run));
  let running = $state(false);
  let copy = $state.raw<Job | null>(null);
  let withdrawn = $state(false);
  let failure = $state<string | null>(null);
  let cancel = new AbortController();
  const left = new AbortController();
  const chosen = untrack(() => new Map(files));

  const steps = $derived.by(() => {
    const copying = now.source.kind === 'library' ? 'Copy the picks' : 'Add the files';
    const list: [StepId, string, boolean][] = [
      ['project', 'Create the project', Boolean(now.projectId)],
      ['footage', copying, now.footageDone],
    ];
    if (needsSong(now) || now.musicMedia) {
      list.push(['music', 'Add the music', Boolean(now.musicMedia)]);
    }
    list.push(['reel', 'Start the video', Boolean(now.taskId)]);
    const next = list.find(([, , done]) => !done)?.[0];
    return list.map(([id, label, done]) => {
      let state = 'Waiting';
      if (done) state = 'Done';
      else if (now.problem?.step === id) state = 'Stopped';
      else if (running && next === id) state = 'Working';
      return { id, label, state };
    });
  });
  const stopped = $derived(running ? null : now.problem);

  async function go(changes: Partial<MakeRun> = {}) {
    if (running) return;
    running = true;
    failure = null;
    cancel = new AbortController();
    const had = now.projectId;
    now = await runMake(
      { ...now, ...changes },
      {
        files: chosen,
        update: (next) => {
          saveRun(next);
          now = next;
          if (!had && next.projectId) onproject?.();
        },
        cancel: cancel.signal,
        left: left.signal,
        model: reelModel,
        follow: (id, gone) => followJob(id, gone, (job) => (copy = job)),
      }
    );
    copy = null;
    running = false;
  }

  function again(more: File[]) {
    for (const file of more) chosen.set(file.name, file);
    void go();
  }

  async function withdraw() {
    failure = null;
    try {
      await engine.cancelTask(now.taskId!);
      withdrawn = true;
    } catch (e) {
      failure = engineError(e);
    }
  }

  onMount(() => {
    if (!now.problem && !now.taskId) void go();
    return () => left.abort();
  });
</script>

<p class="text-body break-words">{now.brief.words}</p>
<ol class="flex flex-col gap-1" aria-label="Progress">
  {#each steps as { id, label, state } (id)}
    <li class="flex items-center gap-2 text-meta">
      {#if state === 'Working'}
        <Icon name="loader-circle" size={14} class="animate-spin" />
      {:else if state === 'Done'}
        <Icon name="check" size={14} />
      {:else if state === 'Stopped'}
        <Icon name="triangle-alert" size={14} />
      {:else}
        <span class="w-3.5"></span>
      {/if}
      <span>{label}</span>
      <span class="chip">{state}</span>
    </li>
  {/each}
</ol>
{#if copy && copy.state === 'running'}
  <progress class="progress" value={copy.progress} max="1" aria-label="Copying">
    {Math.round(copy.progress * 100)}%
  </progress>
  {#if copy.message}<p class="text-meta text-fg-3">{copy.message}</p>{/if}
{/if}

{#if stopped}
  <ErrorState message={stopped.message} />
  {#if stopped.missing.length}
    <ul class="text-meta text-fg-2" aria-label="Missing">
      {#each stopped.missing as line, i (i)}
        <li class="break-words">{line}</li>
      {/each}
    </ul>
  {/if}
  {#if stopped.step === 'footage' && now.source.kind === 'files'}
    <FilePicker
      label="The missing files"
      buttonLabel="Choose files again"
      accept="video/*,image/*,audio/*"
      multiple
      onchange={again}
    />
  {/if}
{:else if now.taskId}
  <p class="text-body" role="status">
    {withdrawn
      ? 'The request was cancelled. The project and its footage are kept.'
      : 'The assistant has the request. Open the project to follow it and review the cut.'}
  </p>
{/if}
{#if failure}<ErrorState message={failure} />{/if}

<div class="flex flex-wrap items-center gap-2">
  {#if now.projectId}
    <a class="btn {now.taskId ? 'btn-primary' : ''}" href="/p/{encodeURIComponent(now.projectId)}">
      Open the project
    </a>
  {/if}
  {#if running}
    <button type="button" class="btn" onclick={() => cancel.abort()}>Cancel</button>
  {:else if stopped}
    <button type="button" class="btn btn-primary" onclick={() => go()}>Try again</button>
    {#if stopped.step === 'footage' && Object.keys(now.arrived).length}
      <button type="button" class="btn" onclick={() => go({ footageDone: true })}>
        Continue with what arrived
      </button>
    {/if}
    {#if stopped.step === 'music'}
      <button
        type="button"
        class="btn"
        onclick={() => go({ brief: { ...now.brief, music: 'auto' } })}
      >
        Let the assistant choose the music
      </button>
    {/if}
    <button type="button" class="btn btn-ghost" onclick={onclose}>Start over</button>
  {:else if now.taskId}
    {#if !withdrawn}
      <button type="button" class="btn" onclick={withdraw}>Cancel the request</button>
    {/if}
    <button type="button" class="btn btn-ghost" onclick={onclose}>Start another</button>
  {/if}
</div>
