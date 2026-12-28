<!--
  Waveform, RGB parade, vectorscope and histogram of the frame under the playhead, under the player. cutroom draws
  them as pictures; the page asks once the playhead has rested, never while the cut plays.
-->
<script lang="ts">
  import { untrack } from 'svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import Segmented from '#lib/components/ui/Segmented.svelte';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { LatestImage } from '#lib/player/latestImage.svelte.js';
  import { timecode } from '#lib/player/timecode.js';
  import { SCOPES, scopesAddress, type ScopeKind } from './address.js';

  /** How long the playhead rests before a scope is asked for, so a drag asks once. */
  const REST_MS = 300;

  const session = editorSession();
  const picture = new LatestImage();
  let open = $state(false);
  let kind = $state<ScopeKind>('waveform');
  let attempt = $state(0);
  let failed = $state<string | null>(null);

  const wanted = $derived.by(() => {
    const { project, shown: timeline } = session;
    if (!open || !project || !timeline) return null;
    const { fps } = project.settings;
    return scopesAddress(session.projectId, timeline, fps, session.playhead, kind, attempt);
  });

  $effect(() => {
    const address = wanted;
    // Closed or an empty cut: forget the picture, and any load that will now never settle.
    if (address === null) return untrack(() => picture.want(null));
    if (session.playing) return;
    const timer = setTimeout(() => picture.want(address), REST_MS);
    return () => clearTimeout(timer);
  });

  /** What the picture on screen shows, which may be a step behind the playhead. */
  const described = $derived.by(() => {
    const fps = session.project?.settings.fps;
    if (!picture.shown || !fps) return '';
    const query = new URLSearchParams(picture.shown.split('?')[1]);
    return `The ${query.get('kind')} of the frame at ${timecode(Number(query.get('t')), fps)}`;
  });
</script>

<section
  aria-label="Scopes"
  class={['flex shrink-0 flex-col gap-1 px-2 py-1', open && 'basis-full border-t border-line']}
>
  <div class="flex flex-wrap items-center gap-2">
    <button
      type="button"
      class="btn-sm btn-ghost"
      aria-expanded={open}
      onclick={() => (open = !open)}
    >
      <Icon name="activity" size={14} />
      Scopes
    </button>
    {#if open}
      <Segmented
        label="Scope"
        options={[...SCOPES]}
        value={kind}
        onchange={(value) => (kind = value as ScopeKind)}
      />
    {/if}
  </div>
  {#if open}
    {#if picture.shown && failed === picture.shown}
      <ErrorState message="The scope could not be drawn." onretry={() => attempt++} />
    {:else if picture.shown}
      <img
        src={picture.shown}
        alt={described}
        class="h-48 w-full rounded-control bg-black object-contain"
        onload={() => picture.settled()}
        onerror={() => {
          failed = picture.shown;
          picture.settled();
        }}
      />
    {:else}
      <p class="py-2 text-meta text-fg-3" role="status">
        {session.shown && wanted ? 'Drawing the scope' : 'Nothing in the cut yet.'}
      </p>
    {/if}
  {/if}
</section>
