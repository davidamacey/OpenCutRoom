<!--
  The project's mixes: switch between them, or make a vertical, square or portrait one from the main cut. A new mix
  keeps the cut; reframe its clips in the inspector or ask the assistant to.
-->
<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import Menu from '#lib/components/ui/Menu.svelte';
  import { timelineDuration } from '@scarlet/timeline';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { timelineController } from '#lib/editor/shared.js';
  import { engine, engineError } from '#lib/engine/client.js';
  import { engineEvents } from '#lib/engine/events.svelte.js';
  import { formatTime } from '#lib/format.js';
  import {
    createMix,
    MAIN_MIX,
    mergeMixes,
    mixLabel,
    openMix,
    SHAPES,
    type Branch,
    type Mix,
  } from '#lib/mixes/mixes.js';
  import { toast } from '#lib/stores/toast.svelte.js';

  const session = editorSession();
  const controller = timelineController();

  let branches = $state.raw<Mix[]>([]);
  let error = $state<string | null>(null);
  let busy = $state(false);
  let read = 0;
  let reading = false;

  const current = $derived(session.project?.branch ?? MAIN_MIX);
  // A project with no saved edit has no mixes listed yet, only the one on screen.
  const shown = $derived<Mix[]>(
    branches.length
      ? branches
      : session.project
        ? [{ name: current, head: null, settings: session.project.settings }]
        : []
  );
  /** The open mix's length is the timeline's on screen; the engine works out the others'. */
  function lengthOf(mix: Mix): string {
    const length =
      mix.name === current && session.timeline ? timelineDuration(session.timeline) : mix.duration;
    return typeof length === 'number' ? ` ${formatTime(length)}` : '';
  }
  const unread = $derived(
    branches.some((b) => b.name !== current && b.head && b.duration === undefined)
  );

  async function load() {
    const mine = ++read;
    reading = true;
    try {
      const result = await engine.branches(session.projectId, { duration: true });
      if (mine !== read) return;
      branches = result.branches.map((b) => ({ ...b, duration: b.duration ?? null }));
      error = null;
    } catch (e) {
      if (mine === read) error = engineError(e);
    } finally {
      if (mine === read) reading = false;
    }
  }

  /** Open another mix, after the edits made on this one. The queue says why it failed and reads the workspace again. */
  async function change(write: () => Promise<void>) {
    if (busy) return;
    busy = true;
    if (await controller.inTurn(write)) {
      // Places on the old mix's timeline mean nothing on this one.
      session.selectedClipIds = [];
      session.range = null;
    }
    await load();
    busy = false;
  }

  const project = () => session.project!;

  // Another mix was edited, or the one edited here is no longer the open one.
  $effect(() => {
    if (unread && !busy) untrack(() => void load());
  });

  onMount(() => {
    void load();
    return engineEvents.on((event) => {
      if (event.projectId !== session.projectId) return;
      // Every save announces the mixes with their heads, which a read under way may be too old for.
      if (event.type === 'branches.updated' && !reading)
        branches = mergeMixes(branches, event.branches as Branch[]);
      else if (event.type === 'branches.updated' || event.type === 'project.subscribed')
        void load();
    });
  });
</script>

<nav aria-label="Mixes" aria-busy={busy} class="flex flex-wrap items-center gap-2">
  {#each shown as branch (branch.name)}
    <button
      type="button"
      class="btn-sm"
      aria-pressed={branch.name === current}
      disabled={busy}
      onclick={() =>
        branch.name !== current && void change(() => openMix(engine, project(), branch.name))}
    >
      {mixLabel(branch)}
      <span class="text-caption text-fg-3 tabular-nums">
        {branch.settings?.aspect ?? ''}{lengthOf(branch)}
      </span>
    </button>
  {/each}
  <Menu
    label="New mix"
    icon="plus"
    triggerClass="btn-sm"
    disabled={busy || !session.project}
    items={SHAPES.map((shape) => ({
      id: shape,
      label: `${shape} mix`,
      hint: 'Made from the main cut',
      onselect: () =>
        void change(async () => {
          const name = await createMix(engine, project(), branches, shape);
          toast.success(`Made the ${name} mix from the main cut and opened it.`);
        }),
    }))}
  />
  {#if error}<span class="text-meta text-danger-text" role="alert">{error}</span>{/if}
</nav>
