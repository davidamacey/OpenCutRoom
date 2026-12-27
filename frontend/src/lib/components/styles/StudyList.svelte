<!-- The studies: newest first, a new one, open one, delete one. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import type { LearnSession } from '@scarlet/shared';
  import ConfirmDialog from '#lib/components/ConfirmDialog.svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import Skeleton from '#lib/components/ui/Skeleton.svelte';
  import { engine, engineError } from '#lib/engine/client.js';
  import { studyState } from '#lib/styles/styles.js';
  import { toast } from '#lib/stores/toast.svelte.js';
  import StudyPanel from './StudyPanel.svelte';

  /** `onsaved`: a study wrote a style, so the styles are read again. */
  let { onsaved }: { onsaved: () => void } = $props();

  let sessions = $state.raw<LearnSession[] | null>(null);
  let error = $state<string | null>(null);
  let open = $state<string | null>(null);
  let creating = $state(false);
  let deleting = $state.raw<LearnSession | null>(null);

  const title = (s: LearnSession) => s.name || 'Untitled study';

  async function load() {
    try {
      const { learnSessions } = await engine.learnSessions();
      sessions = learnSessions.toSorted((a, b) => b.updatedAt.localeCompare(a.updatedAt));
      error = null;
    } catch (e) {
      error = engineError(e);
    }
  }

  async function create() {
    creating = true;
    try {
      const { learnSession } = await engine.createLearnSession();
      await load();
      open = learnSession.id;
    } catch (e) {
      toast.error(engineError(e));
    } finally {
      creating = false;
    }
  }

  async function remove(session: LearnSession) {
    deleting = null;
    try {
      await engine.deleteLearnSession(session.id);
      if (open === session.id) open = null;
    } catch (e) {
      toast.error(engineError(e));
    }
    await load();
  }

  onMount(load);
</script>

<section class="mb-8" aria-labelledby="studies-heading">
  <div class="mb-3 flex flex-wrap items-center gap-2">
    <h2 id="studies-heading" class="flex-1 text-title font-semibold">Studies</h2>
    <button type="button" class="btn btn-primary" disabled={creating} onclick={create}>
      <Icon name="plus" /> New study
    </button>
  </div>

  {#if error}<ErrorState message={error} onretry={load} />{/if}
  {#if sessions === null}
    {#if !error}<Skeleton />{/if}
  {:else if !sessions.length}
    <p class="text-body text-fg-2">
      No studies yet. Start one and add videos whose look and pacing you like.
    </p>
  {:else}
    <ul class="flex flex-col gap-1">
      {#each sessions as session (session.id)}
        {const state = $derived(studyState(session))}
        <li class="flex items-center gap-2 rounded-card border border-line p-2">
          <button
            type="button"
            class="flex min-w-0 flex-1 flex-wrap items-center gap-2 text-left"
            aria-expanded={open === session.id}
            onclick={() => (open = open === session.id ? null : session.id)}
          >
            <span class="truncate text-body font-medium">{title(session)}</span>
            <span class="chip {state.tone}">{state.label}</span>
            <span class="text-meta text-fg-3">
              {session.videos.length}
              {session.videos.length === 1 ? 'video' : 'videos'}
            </span>
          </button>
          <button
            type="button"
            class="btn-sm btn-ghost btn-icon"
            aria-label="Delete {title(session)}"
            onclick={() => (deleting = session)}
          >
            <Icon name="trash-2" size={14} />
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  {#if open}
    {#key open}
      <StudyPanel
        id={open}
        onchange={() => void load()}
        onsaved={() => {
          void load();
          onsaved();
        }}
      />
    {/key}
  {/if}
</section>

{#if deleting}
  <ConfirmDialog
    title="Delete study"
    message="Its reference videos and draft are removed. A style or skill already saved from it stays."
    items={[title(deleting)]}
    onconfirm={() => deleting && remove(deleting)}
    oncancel={() => (deleting = null)}
  />
{/if}
