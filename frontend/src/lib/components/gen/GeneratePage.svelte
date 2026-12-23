<!-- The generate page of one project: the form, the queue and what has been made. -->
<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import AssetsPanel from './AssetsPanel.svelte';
  import GenerateForm from './GenerateForm.svelte';
  import QueueList from './QueueList.svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import PageHeader from '#lib/components/ui/PageHeader.svelte';
  import PageShell from '#lib/components/ui/PageShell.svelte';
  import { EditorSession, provideEditorSession } from '#lib/editor/session.svelte.js';
  import { GenQueue } from '#lib/gen/queue.svelte.js';

  let {
    projectId,
    clipId = null,
    time = 0,
  }: { projectId: string; clipId?: string | null; time?: number } = $props();

  const session = provideEditorSession(new EditorSession(untrack(() => projectId)));
  const queue = new GenQueue(untrack(() => projectId));

  onMount(() => {
    session.seek(time);
    const stopSession = session.start();
    const stopQueue = queue.start();
    return () => {
      stopQueue();
      stopSession();
    };
  });
</script>

<PageShell title="Generate" wide>
  <PageHeader title="Generate" description={session.project?.name}>
    {#snippet actions()}
      <a href="/p/{encodeURIComponent(projectId)}" class="btn">Back to the editor</a>
    {/snippet}
  </PageHeader>
  {#if session.error && !session.project}
    <ErrorState message={session.error} onretry={() => session.refresh()} />
  {:else}
    <div class="grid grid-cols-1 items-start gap-4 lg:grid-cols-[minmax(0,32rem)_minmax(0,1fr)]">
      <GenerateForm {queue} {clipId} />
      <div class="flex min-w-0 flex-col gap-6">
        <QueueList {queue} />
        <AssetsPanel />
      </div>
    </div>
  {/if}
</PageShell>
