<!-- Which folder the bin shows, and making or removing one. -->
<script lang="ts">
  import Icon from '#lib/components/ui/Icon.svelte';

  let {
    folders,
    value,
    empty,
    onselect,
    onfolder,
  }: {
    folders: string[];
    /** The shown folder; `null` shows all media. */
    value: string | null;
    /** The shown folder holds no file and no folder. */
    empty: boolean;
    onselect: (folder: string | null) => void;
    onfolder: (action: 'create' | 'remove', folder: string) => Promise<boolean>;
  } = $props();

  let draft = $state<string | null>(null);

  async function create(event: SubmitEvent) {
    event.preventDefault();
    const name = draft?.trim();
    if (!name) return;
    const path = value ? `${value}/${name}` : name;
    if (await onfolder('create', path)) {
      draft = null;
      onselect(path);
    }
  }

  async function remove() {
    if (value && (await onfolder('remove', value))) onselect(null);
  }
</script>

<div class="flex items-center gap-1">
  <select
    class="select min-w-0 flex-1"
    aria-label="Folder"
    value={value ?? ''}
    onchange={(e) => onselect(e.currentTarget.value || null)}
  >
    <option value="">All media</option>
    {#each folders as folder (folder)}
      <option value={folder}>{folder}</option>
    {/each}
  </select>
  <button
    type="button"
    class="btn-sm btn-ghost btn-icon"
    aria-label="New folder"
    title="New folder"
    onclick={() => (draft = '')}
  >
    <Icon name="plus" size={14} />
  </button>
  {#if value && empty}
    <button
      type="button"
      class="btn-sm btn-ghost btn-icon"
      aria-label="Remove the empty folder {value}"
      title="Remove empty folder"
      onclick={remove}
    >
      <Icon name="x" size={14} />
    </button>
  {/if}
</div>
{#if draft !== null}
  <form class="flex items-center gap-1" onsubmit={create}>
    <input
      class="input min-w-0 flex-1"
      aria-label="Folder name"
      placeholder="Folder name"
      maxlength="255"
      bind:value={draft}
    />
    <button type="submit" class="btn-sm" disabled={!draft.trim()}>Create</button>
    <button type="button" class="btn-sm btn-ghost" onclick={() => (draft = null)}>Cancel</button>
  </form>
{/if}
