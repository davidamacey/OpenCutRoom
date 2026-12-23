<!--
  Keys for the Open WebUI tool server: make one (its text is shown once, to copy), see when each was last used, and
  revoke it.
-->
<script lang="ts">
  import { onMount } from 'svelte';
  import ConfirmDialog from '#lib/components/ConfirmDialog.svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import { errorMessage } from '#lib/api/http.js';
  import {
    createToolKey,
    listToolKeys,
    revokeToolKey,
    SCOPES,
    toolServerUrl,
    type Scope,
    type ToolKey,
  } from '#lib/tools/keys.js';

  let keys = $state.raw<ToolKey[] | null>(null);
  let error = $state<string | null>(null);
  let name = $state('Open WebUI');
  let scope = $state<Scope>('read');
  let busy = $state(false);
  /** The key just made, shown until it is dismissed or revoked. */
  let made = $state.raw<{ id: string; key: string } | null>(null);
  let revoking = $state.raw<ToolKey | null>(null);
  const id = $props.id();

  const when = (seconds: number | null | undefined) =>
    seconds ? new Date(seconds * 1000).toLocaleString() : 'never';

  async function load() {
    try {
      keys = await listToolKeys();
      error = null;
    } catch (e) {
      error = errorMessage(e);
    }
  }

  async function create(event: SubmitEvent) {
    event.preventDefault();
    if (!name.trim()) return;
    busy = true;
    try {
      const answer = await createToolKey(name, scope);
      made = { id: answer.item.id, key: answer.key };
      await load();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function revoke(key: ToolKey) {
    revoking = null;
    try {
      await revokeToolKey(key.id);
      if (made?.id === key.id) made = null;
    } catch (e) {
      error = errorMessage(e);
    }
    await load();
  }

  onMount(() => void load());
</script>

<div class="card flex flex-col gap-3">
  <p class="text-meta text-fg-2">
    Open WebUI can look at projects and start exports through the tool server at
    <code class="break-all">{toolServerUrl(location.origin)}</code>. Give it a key made here.
  </p>
  {#if error}
    <ErrorState message={error} onretry={load} />
  {/if}
  {#if made}
    <div class="flex flex-col gap-1" role="status">
      <span class="label">The new key. Copy it now: it is not shown again.</span>
      <input
        class="input font-mono"
        readonly
        value={made.key}
        onfocus={(e) => e.currentTarget.select()}
      />
      <button type="button" class="btn-sm self-start" onclick={() => (made = null)}>Done</button>
    </div>
  {/if}
  <form class="flex flex-wrap items-end gap-2" onsubmit={create}>
    <label class="min-w-40 flex-1">
      <span class="label">Name</span>
      <input class="input" maxlength="80" bind:value={name} required />
    </label>
    <label>
      <span class="label">May</span>
      <select class="select" bind:value={scope} aria-describedby="{id}-scope">
        {#each SCOPES as option (option.value)}
          <option value={option.value}>{option.label}</option>
        {/each}
      </select>
    </label>
    <button class="btn btn-primary" disabled={busy || !name.trim()}>Make a key</button>
  </form>
  <p id="{id}-scope" class="text-meta text-fg-3">
    {SCOPES.find((option) => option.value === scope)?.hint}
  </p>
  {#if keys?.length}
    <ul class="flex flex-col gap-1">
      {#each keys as key (key.id)}
        <li class="flex items-center gap-2 text-meta">
          <span class="min-w-0 flex-1 break-words">
            {key.name} <span class="font-mono text-fg-3">{key.hint}</span>
            <span class="text-fg-3">
              {SCOPES.find((option) => option.value === key.scope)?.label}, last used {when(
                key.last_used_at
              )}
            </span>
          </span>
          <button type="button" class="btn-sm" onclick={() => (revoking = key)}>Revoke</button>
        </li>
      {/each}
    </ul>
  {:else if keys}
    <p class="text-meta text-fg-3">No keys yet.</p>
  {/if}
</div>

{#if revoking}
  <ConfirmDialog
    title="Revoke key"
    confirmLabel="Revoke"
    message="Whatever uses it stops working at once."
    items={[revoking.name]}
    onconfirm={() => revoking && revoke(revoking)}
    oncancel={() => (revoking = null)}
  />
{/if}
