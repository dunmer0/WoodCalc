<script lang="ts">
  // O îmbinare în breviar: alcătuirea, schița cotată, modurile Johansen, ipoteza determinantă.
  import JointSketch from "../joints/JointSketch.svelte";
  import type { ReportLevel } from "../project.svelte";
  import { durationLabel, fmtNum, pct, utilClass } from "../types";
  import { jointSpecText, type JointItem } from "./build";
  import CheckGroupView from "./CheckGroupView.svelte";
  import { symbolHtml, symHtml } from "./formulas";

  let { item, level, showSpec = true }: { item: JointItem; level: ReportLevel; showSpec?: boolean } = $props();
  const r = $derived(item.report);
  const gc = $derived(r.governing !== null ? r.cases[r.governing] : null);
  const minMode = $derived(r.modes.reduce((m, x) => (x.value < m ? x.value : m), Infinity));
  const worst = $derived([...r.cases].sort((a, b) => b.utilization - a.utilization).slice(0, 6));
</script>

<div class="block joint">
  <div class="block-head">
    <h4>{item.title}</h4>
    <span class="u {utilClass(r.max_utilization)}">{pct(r.max_utilization)}</span>
  </div>
  <p class="line">{item.description ? `${item.description} · ` : ""}{r.title} · {r.fasteners} tije · {r.shear_planes} {r.shear_planes === 1 ? "plan" : "planuri"} de forfecare{gc ? ` · determinantă: ${gc.name}` : ""}</p>
  {#if level === "detailed"}
    <div class="joint-grid">
      {#if item.spec}
        <div class="sketch"><JointSketch spec={item.spec} label={item.title} /></div>
      {/if}
      <div>
        {#if item.spec && showSpec}
          <table class="kv"><tbody>{#each jointSpecText(item.spec) as [k, v]}<tr><th>{k}</th><td>{@html symHtml(v)}</td></tr>{/each}</tbody></table>
        {/if}
        <p class="vals">
          {#each r.values as v}<span>{@html symbolHtml(v.symbol)} = {fmtNum(v.value, Math.abs(v.value) < 10 ? 2 : 1)}{v.unit ? ` ${v.unit}` : ""}</span>{/each}
          <span>F<sub>v,Rk</sub> / tijă = {fmtNum(r.f_v_rk)} kN</span><span>K<sub>ser</sub> îmbinare = {fmtNum(r.k_ser_joint)} kN/mm</span>
        </p>
      </div>
    </div>
    <div class="two">
      <table class="rt">
        <thead><tr><th>Mod de cedare (Johansen)</th><th class="num">F<sub>v,Rk</sub> / plan [kN]</th><th>Cedare</th></tr></thead>
        <tbody>{#each r.modes as m}<tr class:gov={m.value === minMode}><td>{m.name}</td><td class="num">{fmtNum(m.value)}</td><td>{m.ductile ? "ductilă" : "lemnul"}</td></tr>{/each}</tbody>
      </table>
      <table class="rt">
        <thead><tr><th>Ipoteza</th><th>Durata</th><th class="num">F tijă [kN]</th><th class="num">Utilizare</th></tr></thead>
        <tbody>{#each worst as c}<tr class:gov={c === gc}><td>{c.name}</td><td>{durationLabel(c.duration)}</td><td class="num">{fmtNum(c.f_max)}</td><td class="num {utilClass(c.utilization)}">{pct(c.utilization)}</td></tr>{/each}</tbody>
      </table>
    </div>
    {#if r.geometry.length}<CheckGroupView group={{ title: "Alcătuire (distanțe, grosimi)", checks: r.geometry }} level="summary" />{/if}
    {#if gc}<CheckGroupView group={{ title: `SLU · ${gc.name}`, checks: gc.checks }} {level} />{/if}
    {#each r.notes as n}<p class="note">{n}</p>{/each}
  {/if}
</div>
