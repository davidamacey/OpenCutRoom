<!-- Before sign-in: the licence and where the source is, which anyone the app serves is offered (AGPL-3.0 section 13). -->
<script lang="ts">
  import { LICENCE_FILE, LICENCES, loadLicences, type Licences } from './about.js';

  let licences = $state.raw<Licences | null>(null);
  // A build without licence files (development) shows the licence line alone.
  loadLicences()
    .then((value) => (licences = value))
    .catch(() => {});
</script>

<p class="text-center text-meta text-fg-3">
  OpenCutRoom is free software under the
  <a
    class="underline hover:text-fg-1"
    href="{LICENCES}/{LICENCE_FILE}"
    target="_blank"
    rel="noopener"
  >
    GNU AGPL v3 or later
  </a>.
  {#if licences}
    <a
      class="underline hover:text-fg-1"
      href={licences.source}
      target="_blank"
      rel="noopener noreferrer"
    >
      Source code
    </a>
  {/if}
</p>
