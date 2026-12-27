<!--
  Bring back a cut edited in Final Cut Pro, as FCPXML. The page reads the file and offers it as a change by the editor,
  reviewed with Before and After like any other.
-->
<script lang="ts">
  import { engineError } from '#lib/engine/client.js';
  import { FcpxmlError, importFcpxml } from '#lib/media/fcpxml.js';
  import TimelineFileImport from './TimelineFileImport.svelte';

  let { projectId, onimported }: { projectId: string; onimported?: () => void } = $props();
</script>

<TimelineFileImport
  label="Import Final Cut XML"
  accept=".fcpxml,.xml,application/xml"
  read={async (file) => importFcpxml(projectId, await file.text())}
  failure={(e) => ({
    message: engineError(e),
    missing: e instanceof FcpxmlError ? e.missing : [],
  })}
  {onimported}
/>
