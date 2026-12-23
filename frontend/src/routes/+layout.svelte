<script lang="ts">
  import '../app.css';
  import { onMount, type Snippet } from 'svelte';
  import { page } from '$app/state';
  import Announcer from '#lib/components/Announcer.svelte';
  import AppSidebar from '#lib/components/shell/AppSidebar.svelte';
  import Toasts from '#lib/components/Toasts.svelte';
  import type { AuthSession } from '#lib/api/http.js';

  let { data, children }: { data: { session: AuthSession | null }; children: Snippet } = $props();

  const signingIn = $derived(page.url.pathname === '/login');

  // app.html's loading line covers the download and the session check.
  onMount(() => document.getElementById('boot')?.remove());
</script>

<a
  href="#main"
  class="sr-only focus:not-sr-only focus:fixed focus:top-2 focus:left-2 focus:z-50 focus:rounded-control focus:bg-surface-3 focus:px-3 focus:py-2"
>
  Skip to content
</a>
<div class="min-h-dvh md:flex">
  {#if !signingIn}
    <AppSidebar session={data.session} />
  {/if}
  <div class="min-w-0 flex-1">
    <main id="main" tabindex="-1">
      {@render children()}
    </main>
  </div>
</div>

<Toasts />
<Announcer />
