<script lang="ts">
  import { durationLabel, fmtNum, pct, utilClass, type ComboAnalysis } from "../types";

  let { combos, governing, selected = $bindable() }: { combos: ComboAnalysis[]; governing: number | null; selected: number | null } = $props();
</script>

<table class="combos">
  <thead><tr><th>Combinație SLU</th><th>Durată · k<sub>mod</sub></th><th>x [m]</th><th>N</th><th>M</th><th>V</th><th>Utilizare</th></tr></thead>
  <tbody>
    {#each combos as c, i}
      <tr class:governing={i === governing} class:sel={i === selected}>
        <td><button class="link" onclick={() => (selected = i)}>{c.combination.name}{i === governing ? " ★" : ""}</button></td>
        <td>{durationLabel(c.combination.duration)} · {c.report.strengths.k_mod}</td>
        <td class="mono">{fmtNum(c.governing_x)}</td>
        <td class="mono">{fmtNum(c.governing_n)}</td>
        <td class="mono">{fmtNum(c.governing_m)}</td>
        <td class="mono">{fmtNum(c.governing_v)}</td>
        <td class="mono {utilClass(c.report.max_utilization)}">{pct(c.report.max_utilization)}</td>
      </tr>
    {/each}
  </tbody>
</table>
