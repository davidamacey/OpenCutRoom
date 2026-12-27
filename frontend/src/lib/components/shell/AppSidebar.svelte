<script lang="ts">
  import { page } from '$app/state';
  import { errorMessage, logout, type AuthSession } from '#lib/api/http.js';
  import { engineEvents } from '#lib/engine/events.svelte.js';
  import { currentEntry, NAV } from '#lib/navEntries.js';
  import { toast } from '#lib/stores/toast.svelte.js';
  import Icon from '../ui/Icon.svelte';

  let { session }: { session: AuthSession | null } = $props();

  const current = $derived(currentEntry(page.url.pathname));
  /** Only a password sign-in can be ended here; the desktop app opens signed in. */
  const canSignOut = $derived(session?.mode === 'password' && session.signed_in);
  let signingOut = $state(false);

  async function signOut() {
    signingOut = true;
    engineEvents.pause();
    try {
      await logout();
    } catch (e) {
      engineEvents.resume();
      toast.error(errorMessage(e));
      signingOut = false;
    }
  }
</script>

<!-- A wrapping row below 768px, a sidebar above it. -->
<nav
  class="flex flex-wrap gap-1 border-b border-line bg-surface-1 p-2 md:sticky md:top-0 md:h-dvh md:w-52 md:shrink-0 md:flex-col md:flex-nowrap md:gap-4 md:overflow-y-auto md:border-r md:border-b-0 md:p-3"
  aria-label="Main"
>
  <a
    href="/"
    class="flex min-h-11 items-center gap-2 rounded-control px-2 text-title font-semibold hover:bg-surface-2 md:min-h-8"
  >
    <img src="/favicon.svg" alt="" class="size-6" />
    OpenCutRoom
  </a>
  {#each NAV as group (group.label)}
    <div class="contents md:block">
      <p class="mb-1 hidden px-2 text-caption font-medium text-fg-3 md:block">{group.label}</p>
      {#each group.items as item (item.href)}
        <a
          href={item.href}
          aria-current={current === item.href ? 'page' : undefined}
          class="flex min-h-11 items-center gap-2.5 rounded-control px-2 py-1.5 text-body md:min-h-8 {current ===
          item.href
            ? 'bg-accent-soft text-accent-text'
            : 'text-fg-2 hover:bg-surface-2 hover:text-fg-1'}"
        >
          <Icon name={item.icon} />
          {item.label}
        </a>
      {/each}
    </div>
  {/each}
  <!-- The licence and the source are a click away on every page (AGPL-3.0 section 13). -->
  <a
    href="/settings#about"
    class="flex min-h-11 items-center gap-2.5 rounded-control px-2 py-1.5 text-body text-fg-2 hover:bg-surface-2 hover:text-fg-1 md:mt-auto md:min-h-8"
  >
    <Icon name="info" />
    About
  </a>
  {#if canSignOut}
    <button
      type="button"
      class="flex min-h-11 items-center gap-2.5 rounded-control px-2 py-1.5 text-body text-fg-2 hover:bg-surface-2 hover:text-fg-1 md:min-h-8"
      disabled={signingOut}
      onclick={() => void signOut()}
    >
      <Icon name="log-out" />
      Sign out
    </button>
  {/if}
</nav>
