<!--
  The project's mixes: switch between them, or make a vertical, square or portrait one from the main cut. A new mix
  keeps the cut; reframe its clips in the inspector or ask the assistant to.
-->
<script lang="ts">
  import { onMount } from 'svelte';
  import Menu from '#lib/components/ui/Menu.svelte';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { engine, engineError } from '#lib/engine/client.js';
  import { engineEvents } from '#lib/engine/events.svelte.js';
  import { formatTime } from '#lib/format.js';
  import { createMix, MAIN_MIX, mixLabel, openMix, SHAPES, type Branch } from '#lib/mixes/mixes.js';
  import { toast } from '#lib/stores/toast.svelte.js';

  const session = editorSession();

  let branches = $state.raw<Branch[]>([]);
  let error = $state<string | null>(null);
  let busy = $state(false);
  let read = 0;

  const current = $derived(session.project?.branch ?? MAIN_MIX);
  // A project with no saved edit has no mixes listed yet, only the one on screen.
  const shown = $derived<Branch[]>(
    branches.length
      ? branches
      : session.project
        ? [{ name: current, head: null, settings: session.project.settings }]
        : []
  );

  async function load() {
    const mine = ++read;
    try {
      const result = await engine.branches(session.projectId, { duration: true });
      if (mine !== read) return;
      branches = result.branches;
      error = null;
    } catch (e) {
      if (mine === read) error = engineError(e);
    }
  }

  async function change(write: () => Promise<void>) {
    if (busy) return;
    busy = true;
    try {
      await write();
      // Places on the old mix's timeline mean nothing on this one.
      session.selectedClipIds = [];
      session.range = null;
    } catch (e) {
      toast.error(engineError(e));
    } finally {
      await Promise.all([session.refresh(), load()]);
      busy = false;
    }
  }

  const project = () => session.project!;

  onMount(() => {
    void load();
    return engineEvents.on((event) => {
      if (
        event.projectId === session.projectId &&
        (event.type === 'branches.updated' ||
          event.type === 'project.updated' ||
          event.type === 'project.subscribed')
      ) {
        void load();
      }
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
        {branch.settings?.aspect ?? ''}{branch.duration !== undefined
          ? ` ${formatTime(branch.duration)}`
          : ''}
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
