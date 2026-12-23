<!--
  The bar between the editor's upper panels and the timeline: drag it, or focus it and use the arrow keys, Home and
  End, to give the timeline more or less of the height. The WAI-ARIA window splitter pattern; the kit has none.
  https://www.w3.org/WAI/ARIA/apg/patterns/windowsplitter/
-->
<script lang="ts">
  let {
    value = $bindable(),
    min,
    max,
    area,
    label,
    controls,
  }: {
    /** The share of `area`'s height below the bar, in percent. */
    value: number;
    min: number;
    max: number;
    /** The box the bar divides, measured while dragging. */
    area: HTMLElement | undefined;
    label: string;
    controls: string;
  } = $props();

  const STEP = 5;
  let dragging = $state(false);

  const clamp = (n: number) => Math.round(Math.max(min, Math.min(max, n)));

  function onpointerdown(e: PointerEvent) {
    if (e.button !== 0) return;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    dragging = true;
    e.preventDefault();
  }

  function onpointermove(e: PointerEvent) {
    if (!dragging || !area) return;
    const box = area.getBoundingClientRect();
    if (box.height > 0) value = clamp(((box.bottom - e.clientY) / box.height) * 100);
  }

  function onkeydown(e: KeyboardEvent) {
    const next = {
      ArrowUp: value + STEP,
      ArrowDown: value - STEP,
      Home: max,
      End: min,
    }[e.key];
    if (next === undefined) return;
    value = clamp(next);
    e.preventDefault();
  }

  function onpointerup() {
    dragging = false;
  }

  /**
   * Focus and listeners are set here: Svelte's a11y checks take every separator for a static element, but one that
   * can be focused is a widget (https://www.w3.org/TR/wai-aria-1.2/#separator).
   */
  function handlers(node: HTMLElement) {
    node.tabIndex = 0;
    const listeners = [
      ['pointerdown', onpointerdown],
      ['pointermove', onpointermove],
      ['pointerup', onpointerup],
      ['pointercancel', onpointerup],
      ['keydown', onkeydown],
    ] as const;
    for (const [type, listener] of listeners)
      node.addEventListener(type, listener as EventListener);
    return () => {
      for (const [type, listener] of listeners)
        node.removeEventListener(type, listener as EventListener);
    };
  }
</script>

<div
  role="separator"
  aria-orientation="horizontal"
  aria-label={label}
  aria-controls={controls}
  aria-valuenow={value}
  aria-valuemin={min}
  aria-valuemax={max}
  class="group flex h-2 cursor-row-resize touch-none items-center justify-center focus-visible:outline-none"
  {@attach handlers}
>
  <span
    class={[
      'h-0.5 w-12 rounded-chip group-hover:bg-accent group-focus-visible:bg-accent',
      dragging ? 'bg-accent' : 'bg-line-strong',
    ]}
  ></span>
</div>
