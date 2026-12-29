<!-- One open study: its videos, the run that studies them, the draft, and saving it as a style. -->
<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { apiGet } from '#lib/api/http.js';
  import type { AssistantView } from '#lib/api/generated/index.js';
  import DictateButton from '#lib/components/chat/DictateButton.svelte';
  import ModelPicker from '#lib/components/chat/ModelPicker.svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import Skeleton from '#lib/components/ui/Skeleton.svelte';
  import {
    agentChoices,
    isLocalAgent,
    nextChoice,
    runChoiceOf,
    type AgentChoice,
  } from '#lib/chat/agentChoices.js';
  import { defaultModel } from '#lib/chat/defaultModel.svelte.js';
  import { engine, engineError } from '#lib/engine/client.js';
  import {
    framesNotice,
    hasDraft,
    isWorking,
    readyVideos,
    studyState,
    videosChanged,
  } from '#lib/styles/styles.js';
  import { Study } from '#lib/styles/study.svelte.js';
  import StudyReview from './StudyReview.svelte';
  import type { AgentHost } from '@scarlet/shared';

  let { id, onchange, onsaved }: { id: string; onchange: () => void; onsaved: () => void } =
    $props();

  // The parent keys this component by the study, so the id never changes under it.
  const study = new Study(untrack(() => id));

  let hosts = $state.raw<AgentHost[]>([]);
  let hostsError = $state<string | null>(null);
  let chosen = $state.raw<AgentChoice | undefined>(undefined);
  let effort = $state<string | undefined>(undefined);
  let prompt = $state('');
  let promptBox = $state<HTMLTextAreaElement>();
  let link = $state('');
  let reply = $state('');
  let typedName = $state<string | null>(null);

  const session = $derived(study.session);
  const task = $derived(study.task);
  const working = $derived(isWorking(task));
  const choices = $derived(agentChoices(hosts));
  const selected = $derived(
    choices.find((c) => c.key === chosen?.key) ?? nextChoice(choices, undefined).choice
  );
  const ready = $derived(session ? readyVideos(session) : []);
  const preparing = $derived(!!session?.videos.some((v) => v.status === 'preparing'));
  const name = $derived(typedName ?? session?.name ?? '');
  const draft = $derived(session?.styleDraft);
  const skill = $derived(session?.skillDraft);
  const drafted = $derived(!!session && hasDraft(session));

  // Ask again while the engine is preparing videos or studying them.
  $effect(() => {
    void study.reads;
    if (!preparing && !working) return;
    const timer = setTimeout(() => void study.load(), 1500);
    return () => clearTimeout(timer);
  });

  async function changed(action: Promise<unknown>) {
    await action;
    onchange();
  }

  function addFiles(input: HTMLInputElement) {
    const files = [...(input.files ?? [])];
    input.value = '';
    if (files.length) void changed(study.upload(files));
  }

  async function addLink(event: SubmitEvent) {
    event.preventDefault();
    if (await study.addLinks(link)) link = '';
    onchange();
  }

  function start() {
    if (!selected) return;
    const run = runChoiceOf(selected, effort);
    void changed(
      study.run(
        run,
        prompt.trim(),
        ready.map((v) => v.id)
      )
    );
  }

  async function answer(event: SubmitEvent) {
    event.preventDefault();
    if (!task || !reply.trim()) return;
    if (!(await study.answer(task.id, reply.trim()))) reply = '';
  }

  async function save() {
    if (await study.save(name)) {
      typedName = null;
      onsaved();
    }
  }

  onMount(() => {
    void study.load();
    void defaultModel.load(() => apiGet<AssistantView>('/assistant'));
    engine
      .hosts()
      .then((r) => (hosts = r.hosts))
      .catch((e: unknown) => (hostsError = engineError(e)));
  });
</script>

