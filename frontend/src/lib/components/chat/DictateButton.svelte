<!--
  Speak into a text box: click to start and stop, or hold and let go. The words go in at the cursor and are never sent
  from here: the box's own Send may end a recording and send them (`finish`). Behaviour after Scarlet's MicButton
  (MIT, Copyright (c) 2026 Matthew Berman and Scarlet contributors), apps/web/src/components/agent/MicButton.tsx at
  v0.1.1683.
-->
<script lang="ts">
  import { onDestroy } from 'svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { Dictation } from '#lib/dictation/dictation.svelte.js';
  import { insertWords } from '#lib/dictation/insertWords.js';
  import { dictateKeyHint, isDictateKey } from '#lib/dictation/keys.js';
  import { DICTATION_DOCS } from '#lib/dictation/microphone.js';
  import { formatTime } from '#lib/format.js';
  import { typingTarget } from '#lib/keys.js';

  let {
    box,
    main = false,
    onstart,
    active = $bindable(false),
    recording = $bindable(false),
  }: {
    /** Where the words go. */
    box: HTMLTextAreaElement | undefined;
    /** Takes the hold-to-talk key wherever the page has it; the others only while their box has the focus. */
    main?: boolean;
    onstart?: () => void;
    /** Speaking, or waiting for the words. */
    active?: boolean;
    /** Speaking: `finish` has a recording to end. */
    recording?: boolean;
  } = $props();

  /** Held longer than this, the button is a push-to-talk one and letting go ends it. */
  const HOLD_MS = 400;

  let cut = $state(false);
  const dictation = new Dictation((words) => {
    if (!box) return null;
    const before = box.value;
    cut = !insertWords(box, words);
    if (!typingTarget(document.activeElement)) box.focus();
    return cut ? null : before;
  });
  onDestroy(() => dictation.discard());

  /**
   * Ends the recording and writes its words. Answers the box's text as it was just before they went in, or null when
   * they did not all go in.
   */
  export function finish(): Promise<string | null> {
    return dictation.finish();
  }

  const step = $derived(dictation.state);
  const speaking = $derived(step === 'opening' || step === 'recording');
  $effect(() => {
    active = step !== 'idle';
    recording = speaking;
  });

  const label = $derived(speaking ? 'Stop and write it down' : 'Dictate');
  const title = $derived(
    speaking ? `${label} (Esc discards)` : `Dictate (hold ${dictateKeyHint()})`
  );

  function start() {
    cut = false;
    onstart?.();
    dictation.start();
  }

  let pressedAt = 0;
  /** The click that ends the press that started a recording must not stop it. */
  let started = false;
  let button = $state<HTMLButtonElement>();

  function onpointerdown(e: PointerEvent) {
    started = step === 'idle' && e.button === 0;
    if (!started) return;
    pressedAt = performance.now();
    start();
  }

  function onpointerup(e: PointerEvent) {
    if (!started) return;
    if (performance.now() - pressedAt >= HOLD_MS) dictation.stop();
    // Let go beside the button, no click follows.
    if (!button?.contains(e.target as Node)) started = false;
  }

  function onclick() {
    if (started) {
      started = false;
      return;
    }
    if (speaking) dictation.stop();
    else if (step === 'idle') start();
  }

  /** The physical key held down to talk. */
  let held: string | null = null;

  function onkeydown(e: KeyboardEvent) {
    if (e.isComposing) return;
    if (e.key === 'Escape' && step !== 'idle') {
      // This press is dictation's alone: it closes no dialog and drops no selection.
      e.preventDefault();
      e.stopImmediatePropagation();
      held = null;
      dictation.discard();
      return;
    }
    const at = document.activeElement;
    const mine = at === box || (main && !typingTarget(at));
    if (!mine || !isDictateKey(e, at === box)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    if (e.repeat) return;
    if (step === 'idle') {
      held = e.code;
      start();
    } else dictation.stop();
  }

  function letGo() {
    if (held === null) return;
    held = null;
    dictation.stop();
  }

  function onkeyup(e: KeyboardEvent) {
    // macOS tells nothing of a key let go while Cmd is down, so the modifier counts too.
    if (held !== null && (e.code === held || /^(Alt|Control|Meta)$/.test(e.key))) {
      e.preventDefault();
      letGo();
    }
  }
</script>

<!-- Before the page's own keys. A key let go in another window is never heard here. -->
<svelte:window onkeydowncapture={onkeydown} {onkeyup} {onpointerup} onblur={letGo} />

<!-- The button is one item of the wrapping row it is put in, and never moves; the rest is a line under that row. -->
<div class="contents">
  <button
    bind:this={button}
    type="button"
    class="btn-sm btn-icon touch-none {speaking ? 'btn-danger' : ''}"
    aria-label={label}
    {title}
    disabled={step === 'reading'}
    {onpointerdown}
    onpointercancel={() => (started = false)}
    oncontextmenu={(e) => e.preventDefault()}
    {onclick}
  >
    <Icon
      name={speaking ? 'square' : step === 'reading' ? 'loader-circle' : 'mic'}
      size={14}
      class={step === 'reading' ? 'animate-spin' : ''}
    />
  </button>
  {#if speaking || step === 'reading'}
    <div class="order-last flex basis-full items-center gap-2">
      <span class="text-meta text-fg-2" role="status">
        {#if step === 'opening'}
          Starting the microphone
        {:else if step === 'recording'}
          Listening
        {:else}
          Writing it down{dictation.slow
            ? '. The first time, the server downloads a speech model'
            : ''}
        {/if}
      </span>
      {#if step === 'recording'}
        <span class="text-meta text-fg-2 tabular-nums" aria-hidden="true">
          {formatTime(dictation.recorder.seconds)}
        </span>
        <span class="h-1 w-10 overflow-hidden rounded-chip bg-surface-3" aria-hidden="true">
          <span
            class="block h-full origin-left bg-danger transition-transform"
            style:transform="scaleX({dictation.recorder.level})"
          ></span>
        </span>
      {/if}
      <button type="button" class="btn-sm btn-ghost ml-auto" onclick={() => dictation.discard()}>
        {speaking ? 'Discard' : 'Cancel'}
      </button>
    </div>
  {/if}
  {#if dictation.problem}
    <p class="order-last basis-full text-meta text-danger-text" role="alert">
      {dictation.problem.message}
      {#if dictation.problem.help}
        <a class="underline" href={DICTATION_DOCS} target="_blank" rel="noreferrer">How</a>
      {/if}
      {#if dictation.failed}
        <button type="button" class="underline" onclick={() => void dictation.retry()}>
          Try again
        </button>
      {/if}
    </p>
  {:else if cut}
    <p class="order-last basis-full text-meta text-warn-text" role="alert">
      The box is full: the end of what you said is left out.
    </p>
  {/if}
</div>
