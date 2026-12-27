<!--
  Bring back a timeline edited in another editor, as OTIO. The engine makes it a change by the editor, reviewed with
  Before and After like any other.
-->
<script lang="ts">
  import { ScarletApiError } from '@scarlet/shared';
  import { engine, engineError } from '#lib/engine/client.js';
  import TimelineFileImport from './TimelineFileImport.svelte';

  let { projectId, onimported }: { projectId: string; onimported?: () => void } = $props();

  const TIMEOUT_MS = 60_000;

  function missingFootage(e: unknown): string[] {
    if (!(e instanceof ScarletApiError)) return [];
    const names = (e.details as { missing?: unknown } | undefined)?.missing;
    return Array.isArray(names) ? names.map(String) : [];
  }

  async function read(file: File): Promise<string[]> {
    let otio: unknown;
    try {
      otio = JSON.parse(await file.text());
    } catch {
      throw new Error('That is not an OTIO file.');
    }
    await engine.request(
      'POST',
      `/projects/${encodeURIComponent(projectId)}/import/otio`,
      { otio },
      { signal: AbortSignal.timeout(TIMEOUT_MS) }
    );
    return [];
  }
</script>

<TimelineFileImport
  label="Import OTIO"
  accept=".otio,application/json"
  {read}
  failure={(e) => ({ message: engineError(e), missing: missingFootage(e) })}
  {onimported}
/>
