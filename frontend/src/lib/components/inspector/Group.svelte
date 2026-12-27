<!-- A titled part of a section that folds away. -->
<script lang="ts">
  import { untrack, type Snippet } from 'svelte';

  let {
    title,
    open = false,
    children,
  }: { title: string; open?: boolean; children: Snippet } = $props();

  // Its own state: an unbound `open` is written again when the title changes, which folds the group up.
  let shown = $state(untrack(() => open));
</script>

<details class="surface" bind:open={shown}>
  <summary
    class="flex min-h-11 cursor-pointer items-center px-3 text-control font-medium md:min-h-9"
  >
    {title}
  </summary>
  <div class="flex flex-col gap-3 border-t p-3">{@render children()}</div>
</details>
