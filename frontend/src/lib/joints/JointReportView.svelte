<script lang="ts">
  import Hint from "../ui/Hint.svelte";
  // Rezultatul unei îmbinări: mărimi, modurile Johansen, ipotezele cele mai defavorabile, note.
  import { durationLabel, fmtNum, pct, utilClass, type JointReport } from "../types";

  let { report, maxCases = 8 }: { report: JointReport; maxCases?: number } = $props();
  const worst = $derived(
    report.cases
      .map((c, i) => ({ c, i }))
      .sort((a, b) => b.c.utilization - a.c.utilization)
      .slice(0, maxCases),
  );
  const minMode = $derived(report.modes.reduce((m, x) => (x.value < m ? x.value : m), Infinity));
</script>

<div class="joint-report">
  <p class="small"><strong>{report.title}</strong> · {report.fasteners} tije · {report.shear_planes} {report.shear_planes === 1 ? "plan" : "planuri"} de forfecare pe tijă · utilizare <span class="mono {utilClass(report.max_utilization)}">{pct(report.max_utilization)}</span></p>
  <p class="mono small muted">
    {#each report.values as v, i}{i ? " · " : ""}{v.symbol} = {fmtNum(v.value, Math.abs(v.value) < 10 ? 2 : 1)}{v.unit ? ` ${v.unit}` : ""}{/each}
    · F<sub>v,Rk</sub> pe tijă = {fmtNum(report.f_v_rk)} kN · K<sub>ser</sub> îmbinare = {fmtNum(report.k_ser_joint)} kN/mm
  </p>
  <div class="cols">
    <table class="input mono small">
      <thead><tr><th>Mod (EC5)</th><th>F<sub>v,Rk</sub> / plan [kN]</th><th>Cedare</th></tr></thead>
      <tbody>
        {#each report.modes as m}
          <tr class:gov={m.value === minMode}><td>{m.name}</td><td>{fmtNum(m.value)}</td><td class="muted">{m.ductile ? "ductilă (tija)" : "lemnul"}</td></tr>
        {/each}
      </tbody>
    </table>
    <table class="input mono small">
      <thead><tr><th>Ipoteza</th><th>Durată</th><th>F tijă [kN]</th><th>α₁ / α₂</th><th>Utilizare</th></tr></thead>
      <tbody>
        {#each worst as { c, i }}
          <tr class:gov={i === report.governing}>
            <td>{c.name}</td><td class="muted">{durationLabel(c.duration)}</td><td>{fmtNum(c.f_max)}</td>
            <td>{fmtNum(c.alpha1, 0)}° / {fmtNum(c.alpha2, 0)}°</td><td class={utilClass(c.utilization)}>{pct(c.utilization)}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
  {#if report.cases.length > maxCases}<Hint>Se arată {maxCases} din {report.cases.length} ipoteze (cele mai defavorabile).</Hint>{/if}
  {#each report.notes as n}<Hint>{n}</Hint>{/each}
</div>

<style>
  .cols { display: flex; gap: 16px; flex-wrap: wrap; align-items: flex-start; }
  tr.gov td { background: #fff6e0; }
</style>
