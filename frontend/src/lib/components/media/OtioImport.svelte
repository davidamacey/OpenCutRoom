<!--
  Bring back a timeline edited in another editor, as OTIO. The engine makes it a change by the editor, reviewed with
  Before and After like any other.
-->
<script lang="ts">
  import { ScarletApiError } from '@scarlet/shared';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { engine, engineError } from '#lib/engine/client.js';
  import { toast } from '#lib/stores/toast.svelte.js';

  let { projectId, onimported }: { projectId: string; onimported?: () => void } = $props();

  const TIMEOUT_MS = 60_000;

  let busy = $state(false);
  let done = $state(false);
  let error = $state<string | null>(null);
  /** Footage the file names that this project does not have. */
  let missing = $state.raw<string[]>([]);

  function missingFootage(e: unknown): string[] {
    if (!(e instanceof ScarletApiError)) return [];
    const names = (e.details as { missing?: unknown } | undefined)?.missing;
    return Array.isArray(names) ? names.map(String) : [];
  }

  async function send(file: File) {
    busy = true;
    done = false;
    error = null;
    missing = [];
    try {
      let otio: unknown;
      try {
        otio = JSON.parse(await file.text());
      } catch {
        error = 'That is not an OTIO file.';
        return;
      }
      await engine.request(
        'POST',
        `/projects/${encodeURIComponent(projectId)}/import/otio`,
        { otio },
        { signal: AbortSignal.timeout(TIMEOUT_MS) }
      );
      done = true;
      toast.success('Imported the timeline as a change to review.');
      onimported?.();
    } catch (e) {
      error = engineError(e);
      missing = missingFootage(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class="flex flex-col items-start gap-2">
  <label class="btn file-target">
    <Icon name="upload" />
    {busy ? 'Importing' : 'Import OTIO'}
    <input
      type="file"
      accept=".otio,application/json"
      class="sr-only"
      disabled={busy}
      onchange={(e) => {
        const input = e.currentTarget;
        const file = input.files?.[0];
        // Cleared so the same file can be picked again, once its footage has been added.
        input.value = '';
        if (file) void send(file);
      }}
    />
  </label>
  {#if done}
    <p class="text-meta text-fg-2" role="status">
      Imported. It waits under Needs review in the editor.
    </p>
  {/if}
  {#if error}
    <p class="text-meta break-words text-danger-text" role="alert">{error}</p>
  {/if}
  {#if missing.length}
    <p class="text-meta text-fg-2">Add this footage to the project, then import again:</p>
    <ul class="list-disc pl-5 text-meta break-all">
      {#each missing as name (name)}<li>{name}</li>{/each}
    </ul>
  {/if}
</div>
