<!--
  Signing Claude Code in to a Claude subscription: start, open the address Claude Code prints, paste the code back.
  Claude Code answers on its own time, so the state is read again until the address or the result is there.
-->
<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { errorMessage } from '#lib/api/http.js';
  import { aiApi, type AssistantView, type LoginAction } from './api.js';
  import { safeLink, shouldPoll } from './login.js';

  let { view, onchange }: { view: AssistantView; onchange: (view: AssistantView) => void } =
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

  const login = $derived(view.claude.login);
  const waiting = $derived(login?.state === 'waiting');
  const link = $derived(safeLink(login?.url));

  onDestroy(() => {
    gone = true;
    clearTimeout(timer);
  });

  function schedule() {
    clearTimeout(timer);
    if (gone || !shouldPoll(view.claude.login, codeSent)) return;
    if (polls >= MAX_POLLS) {
      error = 'Claude Code has not answered. Cancel and start again.';
      return;
    }
    polls += 1;
    timer = setTimeout(async () => {
      try {
        const next = await aiApi.assistant();
        if (gone) return;
        onchange(next);
      } catch (err) {
        error = errorMessage(err);
      }
      schedule();
    }, POLL_MS);
  }

  async function send(action: LoginAction) {
    if (busy) return;
    busy = true;
    error = '';
    try {
      const login = await aiApi.login(action);
      // A sign-out or a finished sign-in changes the status: read it all again.
      const next = action.action === 'sign_out' ? await aiApi.assistant(true) : view;
      onchange({ ...next, claude: { ...next.claude, login } });
      codeSent = action.action === 'code';
      if (codeSent) code = '';
      polls = 0;
      schedule();
    } catch (err) {
      error = errorMessage(err);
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

<div class="flex flex-col gap-2">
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
    <div class="flex flex-wrap gap-2">
      <button
        type="button"
        class="btn"
        disabled={busy || !view.claude.installed}
        onclick={() => send({ action: 'start' })}
      >
        {view.claude.signed_in ? 'Sign in again' : 'Sign in with Claude'}
      </button>
      {#if view.claude.signed_in && view.claude.signed_in_with === 'subscription' && !view.claude.token_set}
        <button
          type="button"
          class="btn-sm btn-ghost"
          disabled={busy}
          onclick={() => send({ action: 'sign_out' })}
        >
          Sign out
        </button>
      {/if}
    </div>
  {/if}

  {#if login?.state === 'done'}
    <p class="text-meta text-fg-2" role="status">Signed in. The assistant restarted to use it.</p>
  {:else if login?.message}
    <p class="text-meta break-words text-fg-2" role="status">{login.message}</p>
  {/if}
  {#if error}
    <p class="text-meta break-words text-danger-text" role="alert">{error}</p>
  {/if}
</div>
