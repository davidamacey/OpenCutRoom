<!-- What the last study learned: its rules, what shows each, and its note. A model wrote the words. -->
<script lang="ts">
  import type { LearnSession } from '@scarlet/shared';
  import { learnedRules } from '#lib/styles/styles.js';

  let { session }: { session: LearnSession } = $props();

  const rules = $derived(learnedRules(session));
  const note = $derived(session.review?.note);
</script>

{#if rules.length || note}
  <section class="flex flex-col gap-2" aria-label="What was learned">
    <h3 class="text-control font-semibold">What was learned</h3>
    {#if rules.length}
      <ul class="flex list-disc flex-col gap-1 pl-5">
        {#each rules as { rule, support }, index (index)}
          <li class="text-body">
            {rule}
            {#if support}<span class="text-meta text-fg-3">{support}</span>{/if}
          </li>
        {/each}
      </ul>
    {/if}
    {#if note}<p class="text-meta text-fg-2">{note}</p>{/if}
  </section>
{/if}
