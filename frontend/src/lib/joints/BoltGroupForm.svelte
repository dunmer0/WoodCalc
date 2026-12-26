<script lang="ts">
  import FastenerForm from "./FastenerForm.svelte";
  import type { BoltGroup, FastenerKind } from "../types";

  let { group = $bindable(), kinds = null }: { group: BoltGroup; kinds?: FastenerKind[] | null } = $props();
</script>

<FastenerForm bind:fastener={group.fastener} {kinds} />
<div class="grid">
  <label><span>Rânduri</span><input type="number" min="1" max="10" bind:value={group.rows} /></label>
  <label><span>Tije pe rând</span><input type="number" min="1" max="20" bind:value={group.per_row} /></label>
  <label><span>a<sub>1</sub> [mm]</span><input type="number" min="0" bind:value={group.a1} /></label>
  <label><span>a<sub>2</sub> [mm]</span><input type="number" min="0" bind:value={group.a2} /></label>
  <label><span>a<sub>3</sub> până la capăt [mm]</span><input type="number" min="0" bind:value={group.a3} /></label>
</div>
