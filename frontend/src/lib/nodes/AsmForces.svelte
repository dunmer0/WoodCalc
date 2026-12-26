<script lang="ts">
  // Rezultatele motorului 3D pentru o ipoteză: forțele pe tije și extrasul de plăci.
  import Hint from "../ui/Hint.svelte";
  import type { AssemblyReport } from "./assembly";
  import { fmtNum, pct, utilClass } from "../types";

  let { report, result, title, groupHead, groupLabel, notes = [], plasticHint = false }: {
    report: AssemblyReport;
    result: AssemblyReport["cases"][number];
    title: string;
    /** Capul coloanei care spune de cine ține tija și textul ei pentru grupul `g` */
    groupHead: string;
    groupLabel: (g: number) => string;
    notes?: string[];
    plasticHint?: boolean;
  } = $props();
</script>

<section class="panel">
  <h3>{title} · {result.name}</h3>
  <p class="small muted">
    Reacțiunea pe reazem: F = ({fmtNum(result.reaction[0])}; {fmtNum(result.reaction[1])}; {fmtNum(result.reaction[2])}) kN, M = ({fmtNum(result.reaction[3])}; {fmtNum(result.reaction[4])}; {fmtNum(result.reaction[5])}) kNm
    {#if result.fasteners.some((f) => f.plastic)} · {result.fasteners.filter((f) => f.plastic).length} tije plasticizate{/if}
    {#if result.mechanism}<span class="bad"> · piesele nu sunt ținute (mecanism)</span>{/if}
  </p>
  <table class="data">
    <thead><tr><th>Tija</th><th>{groupHead}</th><th>F<sub>lat</sub> [kN]</th><th>F<sub>ax</sub> [kN]</th><th>α [°]</th><th>F<sub>v,Rd</sub> [kN]</th><th>Utilizare</th></tr></thead>
    <tbody>
      {#each result.fasteners as f, i}
        <tr>
          <td class="mono">{i + 1}</td>
          <td>{groupLabel(f.group)}</td>
          <td class="mono">{fmtNum(f.f_lat)}</td>
          <td class="mono">{fmtNum(f.f_ax)}</td>
          <td class="mono">{fmtNum(f.alpha, 0)}</td>
          <td class="mono">{fmtNum(f.rd)}</td>
          <td class="mono {utilClass(f.utilization)}">{pct(f.utilization)}{f.plastic ? " ◆" : ""}</td>
        </tr>
      {/each}
    </tbody>
  </table>
  {#if plasticHint}<Hint>◆ = tijă ajunsă la F<sub>v,Rd</sub> (plasticizată); restul forței s-a redistribuit.</Hint>{/if}
</section>
<section class="panel">
  <h3>Extras plăci · {fmtNum(report.mass, 1)} kg</h3>
  <table class="data">
    <thead><tr><th>Placa</th><th>Buc.</th></tr></thead>
    <tbody>{#each report.items as it}<tr><td>{it.label}</td><td class="mono">{it.count}</td></tr>{/each}</tbody>
  </table>
  {#each [...notes, ...report.notes] as n}<Hint>{n}</Hint>{/each}
</section>

<style>
  table.data { width: 100%; border-collapse: collapse; font-size: 12px; }
  table.data th, table.data td { padding: 3px 6px; border-bottom: 1px solid var(--soft); text-align: left; }
</style>
