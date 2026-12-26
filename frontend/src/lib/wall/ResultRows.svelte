<script lang="ts">
  // Lista elementelor și verificărilor unui perete sau planșeu: ce trece, ce nu, și rândul ales.
  import { pct, utilClass } from "../types";
  import type { Row } from "./wallResults";

  let { rows, ok, maxUtilization, active, onselect }: { rows: Row[]; ok: boolean; maxUtilization: number; active: string | null; onselect: (key: string) => void } = $props();
</script>

{#if ok}<p class="ok small">Toate verificările trec (utilizarea maximă {pct(maxUtilization)}).</p>
{:else}<p class="bad">Nu trec: {#each rows.filter((r) => r.util > 1 + 1e-9) as r, k}{k ? ", " : ""}<button class="link" onclick={() => onselect(r.key)}>{r.name} ({pct(r.util)})</button>{/each}</p>{/if}
<table class="input wall-rows small">
  <thead><tr><th>Element / verificare</th><th>Model</th><th>Combinația determinantă</th><th>Utilizare</th></tr></thead>
  <tbody>
    {#each rows as r}
      <tr class:active={active === r.key}>
        <td><button class="link" onclick={() => onselect(r.key)}>{r.name}</button></td>
        <td class="muted">{r.description}</td>
        <td class="muted mono">{r.combo}</td>
        <td class="mono {utilClass(r.util)}">{pct(r.util)}</td>
      </tr>
    {/each}
  </tbody>
</table>

<style>
  .wall-rows tr.active td { background: #eef4fb; }
</style>
