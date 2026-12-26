<script lang="ts">
  import Hint from "../ui/Hint.svelte";
  import { fmtNum, type WallAnalysis } from "../types";
  import { baseCsv, downloadCsv } from "./wallBase";

  let { analysis, name }: { analysis: WallAnalysis; name: string } = $props();
  const b = $derived(analysis.base);
  const hasUp = $derived(!!b?.actions.some((r) => Math.abs(r.n - r.n_uplift) > 1e-9));
  const hasH = $derived(!!b?.actions.some((r) => Math.abs(r.v) > 1e-9));
  const hasW = $derived(!!b?.actions.some((r) => Math.abs(r.w) > 1e-9));
  const dash = (x: number, d = 2) => (Math.abs(x) > 1e-9 ? fmtNum(x, d) : "–");
</script>

{#if b}
  <div class="base-head">
    <h4>Reacțiuni la bază (pentru fundații)</h4>
    <button class="small outline" onclick={() => downloadCsv(`Reacțiuni ${name}.csv`, baseCsv([{ name, analysis }]))}>Export CSV</button>
  </div>
  <Hint>Caracteristice, pe acțiuni, la nivelul tălpii inferioare (L = {fmtNum(b.length)} m). N e uniform pe lungime, în jos.</Hint>
  <table class="input mono small">
    <thead><tr><th>Acțiune</th><th>N [kN/m]</th>{#if hasUp}<th>N↑ ridicare [kN/m]</th>{/if}{#if hasH}<th>V în plan [kN]</th><th>M răsturnare [kNm]</th>{/if}{#if hasW}<th>w ⊥ perete [kN/m]</th>{/if}</tr></thead>
    <tbody>
      {#each b.actions as r}
        <tr><td>{analysis.actions[r.action]?.name}</td><td>{dash(r.n)}</td>{#if hasUp}<td>{dash(r.n_uplift)}</td>{/if}{#if hasH}<td>{dash(r.v)}</td><td>{dash(r.m)}</td>{/if}{#if hasW}<td>{dash(r.w, 3)}</td>{/if}</tr>
      {/each}
    </tbody>
  </table>
  {#if b.points.length}
    <table class="input mono small">
      <thead><tr><th>Forță concentrată</th><th>x [m]</th>{#each analysis.actions as a}<th>{a.name} [kN]</th>{/each}</tr></thead>
      <tbody>
        {#each b.points as p}<tr><td>{p.name}</td><td>{fmtNum(p.x)}</td>{#each p.values as v}<td>{dash(v)}</td>{/each}</tr>{/each}
      </tbody>
    </table>
  {/if}
  {#if b.anchors.length}
    <table class="input mono small">
      <thead><tr><th>Ancoraj (±T la capete)</th><th>capete [m]</th>{#each analysis.actions as a, i}{#if b.anchors.some((g) => Math.abs(g.t[i]) > 1e-9)}<th>{a.name} [kN]</th>{/if}{/each}</tr></thead>
      <tbody>
        {#each b.anchors as g}
          <tr><td>{g.label}{g.count > 1 ? ` ×${g.count}` : ""}</td><td>{g.x1 != null && g.x2 != null ? `${fmtNum(g.x1)} / ${fmtNum(g.x2)}` : "–"}</td>{#each g.t as t, i}{#if b.anchors.some((x) => Math.abs(x.t[i]) > 1e-9)}<td>±{fmtNum(t)}</td>{/if}{/each}</tr>
        {/each}
      </tbody>
    </table>
  {/if}
  {#if b.envelopes.length}
    <table class="input mono small">
      <thead><tr><th>Grupare</th><th>Extrem</th><th>N [kN/m]</th>{#if hasH}<th>V [kN]</th><th>M [kNm]</th>{/if}{#if hasW}<th>w [kN/m]</th>{/if}<th>Combinația</th></tr></thead>
      <tbody>
        {#each b.envelopes as e}
          <tr><td>{e.group}</td><td>{e.extreme}</td><td>{fmtNum(e.n)}</td>{#if hasH}<td>{dash(e.v)}</td><td>{dash(e.m)}</td>{/if}{#if hasW}<td>{dash(e.w, 3)}</td>{/if}<td class="combo">{e.combination}</td></tr>
        {/each}
      </tbody>
    </table>
  {/if}
  {#each b.notes as n}<Hint>{n}</Hint>{/each}
{/if}

<style>
  .base-head { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .combo { font-family: inherit; white-space: normal; }
</style>
