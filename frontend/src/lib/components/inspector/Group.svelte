<!-- A titled part of a section that folds away. -->
<script lang="ts">
  import type { Snippet } from 'svelte';

  let {
    title,
    open = false,
    children,
  }: { title: string; open?: boolean; children: Snippet } = $props();
</script>

<details class="surface" {open}>
  <summary
    class="flex min-h-11 cursor-pointer items-center px-3 text-control font-medium md:min-h-9"
  >
    {title}
  </summary>
  <div class="flex flex-col gap-3 border-t p-3">{@render children()}</div>
</details>
