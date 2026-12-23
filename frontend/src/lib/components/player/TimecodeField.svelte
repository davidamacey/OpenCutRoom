<!--
  The programme's timecode. Press it (or Ctrl+P or =) and type a time, or + or - an amount; Enter moves the playhead,
  Escape or leaving the field leaves it where it was.
-->
<script lang="ts">
  import { timelineController } from '#lib/editor/shared.js';
  import { timecode } from '#lib/player/timecode.js';
  import { keyHint } from '#lib/timeline/keyboard.js';

  let { time, fps, disabled = false }: { time: number; fps: number; disabled?: boolean } = $props();

  const controller = timelineController();
  const close = () => (controller.timecodeOpen = false);

  function focus(node: HTMLInputElement) {
    node.focus();
  }

  function onkeydown(e: KeyboardEvent & { currentTarget: HTMLInputElement }) {
    if (e.key !== 'Enter' && e.key !== 'Escape') return;
    e.preventDefault();
    // A refused entry stays in the field to be put right.
    if (e.key === 'Escape' || controller.goToTimecode(e.currentTarget.value)) close();
  }
</script>

{#if controller.timecodeOpen && !disabled}
  <input
    type="text"
    inputmode="text"
    autocomplete="off"
    spellcheck="false"
    aria-label="Go to timecode"
    placeholder={timecode(time, fps)}
    size="12"
    class="rounded-control border border-field-line bg-surface-2 px-1 font-mono text-meta tabular-nums"
    {onkeydown}
    onblur={close}
    {@attach focus}
  />
{:else}
  <button
    type="button"
    class="rounded-chip px-1 tabular-nums hover:bg-surface-3 pointer-coarse:min-h-11"
    title="Go to timecode ({keyHint('goToTimecode')})"
    {disabled}
    onclick={() => (controller.timecodeOpen = true)}
  >
    {timecode(time, fps)}
  </button>
{/if}
