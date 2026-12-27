<!-- The AI models OpenCutRoom's features can use, with each one's licence and the credit its publisher asks for. -->
<script lang="ts">
  import { AI_MODELS, TERMS } from './aiModels.js';
</script>

<section id="ai-model-licences" class="scroll-mt-4" aria-labelledby="ai-model-licences-heading">
  <h3 id="ai-model-licences-heading" class="label">Model licences</h3>
  <p class="mb-2 text-meta text-fg-3">
    OpenCutRoom ships none of these. They run in the services you connect, which may offer only some
    of them, or others: the Hearth card and the Narrate dialog show the licence each service states.
    The licence page is what counts, and some models are not open source. The language model behind
    the assistant is the one you choose, under its provider's terms.
  </p>
  {#each AI_MODELS as group (group.use)}
    <h4 class="mt-2 text-control font-semibold">{group.use}</h4>
    <ul class="flex flex-col gap-2">
      {#each group.models as model (model.name)}
        <li class="text-body break-words">
          {model.name}
          <span class="text-fg-3">({model.by}):</span>
          <a
            class="text-accent-text hover:underline"
            href={model.href}
            target="_blank"
            rel="noopener noreferrer"
          >
            {model.licence}
          </a>.
          <span class={model.terms === 'restricted' ? 'text-danger-text' : 'text-fg-2'}>
            {TERMS[model.terms]}.
          </span>
          {#if model.note}<span class="text-fg-2">{model.note}</span>{/if}
          {#if model.credit}<span class="block text-meta text-fg-2">{model.credit}</span>{/if}
        </li>
      {/each}
    </ul>
  {/each}
</section>
