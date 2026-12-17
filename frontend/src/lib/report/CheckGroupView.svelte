<script lang="ts">
  // Un grup de verificări în breviar: detaliat (relația din EC5, valorile, utilizarea) sau sumar (o linie pe verificare).
  import type { ReportLevel } from "../project.svelte";
  import { fmtNum, pct, utilClass, durationLabel } from "../types";
  import type { CheckGroup } from "./build";
  import { formulasFor, symbolHtml, symHtml } from "./formulas";

  let { group, level }: { group: CheckGroup; level: ReportLevel } = $props();
  const num = (x: number) => (Math.abs(x) >= 1000 ? fmtNum(x, 0) : Math.abs(x) >= 10 ? fmtNum(x, 1) : fmtNum(x, Math.abs(x) >= 1 ? 2 : 3));
  const st = $derived(group.report?.strengths);
</script>

<div class="cg">
  <h5>{group.title}</h5>
  {#if level === "detailed" && st}
    <p class="strengths">
      Durata {durationLabel(group.report!.duration).toLowerCase()}: k<sub>mod</sub> = {fmtNum(st.k_mod)} · γ<sub>M</sub> = {fmtNum(st.gamma_m)} ·
      f<sub>m,y,d</sub> = {num(st.f_m_y_d)} · f<sub>t,0,d</sub> = {num(st.f_t0_d)} · f<sub>c,0,d</sub> = {num(st.f_c0_d)} ·
      f<sub>c,90,d</sub> = {num(st.f_c90_d)} · f<sub>v,d</sub> = {num(st.f_v_d)} N/mm²
      <span class="muted">(f<sub>d</sub> = k<sub>mod</sub>·k<sub>h</sub>·k<sub>sys</sub>·f<sub>k</sub>/γ<sub>M</sub>)</span>
    </p>
  {/if}
  {#if !group.checks.length}
    <p class="muted">Nicio verificare (eforturi nule).</p>
  {:else if level === "detailed"}
    {#each group.checks as c}
      <div class="check">
        <div class="head">
          <span class="t">{c.title}</span>
          <span class="ref">{c.reference}</span>
          <span class="u {utilClass(c.utilization)}">η = {fmtNum(c.utilization, 3)} {c.utilization <= 1 + 1e-9 ? "≤ 1 ✓" : "> 1 ✗"}</span>
        </div>
        {#each formulasFor(c.reference) as f}<div class="formula">{@html symHtml(f)}</div>{/each}
        {#if c.values.length}
          <div class="vals">
            {#each c.values as v}<span>{@html symbolHtml(v.symbol)} = {num(v.value)}{v.unit && v.unit !== "-" ? ` ${v.unit}` : ""}</span>{/each}
          </div>
        {/if}
      </div>
    {/each}
  {:else}
    <table class="rt">
      <tbody>
        {#each group.checks as c}
          <tr><td>{c.title}</td><td class="ref">{c.reference}</td><td class="num {utilClass(c.utilization)}">{pct(c.utilization)}</td></tr>
        {/each}
      </tbody>
    </table>
  {/if}
</div>
