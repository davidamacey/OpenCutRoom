<!-- A title's words, how long it lasts and, for our templates, its font and colours. -->
<script lang="ts">
  import type { TitleValues } from '#lib/titles/page.js';
  import type { TitleSource } from '#lib/titles/source.js';
  import { GENERIC_FONTS, isFontName, type TitleLook } from '#lib/titles/templates.js';

  let {
    source,
    values = $bindable(),
    look = $bindable(),
    seconds = $bindable(),
  }: {
    source: TitleSource;
    values: TitleValues;
    look: TitleLook;
    seconds: number;
  } = $props();

  /** The font list shows "Another font" once it is chosen, before a name is typed. */
  let other = $state(false);
  const named = $derived(!GENERIC_FONTS.includes(look.font));
  const unusable = $derived(named && look.font !== '' && !isFontName(look.font));

  function pickFont(value: string) {
    other = value === 'other';
    look = { ...look, font: other ? '' : value };
  }
</script>

{#each source.fields as field (field.name)}
  <label>
    <span class="label">{field.label}</span>
    {#if field.lines}
      <textarea
        class="input min-h-20 py-2"
        maxlength="4000"
        value={values[field.name] ?? ''}
        oninput={(e) => (values = { ...values, [field.name]: e.currentTarget.value })}></textarea>
    {:else}
      <input
        class="input"
        maxlength="200"
        value={values[field.name] ?? ''}
        oninput={(e) => (values = { ...values, [field.name]: e.currentTarget.value })}
      />
    {/if}
  </label>
{/each}

<label>
  <span class="label">Seconds</span>
  <input
    type="number"
    class="input"
    min="0.5"
    max="120"
    step="0.5"
    value={seconds}
    oninput={(e) => (seconds = Number(e.currentTarget.value))}
  />
</label>

{#if source.template}
  <label>
    <span class="label">Font</span>
    <select
      class="select"
      value={other || named ? 'other' : look.font}
      onchange={(e) => pickFont(e.currentTarget.value)}
    >
      <option value="sans-serif">Sans serif</option>
      <option value="serif">Serif</option>
      <option value="monospace">Monospace</option>
      <option value="other">Another font</option>
    </select>
  </label>
  {#if other || named}
    <label>
      <span class="label">Font name</span>
      <input
        class="input"
        maxlength="64"
        value={look.font}
        aria-invalid={unusable}
        oninput={(e) => (look = { ...look, font: e.currentTarget.value })}
      />
    </label>
    {#if unusable}
      <p class="text-meta text-warn-text">
        A font name has letters, numbers, spaces and hyphens. Sans serif is used instead.
      </p>
    {/if}
  {/if}
  <div class="grid grid-cols-2 gap-2">
    <label>
      <span class="label">Text colour</span>
      <input
        type="color"
        class="input h-10"
        value={look.color}
        oninput={(e) => (look = { ...look, color: e.currentTarget.value })}
      />
    </label>
    <label>
      <span class="label">Accent colour</span>
      <input
        type="color"
        class="input h-10"
        value={look.accent}
        oninput={(e) => (look = { ...look, accent: e.currentTarget.value })}
      />
    </label>
  </div>
{/if}
