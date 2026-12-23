<!-- The one password of this cutroom. A session cookie keeps the browser in. -->
<script lang="ts">
  import { page } from '$app/state';
  import { ApiError, login } from '#lib/api/http.js';
  import { safeNext } from '#lib/api/redirect.js';
  import SourceNotice from '#lib/components/settings/SourceNotice.svelte';
  import PageShell from '#lib/components/ui/PageShell.svelte';

  const uid = $props.id();
  let password = $state('');
  let busy = $state(false);
  let error = $state<string | null>(null);

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    busy = true;
    error = null;
    try {
      await login(password);
      // A full load, so everything opens its connections with the new session.
      window.location.assign(safeNext(page.url.searchParams.get('next')));
    } catch (e) {
      if (e instanceof ApiError && e.status === 429) error = e.message;
      else if (e instanceof ApiError && e.status === 401) error = 'Wrong password.';
      else error = 'The server did not answer.';
      busy = false;
    }
  }
</script>

<PageShell title="Sign in">
  <form class="surface mx-auto mt-12 flex max-w-sm flex-col gap-3 p-4" onsubmit={submit}>
    <h1 class="text-h1 font-semibold">Sign in</h1>
    <div>
      <label class="label" for="{uid}-password">Password</label>
      <input
        id="{uid}-password"
        class="input"
        type="password"
        autocomplete="current-password"
        required
        aria-invalid={error !== null}
        aria-describedby="{uid}-error"
        bind:value={password}
        oninput={() => (error = null)}
      />
    </div>
    <p id="{uid}-error" class="text-meta text-danger-text" role="alert">{error ?? ''}</p>
    <button type="submit" class="btn btn-primary" disabled={busy || !password}>Sign in</button>
  </form>
  <div class="mx-auto mt-4 max-w-sm"><SourceNotice /></div>
</PageShell>
