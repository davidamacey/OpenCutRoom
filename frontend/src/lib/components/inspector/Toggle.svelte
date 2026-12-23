<!-- A labelled checkbox with a finger-sized row. -->
<script lang="ts">
  let {
    label,
    checked,
    onchange,
    disabled = false,
  }: {
    label: string;
    checked: boolean;
    onchange: (checked: boolean) => void;
    disabled?: boolean;
  } = $props();
</script>

<label class="flex min-h-11 items-center gap-2 text-control md:min-h-8">
  <input type="checkbox" {checked} {disabled} onchange={(e) => onchange(e.currentTarget.checked)} />
  {label}
</label>
