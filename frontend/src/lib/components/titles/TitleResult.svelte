<!-- What a drawing said: its preview, a font that is not installed, and what the engine found wrong with it. -->
<script lang="ts">
  import type { Drawn } from '#lib/titles/render.js';

  let { drawn, onfont }: { drawn: Drawn; onfont?: (family: string) => void } = $props();

  const picture = $derived(drawn.checks.find((c) => c.jpeg)?.jpeg);
  const missing = $derived(drawn.missingFonts.map((f) => `"${f.family}"`).join(', '));
</script>

{#if missing}
  <div role="alert" class="flex flex-col gap-2 text-meta text-warn-text">
    <p>
      Not installed here: {missing}. Nothing was added. Installed fonts:
      {(drawn.installedFonts ?? []).join(', ') || 'none of the common ones'}.
    </p>
    {#if onfont}
      <div class="flex flex-wrap gap-1">
        {#each drawn.installedFonts ?? [] as family (family)}
          <button type="button" class="btn-sm" onclick={() => onfont(family)}>Use {family}</button>
        {/each}
      </div>
    {/if}
  </div>
{/if}
{#if picture}
  <img
    src="data:image/jpeg;base64,{picture}"
    alt="Title preview"
    class="w-full rounded-control border border-line bg-black"
  />
{/if}
{#if drawn.problems.length}
  <ul class="list-disc pl-4 text-meta text-fg-2">
    {#each drawn.problems as problem, i (i)}
      <li>{problem}</li>
    {/each}
  </ul>
{/if}
