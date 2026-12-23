<!-- The words of the selected caption, and how captions look: for the whole video, one track or one caption. -->
<script lang="ts">
  import { CaptionStyle } from '@scarlet/timeline';
  import {
    captionTarget,
    captionTextOps,
    styleAt,
    styleOps,
    type StyleChange,
    type StyleScope,
  } from '#lib/inspector/captions.js';
  import type { Inspector } from '#lib/inspector/inspector.svelte.js';
  import { readableName } from '#lib/inspector/labels.js';
  import type { NumberSpec } from '#lib/inspector/numbers.js';
  import Segmented from '#lib/components/ui/Segmented.svelte';
  import ColorField from './ColorField.svelte';
  import NumberField from './NumberField.svelte';
  import Toggle from './Toggle.svelte';

  let { inspector }: { inspector: Inspector } = $props();

  let picked = $state<StyleScope>('video');

  const timeline = $derived(inspector.timeline.base);
  const target = $derived(
    timeline ? captionTarget(timeline, inspector.session.selectedClipIds) : null
  );
  const scope = $derived<StyleScope>(
    (picked === 'caption' && !target?.clip) || (picked === 'track' && !target?.track)
      ? 'video'
      : picked
  );
  const style = $derived(timeline && target ? styleAt(timeline, target, scope) : null);
  const caption = $derived(target?.clip);

  const weights = CaptionStyle.shape.fontWeight.unwrap().options;
  const aligns = CaptionStyle.shape.align.removeDefault().options;
  const highlights = CaptionStyle.shape.highlightStyle.unwrap().options;
  const animations = CaptionStyle.shape.animation.unwrap().options;

  const spec = (min: number, max: number, step: number, fallback: number): NumberSpec => ({
    min,
    max,
    step,
    fallback,
  });
  // Bounds from CaptionStyle in Scarlet's timelineSchema.ts.
  const size = spec(0.01, 0.2, 0.005, 0.05);
  const unit = spec(0, 1, 0.01, 0.85);
  const outline = spec(0, 12, 0.5, 0);

  function set(change: StyleChange) {
    void inspector.apply(
      (t) => styleOps(captionTarget(t, inspector.session.selectedClipIds), scope, change),
      'Set the caption style'
    );
  }
</script>

{#if target?.track && style}
  <div class="flex flex-col gap-3">
    {#if caption}
      <label>
        <span class="label">Words</span>
        <textarea
          class="input"
          rows="3"
          value={caption.text}
          onchange={(e) => {
            const text = e.currentTarget.value;
            void inspector.apply((t) => captionTextOps(t, caption.id, text), 'Edit a caption');
          }}></textarea>
      </label>
    {/if}
    <Segmented
      label="Style"
      showLabel
      value={scope}
      options={[
        { value: 'video', label: 'Whole video' },
        { value: 'track', label: 'This track' },
        { value: 'caption', label: 'This caption', disabled: !target.clip },
      ]}
      onchange={(v) => (picked = v as StyleScope)}
    />
    <label>
      <span class="label">Font</span>
      <input
        class="input"
        value={style.fontFamily}
        onchange={(e) => {
          const fontFamily = e.currentTarget.value.trim();
          if (fontFamily) set({ fontFamily });
        }}
      />
    </label>
    <label>
      <span class="label">Weight</span>
      <select
        class="select"
        value={style.fontWeight ?? 'normal'}
        onchange={(e) => set({ fontWeight: e.currentTarget.value as CaptionStyle['fontWeight'] })}
      >
        {#each weights as weight (weight)}
          <option value={weight}>{readableName(weight)}</option>
        {/each}
      </select>
    </label>
    <NumberField
      label="Size (of the video’s height)"
      range={size}
      value={style.fontSize}
      onchange={(fontSize) => set({ fontSize })}
    />
    <NumberField
      label="Height on screen (from the top)"
      range={unit}
      value={style.y}
      onchange={(y) => set({ y })}
    />
    <NumberField
      label="Width (of the video’s width)"
      range={unit}
      value={style.maxWidth}
      onchange={(maxWidth) => set({ maxWidth })}
    />
    <label>
      <span class="label">Align</span>
      <select
        class="select"
        value={style.align}
        onchange={(e) => set({ align: e.currentTarget.value as CaptionStyle['align'] })}
      >
        {#each aligns as align (align)}
          <option value={align}>{readableName(align)}</option>
        {/each}
      </select>
    </label>
    <ColorField
      label="Text colour"
      value={style.color}
      fallback="#ffffff"
      onchange={(color) => set({ color })}
    />
    <ColorField
      label="Background"
      value={style.backgroundColor}
      fallback="#000000"
      opacity
      onchange={(backgroundColor) => set({ backgroundColor })}
    />
    <NumberField
      label="Background corners"
      range={unit}
      value={style.borderRadius ?? 0.5}
      onchange={(borderRadius) => set({ borderRadius })}
    />
    <ColorField
      label="Outline colour"
      value={style.outlineColor}
      fallback="#000000"
      onchange={(outlineColor) => set({ outlineColor })}
    />
    <NumberField
      label="Outline width"
      range={outline}
      value={style.outlineWidth}
      onchange={(outlineWidth) => set({ outlineWidth })}
    />
    <div class="flex flex-wrap gap-x-4">
      <Toggle
        label="All capitals"
        checked={style.uppercase}
        onchange={(on) => set({ uppercase: on })}
      />
      <Toggle label="Shadow" checked={!!style.shadow} onchange={(shadow) => set({ shadow })} />
    </div>
    <ColorField
      label="Spoken word colour"
      value={style.highlightColor}
      fallback="#ffd60a"
      opacity
      onchange={(highlightColor) => set({ highlightColor })}
    />
    <label>
      <span class="label">Spoken word style</span>
      <select
        class="select"
        value={style.highlightStyle ?? 'color'}
        onchange={(e) =>
          set({ highlightStyle: e.currentTarget.value as CaptionStyle['highlightStyle'] })}
      >
        {#each highlights as item (item)}
          <option value={item}>{readableName(item)}</option>
        {/each}
      </select>
    </label>
    <label>
      <span class="label">Animation</span>
      <select
        class="select"
        value={style.animation ?? 'none'}
        onchange={(e) => set({ animation: e.currentTarget.value as CaptionStyle['animation'] })}
      >
        {#each animations as item (item)}
          <option value={item}>{readableName(item)}</option>
        {/each}
      </select>
    </label>
  </div>
{:else}
  <p class="text-meta text-fg-2">
    This video has no captions yet. Ask the assistant for them, or import a subtitle file in the
    timeline.
  </p>
{/if}
