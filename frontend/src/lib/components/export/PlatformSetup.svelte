<!--
  One click that opens a mix of a platform's shape and gives it the size and loudness that go with it, from the table
  in platforms.ts. The exports below then make files of that mix.
-->
<script lang="ts">
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { engine, engineError } from '#lib/engine/client.js';
  import { mixLabel } from '#lib/mixes/mixes.js';
  import { toast } from '#lib/stores/toast.svelte.js';
  import { PLATFORMS, platformOf, setUpFor } from './platforms.js';

  let {
    projectId,
    onchange,
  }: {
    projectId: string;
    /** The open mix may be another now, or set differently. */
    onchange: () => void;
  } = $props();

  let chosen = $state(PLATFORMS[0]!.id);
  const platform = $derived(platformOf(chosen));
  let working = $state(false);
  let failed = $state<string | null>(null);

  async function setUp() {
    if (working) return;
    working = true;
    failed = null;
    try {
      const mix = await setUpFor(engine, projectId, platform);
      toast.success(`The ${mixLabel({ name: mix })} mix is set up for ${platform.label}.`);
      onchange();
    } catch (e) {
      failed = engineError(e);
    } finally {
      working = false;
    }
  }
</script>

<section class="surface flex flex-col gap-3 p-4" aria-labelledby="platform-title">
  <h2 id="platform-title" class="text-title font-semibold">For a platform</h2>
  <label>
    <span class="label">Platform</span>
    <select class="select" bind:value={chosen}>
      {#each PLATFORMS as { id, label } (id)}
        <option value={id}>{label}</option>
      {/each}
    </select>
  </label>
  <p class="text-meta text-fg-2">
    {platform.shape}, {platform.width}x{platform.height}, {platform.lufs} LUFS.
    <a class="underline" href={platform.source} target="_blank" rel="noopener noreferrer">
      {platform.label}'s own page
    </a>
  </p>
  <p class="text-meta text-fg-3">
    Opens a mix of that shape, made from the main cut if there is none, and sets its size and
    loudness.
  </p>
  <button type="button" class="btn self-start" aria-disabled={working} onclick={setUp}>
    <Icon name="sliders-horizontal" /> Set up the {platform.label} mix
  </button>
  {#if failed}
    <ErrorState message={failed} />
  {/if}
</section>
