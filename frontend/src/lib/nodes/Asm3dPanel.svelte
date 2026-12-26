<script lang="ts">
  import Hint from "../ui/Hint.svelte";
  // Rezultatul motorului 3D (plăci shell, lemn FE) pentru un nod din model sau un papuc:
  // vederea WebGL, ipoteza afișată, forțele pe tije și extrasul de plăci.
  import AssemblyDrawing from "./AssemblyDrawing.svelte";
  import type { AssemblyReport, AssemblySpec } from "./assembly";
  import { fmtNum, pct, utilClass } from "../types";

  let { spec, report, caseIdx = $bindable(null), notes = [] }: { spec: AssemblySpec; report: AssemblyReport; caseIdx?: number | null; notes?: string[] } = $props();
  const shown = $derived(caseIdx ?? report.governing ?? 0);
  const result = $derived(report.cases[shown] ?? null);
</script>

<figure class="panel">
  <figcaption class="muted small">Calculul 3D: plăcile de oțel în element finit shell, lemnul din jurul tijelor în element finit ortotrop. Rotește cu mouse-ul; culorile arată tensiunile în ipoteza afișată.</figcaption>
  <AssemblyDrawing {spec} {report} {result} selected={null} />
  {#if report.cases.length}
    <div class="grid">
      <label><span>Ipoteza afișată</span>
        <select value={caseIdx ?? -1} onchange={(e) => { const v = Number(e.currentTarget.value); caseIdx = v < 0 ? null : v; }}>
          <option value={-1}>Determinantă ({report.governing !== null ? report.cases[report.governing].name : "—"})</option>
          {#each report.cases as c, i}<option value={i}>{c.name} · {pct(c.utilization)}</option>{/each}
        </select>
      </label>
    </div>
  {/if}
</figure>

{#if result}
  <section class="panel">
    <h3>Forțele pe tije (3D) · {result.name}</h3>
    <p class="small muted">
      Reacțiunea pe reazem: F = ({fmtNum(result.reaction[0])}; {fmtNum(result.reaction[1])}; {fmtNum(result.reaction[2])}) kN, M = ({fmtNum(result.reaction[3])}; {fmtNum(result.reaction[4])}; {fmtNum(result.reaction[5])}) kNm
      {#if result.fasteners.some((f) => f.plastic)} · {result.fasteners.filter((f) => f.plastic).length} tije plasticizate{/if}
      {#if result.mechanism}<span class="bad"> · piesele nu sunt ținute (mecanism)</span>{/if}
    </p>
    <table class="data">
      <thead><tr><th>Tija</th><th>Piesa</th><th>F<sub>lat</sub> [kN]</th><th>F<sub>ax</sub> [kN]</th><th>α [°]</th><th>F<sub>v,Rd</sub> [kN]</th><th>Utilizare</th></tr></thead>
      <tbody>
        {#each result.fasteners as f, i}
          <tr>
            <td class="mono">{i + 1}</td>
            <td>{spec.members[spec.groups[f.group]?.member]?.name ?? f.group + 1}</td>
            <td class="mono">{fmtNum(f.f_lat)}</td>
            <td class="mono">{fmtNum(f.f_ax)}</td>
            <td class="mono">{fmtNum(f.alpha, 0)}</td>
            <td class="mono">{fmtNum(f.rd)}</td>
            <td class="mono {utilClass(f.utilization)}">{pct(f.utilization)}{f.plastic ? " ◆" : ""}</td>
          </tr>
        {/each}
      </tbody>
    </table>
    <Hint>◆ = tijă ajunsă la F<sub>v,Rd</sub> (plasticizată); restul forței s-a redistribuit.</Hint>
  </section>
  <section class="panel">
    <h3>Extras plăci · {fmtNum(report.mass, 1)} kg</h3>
    <table class="data">
      <thead><tr><th>Placa</th><th>Buc.</th></tr></thead>
      <tbody>{#each report.items as it}<tr><td>{it.label}</td><td class="mono">{it.count}</td></tr>{/each}</tbody>
    </table>
    {#each [...notes, ...report.notes] as n}<Hint>{n}</Hint>{/each}
  </section>
{/if}

<style>
  table.data { width: 100%; border-collapse: collapse; font-size: 12px; }
  table.data th, table.data td { padding: 3px 6px; border-bottom: 1px solid var(--soft); text-align: left; }
</style>
