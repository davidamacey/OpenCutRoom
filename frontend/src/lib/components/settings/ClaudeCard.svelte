<!--
  Signing the assistant in to Claude: start, open the address Claude prints, paste the code back. Claude Code answers
  on its own time, so the state is read again until the address or the result is there.
-->
<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { errorText, settingsApi, type Assistant, type LoginRequest } from './api.js';
  import { safeLink, shouldPoll } from './login.js';

  let { assistant, onchange }: { assistant: Assistant; onchange: (assistant: Assistant) => void } =
    $props();

  const POLL_MS = 2000;
  const MAX_POLLS = 90;
  const fieldId = $props.id();

  let code = $state('');
  let codeSent = $state(false);
  let busy = $state(false);
  let error = $state('');
  let polls = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let gone = false;

  const login = $derived(assistant.claude.login);
  const waiting = $derived(login?.state === 'waiting');
  const link = $derived(safeLink(login?.url));

  onDestroy(() => {
    gone = true;
    clearTimeout(timer);
  });

  function schedule() {
    clearTimeout(timer);
    if (gone || !shouldPoll(assistant.claude.login, codeSent)) return;
    if (polls >= MAX_POLLS) {
      error = 'Claude has not answered. Cancel and start again.';
      return;
    }
    polls += 1;
    timer = setTimeout(async () => {
      try {
        const next = await settingsApi.assistant();
        if (gone) return;
        onchange(next);
      } catch (err) {
        error = errorText(err);
      }
      schedule();
    }, POLL_MS);
  }

  async function send(request: LoginRequest) {
    if (busy) return;
    busy = true;
    error = '';
    try {
      const next = await settingsApi.claudeLogin(request);
      onchange({ ...assistant, claude: { ...assistant.claude, login: next } });
      codeSent = request.action === 'code';
      if (codeSent) code = '';
      polls = 0;
      schedule();
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }

  function submitCode(event: SubmitEvent) {
    event.preventDefault();
    if (code.trim()) void send({ action: 'code', code: code.trim() });
  }

  // A sign-in already under way (another tab, a reload) is picked up.
  onMount(schedule);
</script>

<div class="surface flex flex-col gap-3 p-4">
  <div class="flex flex-wrap items-center justify-between gap-2">
    <h3 class="text-title font-semibold">Claude</h3>
    <span class="chip {assistant.claude.signed_in ? 'chip-success' : ''}">
      {assistant.claude.signed_in ? 'Signed in' : 'Not signed in'}
    </span>
  </div>
  <p class="text-meta text-fg-2">
    A cloud model. Only the footage you pick is in a project, and what the assistant looks at is
    sent to Anthropic.
  </p>

  {#if waiting}
    {#if link}
      <a class="btn self-start" href={link} target="_blank" rel="noreferrer noopener">
        <Icon name="external-link" /> Open the Claude sign-in page
      </a>
      <form class="flex flex-wrap items-end gap-2" onsubmit={submitCode}>
        <div class="min-w-0 flex-1">
          <label class="label" for="{fieldId}-code">Code from that page</label>
          <input id="{fieldId}-code" class="input" autocomplete="off" bind:value={code} />
        </div>
        <button type="submit" class="btn btn-primary" disabled={!code.trim() || busy}>
          Send code
        </button>
      </form>
    {:else}
      <p class="text-meta text-fg-3">Waiting for the sign-in address</p>
    {/if}
    <button type="button" class="btn-sm self-start" onclick={() => send({ action: 'cancel' })}>
      Cancel
    </button>
  {:else}
    <button
      type="button"
      class="btn self-start"
      disabled={busy}
      onclick={() => send({ action: 'start' })}
    >
      {assistant.claude.signed_in ? 'Sign in again' : 'Sign in'}
    </button>
  {/if}

  {#if login?.message}
    <p class="text-meta break-words text-fg-2" role="status">{login.message}</p>
  {/if}
  {#if error}
    <p class="text-meta break-words text-danger-text" role="alert">{error}</p>
  {/if}
</div>
