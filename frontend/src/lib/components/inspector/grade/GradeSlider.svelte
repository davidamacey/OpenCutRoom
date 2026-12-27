<!-- A number of the grade: drawn while its slider moves, saved when it is let go. -->
<script lang="ts">
  import type { NumberSpec } from '#lib/inspector/numbers.js';
  import NumberField from '../NumberField.svelte';
  import type { GradeControls } from './types.js';

  let {
    label,
    range,
    value,
    write,
    edit,
    commit,
  }: {
    label: string;
    range: NumberSpec;
    value: number;
    write: (grade: GradeControls['grade'], value: number) => GradeControls['grade'];
  } & Pick<GradeControls, 'edit' | 'commit'> = $props();
</script>

<NumberField
  {label}
  {range}
  {value}
  oninput={(v) => edit((g) => write(g, v))}
  onchange={(v) => commit((g) => write(g, v), `Grade: ${label.toLowerCase()}`)}
/>
