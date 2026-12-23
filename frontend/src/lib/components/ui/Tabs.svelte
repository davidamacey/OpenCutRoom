<!--
  In-page tabs with the ARIA tablist keyboard pattern (arrows, Home, End), trimmed from
  Cropwright's Tabs. The panel is the caller's: give it `id="{idPrefix}-panel"`.
  https://www.w3.org/WAI/ARIA/apg/patterns/tabs/
-->
<script lang="ts">
  export interface TabItem {
    id: string;
    label: string;
    count?: number;
    /** The count waits for the reader: drawn in the accent colour. */
    attention?: boolean;
  }

  let {
    items,
    value,
    label,
    idPrefix,
    onselect,
  }: {
    items: TabItem[];
    value: string;
    label: string;
    idPrefix: string;
    onselect: (id: string) => void;
  } = $props();

  function onkeydown(e: KeyboardEvent) {
    const at = items.findIndex((i) => i.id === value);
    const next = {
      ArrowRight: (at + 1) % items.length,
      ArrowLeft: (at - 1 + items.length) % items.length,
      Home: 0,
      End: items.length - 1,
    }[e.key];
    if (next === undefined) return;
    e.preventDefault();
    const id = items[next].id;
    onselect(id);
    const host = e.currentTarget as HTMLElement;
    queueMicrotask(() => host.querySelector<HTMLElement>(`[data-tab="${id}"]`)?.focus());
  }
</script>

<div
  class="flex flex-wrap border-b border-line"
  role="tablist"
  aria-label={label}
  tabindex="-1"
  {onkeydown}
>
  {#each items as item (item.id)}
    <button
      type="button"
      role="tab"
      id="{idPrefix}-tab-{item.id}"
      data-tab={item.id}
      aria-selected={item.id === value}
      aria-controls="{idPrefix}-panel"
      tabindex={item.id === value ? 0 : -1}
      class="inline-flex min-h-11 shrink-0 items-center gap-1 border-b-2 px-2 text-control whitespace-nowrap md:min-h-9 {item.id ===
      value
        ? 'border-accent text-fg-1'
        : 'border-transparent text-fg-2 hover:text-fg-1'}"
      onclick={() => onselect(item.id)}
    >
      {item.label}
      {#if item.count !== undefined}
        <span
          class={['text-caption tabular-nums', item.attention ? 'chip chip-accent' : 'text-fg-3']}
        >
          {item.count}
        </span>
      {/if}
    </button>
  {/each}
</div>
