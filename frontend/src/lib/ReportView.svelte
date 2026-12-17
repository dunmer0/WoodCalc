<script lang="ts">
  import { durationLabel, type MemberReport } from "./types";

  let { report }: { report: MemberReport } = $props();
  const fmt = (x: number) => (Math.abs(x) >= 1000 ? x.toFixed(0) : x.toPrecision(4));
</script>

<div class="report">
  <p>
    Durată: <b>{durationLabel(report.duration)}</b> · k<sub>mod</sub> = {report.strengths.k_mod} ·
    γ<sub>M</sub> = {report.strengths.gamma_m} ·
    <span class={report.ok ? "ok" : "bad"}>utilizare maximă {(report.max_utilization * 100).toFixed(1)}%</span>
  </p>
  <table>
    <thead><tr><th>Verificare</th><th>Referință</th><th>Valori</th><th>Utilizare</th></tr></thead>
    <tbody>
      {#each report.checks as c}
        <tr>
          <td>{c.title}</td>
          <td class="ref">{c.reference}</td>
          <td class="vals">{#each c.values as v}<span>{v.symbol} = {fmt(v.value)} {v.unit === "-" ? "" : v.unit}</span>{/each}</td>
          <td class={c.utilization <= 1 ? "ok" : "bad"}>
            <div class="bar"><div style="width:{Math.min(c.utilization, 1) * 100}%"></div></div>
            {(c.utilization * 100).toFixed(1)}%
          </td>
        </tr>
      {:else}
        <tr><td colspan="4">Nicio verificare (eforturi nule).</td></tr>
      {/each}
    </tbody>
  </table>
</div>
