<!-- The cut for another editor, and a timeline back from one. -->
<script lang="ts">
  import FcpxmlImport from '#lib/components/media/FcpxmlImport.svelte';
  import OtioImport from '#lib/components/media/OtioImport.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { engine } from '#lib/engine/client.js';
  import { formatTimestamp, plural } from '#lib/format.js';
  import { shownAdjustments } from '#lib/timeline/adjust.js';
  import { withoutCompounds, type Timeline } from '@scarlet/timeline';
  import { edlUrl } from './api.js';

  let {
    projectId,
    version,
    mix,
    timeline,
  }: { projectId: string; version: string; mix: string; timeline: Timeline } = $props();

  const written = $derived(withoutCompounds(timeline));
  const looks = $derived(shownAdjustments(written.timeline).length);
</script>

<section class="surface flex flex-col gap-3 p-4" aria-labelledby="interchange-title">
  <h2 id="interchange-title" class="text-title font-semibold">Other editors</h2>
  <p class="text-body text-fg-2">
    An edit decision list (CMX 3600) or an OpenTimelineIO file of the cut. Neither holds the
    footage.
  </p>
  <div class="flex flex-wrap gap-2">
    <a class="btn" href={edlUrl(projectId, version, mix)} download><Icon name="download" /> EDL</a>
    <a class="btn" href={engine.otioUrl(projectId, version, mix)} download>
      <Icon name="download" /> OTIO
    </a>
  </div>
  {#if looks}
    <p class="text-meta text-warn-text">
      Left out of both, and of the Final Cut folder: {plural(looks, 'adjustment clip')}. What is
      under {looks === 1 ? 'it' : 'them'} plays there without the look.
    </p>
  {/if}
  {#if written.losses.length}
    <div class="text-meta text-fg-2">
      No file for another editor holds a compound clip:
      <ul class="list-disc pl-5">
        {#each written.losses as loss, i (i)}
          <li>{formatTimestamp(loss.at ?? 0)} {loss.what}</li>
        {/each}
      </ul>
    </div>
  {/if}
  <div class="flex flex-wrap items-start gap-2">
    <OtioImport {projectId} />
    <FcpxmlImport {projectId} />
  </div>
</section>
