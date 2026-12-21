<script lang="ts">
  // Legătura unui capăt de bară: rigidă, articulată sau semi-rigidă (arcuri în axele locale).
  import Hint from "./Hint.svelte";
  import type { EndSprings, SBar } from "./structure3d";

  let { bar, end, node }: { bar: SBar; end: "i" | "j"; node: number } = $props();

  const key = $derived(end === "i" ? "end_i" : "end_j") as "end_i" | "end_j";
  const hingeKey = $derived(end === "i" ? "hinge_i" : "hinge_j") as "hinge_i" | "hinge_j";
  const springs = $derived<EndSprings>(bar[key] ?? {});
  const hasSprings = $derived(Object.values(springs).some((v) => v !== null && v !== undefined));
  const mode = $derived(bar[hingeKey] ? "hinge" : hasSprings ? "semi" : "rigid");

  function setMode(m: string) {
    if (m === "rigid") { bar[hingeKey] = false; bar[key] = {}; }
    else if (m === "hinge") { bar[hingeKey] = true; bar[key] = { ux: springs.ux ?? null }; }
    else { bar[hingeKey] = false; bar[key] = { ry: 100, rz: 100, ux: springs.ux ?? null }; }
  }
  function set(d: keyof EndSprings, v: string) {
    const x = v.trim() === "" ? null : Number(v.replace(",", "."));
    bar[key] = { ...springs, [d]: x !== null && Number.isFinite(x) ? Math.max(0, x) : null };
  }

  // estimare din tije (EC5 7.1, Tabel 7.1: Kser = ρm^1,5·d/23 pe tijă și plan de forfecare)
  let n = $state(4), d = $state(12), rho = $state(420), r = $state(80), planes = $state(2);
  const kser = $derived((Math.pow(rho, 1.5) * d) / 23); // N/mm
  const kRot = $derived((n * planes * kser * r * r) / 1e6); // kNm/rad
  const kAx = $derived((n * planes * kser) / 1000); // kN/mm
</script>

<div class="end">
  <label class="row"><span>La nodul {node}</span>
    <select value={mode} onchange={(e) => setMode(e.currentTarget.value)}>
      <option value="rigid">rigidă (continuă)</option>
      <option value="hinge">articulată</option>
      <option value="semi">semi-rigidă (arcuri)</option>
    </select>
  </label>
  {#if mode === "semi"}
    <div class="xyz">
      <label title="Rotire în planul lui h (My)"><span>k ry [kNm/rad]</span><input type="number" min="0" step="10" value={springs.ry ?? ""} placeholder="rigid" onchange={(e) => set("ry", e.currentTarget.value)} /></label>
      <label title="Rotire în planul lui b (Mz)"><span>k rz [kNm/rad]</span><input type="number" min="0" step="10" value={springs.rz ?? ""} placeholder="rigid" onchange={(e) => set("rz", e.currentTarget.value)} /></label>
      <label title="Torsiune (Mx)"><span>k rx [kNm/rad]</span><input type="number" min="0" step="10" value={springs.rx ?? ""} placeholder="rigid" onchange={(e) => set("rx", e.currentTarget.value)} /></label>
    </div>
  {/if}
  {#if mode !== "rigid"}
    <div class="xyz">
      <label title="Lunecarea îmbinării în lungul barei (n·Kser); gol = fără lunecare"><span>lunecare axială [kN/mm]</span><input type="number" min="0" step="1" value={springs.ux ?? ""} placeholder="fără" onchange={(e) => set("ux", e.currentTarget.value)} /></label>
    </div>
  {/if}
  {#if mode === "semi"}
    <details class="est">
      <summary class="small">Estimează din tije (buloane, dornuri)</summary>
      <div class="xyz">
        <label><span>tije n</span><input type="number" min="1" step="1" bind:value={n} /></label>
        <label><span>d [mm]</span><input type="number" min="4" step="1" bind:value={d} /></label>
        <label><span>plane forfecare</span><input type="number" min="1" max="4" step="1" bind:value={planes} /></label>
        <label><span>ρm [kg/m³]</span><input type="number" min="200" step="10" bind:value={rho} /></label>
        <label><span>r mediu [mm]</span><input type="number" min="0" step="5" bind:value={r} /></label>
      </div>
      <p class="muted small">Kser = {Math.round(kser)} N/mm pe tijă și plan · k rot = {kRot.toFixed(1)} kNm/rad · lunecare {kAx.toFixed(1)} kN/mm</p>
      <button class="outline small" onclick={() => (bar[key] = { ...springs, ry: Math.round(kRot * 10) / 10, rz: Math.round(kRot * 10) / 10, ux: Math.round(kAx * 10) / 10 })}>Folosește valorile</button>
      <Hint>Kser din EC5 Tabel 7.1 (dornuri, buloane fără joc): ρm^1,5·d/23 pe tijă și plan de forfecare; la oțel–lemn se poate dubla (7.1(3)). Rigiditatea la rotire Σ Kser·r², cu r distanța de la centrul grupului la fiecare tijă (aici aceeași pentru toate). Se introduc valorile de serviciu (Kser): calculul ia Kser la săgeți și Ku = 2/3·Kser la SLU (EC5 2.2.2), pentru eforturi.</Hint>
    </details>
  {/if}
</div>

<style>
  .end { display: flex; flex-direction: column; gap: 4px; margin-bottom: 6px; }
  .row { display: flex; gap: 8px; align-items: center; }
  .row span { min-width: 80px; }
  .est summary { cursor: pointer; }
</style>
