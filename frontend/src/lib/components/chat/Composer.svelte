<!--
  The message box, with the `/` skill menu: the ARIA combobox-with-listbox pattern on a textarea. Send during a
  dictation ends it, waits for the words and sends them with the draft.
-->
<script lang="ts">
  import { tick } from 'svelte';
  import type { Skill } from '@scarlet/shared';
  import { filterSkills, insertCommand, skillEntries, skillTokenAt } from '#lib/chat/skillMenu.js';
  import { engineError } from '#lib/engine/client.js';
  import DictateButton from './DictateButton.svelte';

  let {
    skills,
    placeholder,
    sendLabel,
    disabled,
    to = '',
    onsend,
    ondictate,
  }: {
    skills: Skill[];
    placeholder: string;
    sendLabel: string;
    /** Why nothing can be sent now, if so. */
    disabled: boolean;
    /** Names where a message goes now. A Send that waits for spoken words is dropped when this changes meanwhile. */
    to?: string;
    /** Resolves once the message is taken; a rejection keeps the draft. */
    onsend: (text: string) => Promise<void>;
    /** Dictation starts, maybe from a key while this box is out of sight. */
    ondictate?: () => void;
  } = $props();

  const id = $props.id();
  let draft = $state('');
  let caret = $state(0);
  let index = $state(0);
  let dismissed = $state(false);
  let focused = $state(false);
  let sending = $state(false);
  let dictating = $state(false);
  let recording = $state(false);
  /** Send was pressed during a recording, and its words are not in yet. */
  let waiting = $state(false);
  let dictate = $state<DictateButton>();
  let error = $state<string | null>(null);
  let box = $state<HTMLTextAreaElement>();

  const entries = $derived(skillEntries(skills));
  const token = $derived(skillTokenAt(draft, caret));
  const matches = $derived(token ? filterSkills(entries, draft.slice(token.start + 1, caret)) : []);
  const open = $derived(focused && !dismissed && matches.length > 0);
  const active = $derived(Math.min(index, matches.length - 1));

  const track = () => {
    caret = box?.selectionStart ?? 0;
  };

  async function choose(name: string) {
    if (!token) return;
    const next = insertCommand(draft, token, name);
    draft = next.text;
    caret = next.caret;
    await tick();
    box?.focus();
    box?.setSelectionRange(next.caret, next.caret);
  }

  async function send() {
    if (sending || waiting || disabled) return;
    // Words still being spoken belong to this message.
    if (!dictating) return post();
    if (!recording || !dictate) return;
    const [pressed, destination] = [draft, to];
    waiting = true;
    const before = await dictate.finish();
    waiting = false;
    // Not when the words did not arrive, or the text or its destination changed while they were on their way.
    if (before === pressed && to === destination) await post();
  }

  async function post() {
    const text = draft.trim();
    if (!text || sending || disabled) return;
    const sent = draft;
    sending = true;
    error = null;
    try {
      await onsend(text);
      // Text typed while it was on its way is the next message.
      if (draft === sent) {
        draft = '';
        caret = 0;
      }
    } catch (e) {
      error = engineError(e);
    } finally {
      sending = false;
    }
  }

  function onkeydown(e: KeyboardEvent) {
    // 229: the Enter that ends a composition, which Safari sends after the composition's end.
    // https://developer.mozilla.org/en-US/docs/Web/API/Element/keydown_event#keydown_events_with_ime
    if (e.isComposing || e.keyCode === 229) return;
    if (open) {
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        const step = e.key === 'ArrowDown' ? 1 : -1;
        index = (active + step + matches.length) % matches.length;
        return;
      }
      if (e.key === 'Tab' || (e.key === 'Enter' && !e.shiftKey)) {
        e.preventDefault();
        void choose(matches[active].name);
        return;
      }
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        dismissed = true;
        return;
      }
    }
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      void send();
    }
  }
</script>

<div class="relative flex flex-col gap-2">
  {#if open}
    <ul
      id="{id}-skills"
      role="listbox"
      aria-label="Skills"
      class="absolute bottom-full left-0 z-30 mb-1 max-h-64 w-full overflow-y-auto rounded-card border border-line bg-surface-3 py-1 shadow-e3"
    >
      {#each matches as entry, i (entry.name)}
        <li
          id="{id}-skill-{entry.name}"
          role="option"
          aria-selected={i === active}
          class="cursor-pointer px-3 py-1.5 {i === active ? 'bg-accent-soft' : ''}"
          onpointerdown={(e) => {
            e.preventDefault();
            void choose(entry.name);
          }}
        >
          <span class="text-body">/{entry.name}</span>
          <span class="block truncate text-meta text-fg-2">{entry.description}</span>
        </li>
      {/each}
    </ul>
  {/if}
  <textarea
    bind:this={box}
    bind:value={draft}
    class="input resize-none"
    rows="3"
    {placeholder}
    aria-label={placeholder}
    role="combobox"
    aria-expanded={open}
    aria-controls="{id}-skills"
    aria-autocomplete="list"
    aria-activedescendant={open ? `${id}-skill-${matches[active].name}` : undefined}
    oninput={() => {
      dismissed = false;
      index = 0;
      error = null;
      track();
    }}
    onkeyup={track}
    onclick={track}
    onfocus={() => (focused = true)}
    onblur={() => (focused = false)}
    {onkeydown}></textarea>
  {#if error}<p class="text-meta text-danger-text" role="alert">{error}</p>{/if}
  <div class="flex flex-wrap items-center gap-2">
    <span class="mr-auto text-caption text-fg-3">Type / for skills</span>
    <DictateButton
      bind:this={dictate}
      {box}
      main
      onstart={ondictate}
      bind:active={dictating}
      bind:recording
    />
    <button
      type="button"
      class="btn-sm btn-primary"
      disabled={disabled || sending || waiting || (dictating ? !recording : !draft.trim())}
      onclick={() => void send()}
    >
      {sending ? 'Sending' : sendLabel}
    </button>
  </div>
</div>
