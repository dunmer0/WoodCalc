<script lang="ts" generics="T extends string">
  // Șirul de file din capul unei pagini sau al unui dialog (Rezultate / Date / …).
  let { tabs, value = $bindable() }: { tabs: { id: T; label: string }[]; value: T } = $props();
</script>

<div role="tablist" class="tabs">
  {#each tabs as t}
    <button role="tab" aria-selected={value === t.id} class:active={value === t.id} onclick={() => (value = t.id)}>{t.label}</button>
  {/each}
</div>
