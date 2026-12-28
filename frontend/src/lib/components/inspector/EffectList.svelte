<!--
  The switchable effects of one kind, sound or picture. Effects the inspector does not set here, such as a grade the
  assistant made, are listed so they can be taken off.
-->
<script lang="ts">
  import { SOUND_EFFECTS, type Effect } from '@scarlet/timeline';
  import { defaults, findEffect, paramValue, type EffectDef } from '#lib/inspector/effects.js';
  import type { Inspector } from '#lib/inspector/inspector.svelte.js';
  import { keyable } from '#lib/inspector/ops.js';
  import type { LookClip } from '#lib/inspector/targets.js';
  import ColorField from './ColorField.svelte';
  import EqBands from './EqBands.svelte';
  import KeyedParam from './KeyedParam.svelte';
  import NumberField from './NumberField.svelte';
  import Toggle from './Toggle.svelte';

  let {
    effects,
    defs,
    sound,
    setElsewhere,
    onset,
    keying,
  }: {
    effects: readonly Effect[];
    defs: readonly EffectDef[];
    sound: boolean;
    /** Types that have a control of their own. */
    setElsewhere: readonly string[];
    onset: (type: string, change: Record<string, unknown> | null) => void;
    /** Given for a clip's own effects, whose settings the engine can move over the clip. */
    keying?: { inspector: Inspector; clip: LookClip };
  } = $props();

  const offered = $derived(
    defs.filter((def) => !def.whenSet || effects.some((e) => e.type === def.type))
  );
  const others = $derived([
    ...new Set(
      effects
        .map((e) => e.type)
        .filter(
          (type) =>
            SOUND_EFFECTS.has(type) === sound &&
            !setElsewhere.includes(type) &&
            !defs.some((d) => d.type === type)
        )
    ),
  ]);

  // Switching an effect back on keeps the settings it had.
  const switched = (def: EffectDef, on: boolean) =>
    onset(def.type, on ? (effects.some((e) => e.type === def.type) ? {} : defaults(def)) : null);
</script>

{#each offered as def (def.type)}
  {const effect = $derived(findEffect(effects, def.type))}
  <div class="flex flex-col gap-1" data-effect={def.type}>
    <Toggle label={def.label} checked={!!effect} onchange={(on) => switched(def, on)} />
    {#if effect}
      <div class="flex flex-col gap-2 pl-6">
        {#each def.colors ?? [] as color (color.key)}
          <ColorField
            label={color.label}
            value={typeof effect.params[color.key] === 'string'
              ? String(effect.params[color.key])
              : undefined}
            fallback={color.fallback.toLowerCase()}
            onchange={(v) => onset(def.type, { [color.key]: v })}
          />
        {/each}
        {#each def.params as param (param.key)}
          {#if param.optional}
            <Toggle
              label="Set {param.label}"
              checked={effect.params[param.key] !== undefined}
              onchange={(on) => onset(def.type, { [param.key]: on ? param.fallback : undefined })}
            />
          {/if}
          {#if keying && keyable(def.type, param.key)}
            <KeyedParam {...keying} {def} {effect} {param} {onset} />
          {:else if !param.optional || effect.params[param.key] !== undefined}
            <NumberField
              label={param.label}
              range={param}
              value={paramValue(effect, param)}
              onchange={(v) => onset(def.type, { [param.key]: v })}
            />
          {/if}
        {/each}
        {#if def.type === 'eq'}
          <EqBands {effect} onchange={(change) => onset(def.type, change)} />
        {/if}
        {#if def.note}<p class="text-meta text-fg-3">{def.note}</p>{/if}
      </div>
    {/if}
  </div>
{/each}
{#each others as type (type)}
  <div class="flex items-center justify-between gap-2 text-control">
    <span class="min-w-0 truncate">{type}</span>
    <button type="button" class="btn-sm" onclick={() => onset(type, null)}>Remove</button>
  </div>
{/each}
