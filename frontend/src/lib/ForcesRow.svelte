<script lang="ts">
  import type { DesignForces } from "./types";
  let { forces = $bindable() }: { forces: DesignForces } = $props();
</script>

<td><input type="number" step="0.1" bind:value={forces.n} /></td>
<td><input type="number" step="0.1" bind:value={forces.m_y} /></td>
<td><input type="number" step="0.1" bind:value={forces.m_z} /></td>
<td><input type="number" step="0.1" bind:value={forces.v_z} /></td>
<td><input type="number" step="0.1" bind:value={forces.v_y} /></td>
