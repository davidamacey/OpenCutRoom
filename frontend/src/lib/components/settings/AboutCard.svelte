<!--
  About: the version, the licence (GNU AGPL v3 or later), where the source is (AGPL-3.0 section 13), the AI models, the NOTICE and
  every third-party licence the build ships. Each file opens here as text.
-->
<script lang="ts">
  import AiModelList from './AiModelList.svelte';
  import { errorMessage } from '#lib/api/http.js';
  import Modal from '#lib/components/Modal.svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import {
    CREDITS,
    LICENCE_FILE,
    loadLicences,
    NOTICE_FILE,
    readLicence,
    thirdParty,
    type Licences,
  } from './about.js';

  let { version }: { version: string | undefined } = $props();

  let licences = $state.raw<Licences | null>(null);
  let error = $state('');
  /** The file shown, and its text once read. */
  let open = $state.raw<{ file: string; text: string | null; error: string } | null>(null);

  function load() {
    error = '';
    loadLicences()
      .then((value) => (licences = value))
      .catch((err: unknown) => (error = errorMessage(err)));
  }

  async function show(file: string) {
    if (!licences) return;
    open = { file, text: null, error: '' };
    try {
      const text = await readLicence(licences, file);
      if (open?.file === file) open = { file, text, error: '' };
    } catch (err) {
      if (open?.file === file) open = { file, text: null, error: errorMessage(err) };
    }
  }

  load();
</script>

<div class="surface flex flex-col gap-3 p-4">
  <div>
    <p class="text-title font-semibold">OpenCutRoom</p>
    {#if version}<p class="text-meta text-fg-3">Version {version}</p>{/if}
  </div>
  <p class="text-body">
    Free software, licensed under the GNU Affero General Public License v3 or later. If you run a
    changed copy for other people, offer them its source too.
  </p>

  <div>
    <p class="label">Credits</p>
    <ul class="flex flex-col gap-1">
      {#each CREDITS as credit (credit.href)}
        <li class="text-body">
          <span class="text-fg-3">{credit.what}:</span>
          <a
            class="text-accent-text hover:underline"
            href={credit.href}
            target="_blank"
            rel="noopener noreferrer"
          >
            {credit.name}
          </a>
          <span class="text-meta text-fg-3">({credit.note})</span>
        </li>
      {/each}
    </ul>
  </div>

  <AiModelList />

  {#if error}
    <ErrorState message={error} onretry={load} />
  {:else if licences}
    {const current = $derived(licences)}
    <div class="flex flex-wrap gap-2">
      <button type="button" class="btn-sm" onclick={() => void show(LICENCE_FILE)}>
        Read the licence
      </button>
      {#if current.files.includes(NOTICE_FILE)}
        <button type="button" class="btn-sm" onclick={() => void show(NOTICE_FILE)}>
          Read the notices
        </button>
      {/if}
      <a class="btn-sm" href={current.source} target="_blank" rel="noopener noreferrer">
        <Icon name="external-link" size={14} /> Source code
      </a>
    </div>
    <div>
      <p class="label">Third-party licences</p>
      <p class="mb-2 text-meta text-fg-3">
        The licences of the code and programs this build carries, made when it was built.
      </p>
      <ul class="flex flex-col gap-1">
        {#each thirdParty(current) as file (file)}
          <li>
            <button
              type="button"
              class="text-body break-all text-accent-text hover:underline"
              onclick={() => void show(file)}
            >
              {file}
            </button>
          </li>
        {/each}
      </ul>
    </div>
  {:else}
    <p class="text-meta text-fg-3">Reading the licence files...</p>
  {/if}
</div>

{#if open}
  <Modal title={open.file} wide onclose={() => (open = null)}>
    {#if open.error}
      <ErrorState message={open.error} />
    {:else if open.text === null}
      <p class="text-meta text-fg-3">Reading {open.file}...</p>
    {:else}
      <pre
        class="max-h-[70dvh] overflow-auto font-mono text-meta break-words whitespace-pre-wrap">{open.text}</pre>
    {/if}
  </Modal>
{/if}
