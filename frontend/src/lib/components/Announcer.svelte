<!--
  A live region has to exist before its text changes. A modal dialog makes the rest of the page
  inert, so each dialog carries its own, which starts empty: an earlier message is not about it.
-->
<script lang="ts">
  import { untrack } from 'svelte';
  import { announcer } from '#lib/announce.svelte.js';

  const before = untrack(() => announcer.said);
</script>

<p class="sr-only" role="status">{announcer.said > before ? announcer.text : ''}</p>
