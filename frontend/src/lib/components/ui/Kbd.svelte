<!-- A key hint, from Cropwright. Decorative for assistive technology: the button keeps its name. -->
<script lang="ts">
  import { formatKey } from '#lib/keys.js';

  let { combo }: { combo: string } = $props();
</script>

<kbd aria-hidden="true">{formatKey(combo)}</kbd>
