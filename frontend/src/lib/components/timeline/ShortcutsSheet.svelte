<!--
  Every key the editor takes, read from the same tables that handle them, and changing them: press a command's button,
  then the key.
-->
<script lang="ts">
  import Modal from '#lib/components/Modal.svelte';
  import Kbd from '#lib/components/ui/Kbd.svelte';
  import { comboOf, formatKey } from '#lib/keys.js';
  import {
    applyPreset,
    presetNow,
    PRESETS,
    rebind,
    resetAll,
    resetKey,
    shortcutGroups,
    type ShortcutItem,
  } from '#lib/timeline/shortcutGroups.js';

  let { onclose }: { onclose: () => void } = $props();

  /** The command waiting for its key. */
  let waiting = $state<string | null>(null);
  let problem = $state<string | null>(null);

  const groups = $derived(shortcutGroups());

  function wait(item: ShortcutItem) {
    waiting = waiting === item.id ? null : item.id;
    problem = null;
  }

  /** Before anything else hears it, so the key being set does nothing and Escape does not close the sheet. */
  function onkeydown(e: KeyboardEvent) {
    if (waiting === null) return;
    const combo = comboOf(e);
    // Tab still moves focus.
    if (!combo || combo.endsWith('tab')) return;
    e.preventDefault();
    e.stopPropagation();
    if (combo !== 'escape') problem = rebind(waiting, combo);
    waiting = null;
  }
</script>

<svelte:window onkeydowncapture={onkeydown} />

<Modal title="Keyboard shortcuts" wide {onclose}>
  <div class="mb-3 flex flex-wrap items-end gap-2">
    <label>
      <span class="label">Keys</span>
      <select
        class="select"
        value={presetNow()}
        onchange={(e) => {
          applyPreset(e.currentTarget.value);
          waiting = problem = null;
        }}
      >
        {#each PRESETS as preset (preset.id)}
          <option value={preset.id}>{preset.name}</option>
        {/each}
        <option value="custom" disabled>Changed</option>
      </select>
    </label>
    <button
      type="button"
      class="btn-sm"
      disabled={presetNow() === 'default'}
      onclick={() => {
        resetAll();
        waiting = problem = null;
      }}
    >
      Reset all
    </button>
  </div>
  {#if problem}
    <p role="alert" class="mb-2 text-meta text-danger">{problem}</p>
  {/if}
  <div class="grid gap-4 sm:grid-cols-2">
    {#each groups as group (group.title)}
      <section aria-label={group.title}>
        <h3 class="mb-1 text-meta font-semibold text-fg-2">{group.title}</h3>
        <dl class="flex flex-col gap-1">
          {#each group.items as item (item.id)}
            <div class="flex items-center justify-between gap-3">
              <dt class="text-meta">{item.label}</dt>
              <dd class="flex shrink-0 items-center gap-1">
                {#if waiting === item.id}
                  <span role="status" class="text-meta text-accent">Press a key, or Esc</span>
                {:else}
                  {#each item.keys as combo (combo)}<Kbd {combo} />{/each}
                  <span class="sr-only">{item.keys.map(formatKey).join(', ')}</span>
                {/if}
                {#if !item.fixed}
                  <button
                    type="button"
                    class="btn-sm btn-ghost"
                    aria-label="Change the key for {item.label}"
                    aria-pressed={waiting === item.id}
                    onclick={() => wait(item)}
                  >
                    Change
                  </button>
                {/if}
                {#if item.changed}
                  <button
                    type="button"
                    class="btn-sm btn-ghost"
                    aria-label="Reset the key for {item.label}"
                    onclick={() => (problem = resetKey(item.id))}
                  >
                    Reset
                  </button>
                {/if}
              </dd>
            </div>
          {/each}
        </dl>
      </section>
    {/each}
  </div>
  <p class="mt-4 text-caption text-fg-3">
    Changed keys are kept in this browser. The timeline's keys work anywhere but in a text field;
    Delete and Enter in the media bin or the review act there, not on the timeline. Drag a file from
    the media bin onto a track to overwrite there; hold Ctrl or Cmd to insert. Hold Alt as you press
    a linked clip to select, move or trim that side alone; right-click a clip to link, unlink or
    detach its sound.
  </p>
</Modal>
