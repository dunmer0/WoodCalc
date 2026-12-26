<script lang="ts">
  // Zăpada aglomerată pe un element (CR 1-1-3 5.3, 5.5, 6.1), ca ipoteză de zăpadă în plus.
  import { fmtNum, type ElementSnowDrift, type SnowDriftDetail } from "../types";

  let { drift = $bindable(), slope, detail = null, ends = ["capătul din stânga (x = 0)", "capătul din dreapta"], span = "lungimea elementului" }: {
    drift: ElementSnowDrift | null | undefined; slope: number; detail?: SnowDriftDetail | null;
    /** Numele celor două capete ale elementului */ ends?: [string, string];
    span?: string;
  } = $props();

  type Kind = "" | "valley" | "building" | "parapet";
  const kind = $derived<Kind>(!drift ? "" : drift.cause.type === "valley" ? "valley" : drift.cause.obstacle.type);
  function setKind(k: Kind) {
    const at_end = drift?.at_end ?? false;
    const h = drift?.cause.type === "obstacle" ? drift.cause.h : 2;
    drift = !k ? null
      : k === "valley" ? { cause: { type: "valley", other_slope_deg: null }, at_end }
      : { cause: { type: "obstacle", h, b2: null, obstacle: k === "building" ? { type: "building", b1: 8, slope_deg: 0 } : { type: "parapet" } }, at_end };
  }
</script>

<div class="grid">
  <label><span>Zăpadă aglomerată (CR 1-1-3)</span>
    <select value={kind} onchange={(e) => setKind(e.currentTarget.value as Kind)}>
      <option value="">fără</option>
      <option value="valley">dolie între două ape (5.3)</option>
      <option value="building">lângă o construcție mai înaltă (5.5)</option>
      <option value="parapet">lângă un parapet sau atic (6.1)</option>
    </select>
  </label>
  {#if drift}{@const c = drift.cause}
    <label><span>{c.type === "valley" ? "Dolia" : "Obstacolul"} e la</span>
      <select value={drift.at_end ? "end" : "start"} onchange={(e) => (drift!.at_end = e.currentTarget.value === "end")}>
        <option value="start">{ends[0]}</option><option value="end">{ends[1]}</option>
      </select>
    </label>
    {#if c.type === "valley"}
      <label><span>Panta apei vecine [°] (gol = aceeași)</span><input type="number" step="1" min="0" max="75" placeholder={String(slope)} bind:value={c.other_slope_deg} /></label>
    {:else}
      <label><span>Diferența de nivel h [m]</span><input type="number" step="0.1" min="0" bind:value={c.h} /></label>
      <label><span>Lățimea acoperișului de jos b<sub>2</sub> [m] (gol = {span})</span><input type="number" step="0.5" min="0" bind:value={c.b2} /></label>
      {#if c.obstacle.type === "building"}
        <label><span>Lățimea construcției înalte b<sub>1</sub> [m]</span><input type="number" step="0.5" min="0" bind:value={c.obstacle.b1} /></label>
        <label><span>Panta acoperișului ei spre element [°]</span><input type="number" step="1" min="0" max="75" bind:value={c.obstacle.slope_deg} /></label>
      {/if}
    {/if}
  {/if}
</div>
{#if drift && detail}
  <p class="hint mono">
    Ipoteză separată „S (aglomerată)”, care nu se adună cu zăpada neaglomerată:
    μ = {fmtNum(detail.mu_near)} la {drift.cause.type === "valley" ? "dolie" : "obstacol"} → {fmtNum(detail.mu_far)}{#if detail.mu_s !== null && detail.mu_w !== null} (μ<sub>s</sub> = {fmtNum(detail.mu_s)} · μ<sub>w</sub> = {fmtNum(detail.mu_w)}){/if}
    · l<sub>s</sub> = {fmtNum(detail.length)} m · q = {fmtNum(detail.q_near)} → {fmtNum(detail.q_far)} kN/m
  </p>
{/if}