<div class="mt-3 flex flex-col gap-3 rounded-card border border-line p-3">
  {#if study.error}<p class="text-meta text-danger-text" role="alert">{study.error}</p>{/if}
  {#if study.readError}
    <ErrorState message={study.readError} onretry={() => void study.load()} />
  {/if}
  {#if !session}
    {#if !study.readError}<Skeleton />{/if}
  {:else}
    {const state = $derived(studyState(session, task))}
    <p class="flex items-center gap-2" role="status">
      <span class="chip {state.tone}">{state.label}</span>
      {#if study.busy}<span class="text-meta text-fg-3">{study.busy}</span>{/if}
    </p>

    {#if session.videos.length}
      <ul class="flex flex-col gap-1" aria-label="Reference videos">
        {#each session.videos as video (video.id)}
          <li class="flex flex-wrap items-center gap-2">
            {#if video.posterUpdatedAt}
              <img
                class="h-12 w-20 rounded-control object-cover"
                src={engine.learnVideoPosterUrl(session.id, video.id, video.posterUpdatedAt)}
                alt=""
                loading="lazy"
              />
            {/if}
            <span class="min-w-0 flex-1 truncate text-body">{video.name}</span>
            {#if video.status === 'failed'}
              <span class="chip chip-danger">Failed</span>
            {:else if video.status === 'preparing'}
              <span class="chip chip-accent">Preparing</span>
            {/if}
            <button
              type="button"
              class="btn-sm btn-ghost btn-icon"
              aria-label="Remove {video.name}"
              disabled={working || !!study.busy}
              onclick={() => void changed(study.removeVideo(video.id))}
            >
              <Icon name="x" size={14} />
            </button>
            {#if video.status === 'failed'}
              <p class="w-full text-meta break-words text-danger-text">
                {video.error ?? 'This video could not be prepared.'} Remove it and add it again.
              </p>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}

    {#if !working}
      <div class="flex flex-wrap items-center gap-2">
        <label class="btn">
          <Icon name="upload" /> Add videos
          <input
            type="file"
            class="sr-only"
            accept="video/*"
            multiple
            disabled={!!study.busy}
            onchange={(e) => addFiles(e.currentTarget)}
          />
        </label>
        <form class="flex min-w-0 flex-1 gap-2" onsubmit={addLink}>
          <input
            class="input min-w-0 flex-1"
            aria-label="Video link"
            placeholder="Or paste a video link"
            bind:value={link}
          />
          <button type="submit" class="btn" disabled={!link.trim() || !!study.busy}>Add</button>
        </form>
      </div>

      <label class="flex flex-col gap-1">
        <span class="label">What to pay attention to (optional)</span>
        <textarea bind:this={promptBox} class="input" rows="2" bind:value={prompt}></textarea>
      </label>
      <div class="flex flex-wrap gap-1"><DictateButton box={promptBox} /></div>
      {#if hostsError}<p class="text-meta text-danger-text" role="alert">{hostsError}</p>{/if}
      <ModelPicker
        {choices}
        {selected}
        {effort}
        onchange={(choice, next) => {
          chosen = choice;
          effort = next;
        }}
      />
      {#if videosChanged(session)}
        <p class="text-body">
          The videos changed since this draft was made. Study again before you save.
        </p>
      {/if}
      <p class="text-meta text-warn-text">
        {framesNotice(selected?.label, !!selected && isLocalAgent(selected.agent))}
      </p>
      <div>
        <button
          type="button"
          class="btn btn-primary"
          disabled={!selected || !ready.length || preparing || !!study.busy}
          onclick={start}
        >
          {drafted ? 'Study again' : 'Study these videos'}
        </button>
      </div>
    {/if}

    {#if task?.state === 'waiting_for_user'}
      <form class="flex flex-col gap-2" onsubmit={answer}>
        <p class="text-body">{task.question}</p>
        <input class="input" aria-label="Your answer" bind:value={reply} />
        <div>
          <button type="submit" class="btn btn-primary" disabled={!reply.trim() || !!study.busy}>
            Answer
          </button>
        </div>
      </form>
    {/if}
    {#if working && task}
      <div>
        <button
          type="button"
          class="btn"
          disabled={!!study.busy}
          onclick={() => void changed(study.cancel(task.id))}
        >
          Stop
        </button>
      </div>
    {/if}
    {#if task?.state === 'failed'}
      <p class="text-meta text-danger-text" role="alert">{task.error ?? 'The study failed.'}</p>
    {:else if task?.state === 'done' && task.summary}
      <p class="text-body text-fg-2">{task.summary}</p>
    {/if}

    <StudyReview {session} />

    {#if drafted}
      <section class="flex flex-col gap-2" aria-label="Draft">
        <h3 class="text-control font-semibold">Draft</h3>
        {#if draft?.preview}
          <img
            class="max-w-md rounded-card border border-line"
            src={engine.learnPreviewUrl(session.id, draft.preview.updatedAt)}
            alt="Preview of the learnt style"
          />
        {/if}
        {#if draft?.description}<p class="text-body">{draft.description}</p>{/if}
        {#if draft?.instructions}
          <p class="text-meta whitespace-pre-wrap text-fg-2">{draft.instructions}</p>
        {/if}
        {#if skill?.instructions}
          <details>
            <summary class="text-meta">How it cuts (skill)</summary>
            <p class="text-meta whitespace-pre-wrap text-fg-2">{skill.instructions}</p>
          </details>
        {/if}
        <div class="flex flex-wrap items-end gap-2">
          <label class="flex flex-col gap-1">
            <span class="label">Style name</span>
            <input
              class="input"
              value={name}
              oninput={(e) => (typedName = e.currentTarget.value)}
            />
          </label>
          <button
            type="button"
            class="btn btn-primary"
            disabled={working || videosChanged(session) || !name.trim() || !!study.busy}
            onclick={save}
          >
            {session.savedAt ? 'Update the style' : 'Save as a style'}
          </button>
        </div>
      </section>
    {/if}
  {/if}
</div>
