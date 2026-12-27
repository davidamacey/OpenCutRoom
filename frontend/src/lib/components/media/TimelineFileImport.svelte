<!--
  Choose a timeline file from another editor and offer it as a change to review. What reads the file is the caller's;
  the footage it lacks and what it had to leave out are listed as text.
-->
<script lang="ts">
  import Icon from '#lib/components/ui/Icon.svelte';
  import { toast } from '#lib/stores/toast.svelte.js';

  interface Failure {
    message: string;
    /** Footage the file names that this project does not have. */
    missing: string[];
  }

  let {
    label,
    accept,
    read,
    failure,
    onimported,
  }: {
    label: string;
    accept: string;
    /** Sends the file's timeline to the engine; answers what the file held that the timeline can't. */
    read: (file: File) => Promise<string[]>;
    failure: (error: unknown) => Failure;
    onimported?: () => void;
  } = $props();

  let busy = $state(false);
  let done = $state(false);
  let leftOut = $state.raw<string[]>([]);
  let failed = $state.raw<Failure | null>(null);

  async function send(file: File) {
    busy = true;
    done = false;
    failed = null;
    leftOut = [];
    try {
      leftOut = await read(file);
      done = true;
      toast.success('Imported the timeline as a change to review.');
      // Something to read keeps the page it is on.
      if (!leftOut.length) onimported?.();
    } catch (e) {
      failed = failure(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class="flex flex-col items-start gap-2">
  <label class="btn file-target">
    <Icon name="upload" />
    {busy ? 'Importing' : label}
    <input
      type="file"
      {accept}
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
  {#if leftOut.length}
    <p class="text-meta text-fg-2">Not carried over from the file:</p>
    <ul class="list-disc pl-5 text-meta break-words">
      {#each leftOut as line (line)}<li>{line}</li>{/each}
    </ul>
  {/if}
  {#if failed}
    <p class="text-meta break-words text-danger-text" role="alert">{failed.message}</p>
  {/if}
  {#if failed?.missing.length}
    <p class="text-meta text-fg-2">Add this footage to the project, then import again:</p>
    <ul class="list-disc pl-5 text-meta break-all">
      {#each failed.missing as name (name)}<li>{name}</li>{/each}
    </ul>
  {/if}
</div>
