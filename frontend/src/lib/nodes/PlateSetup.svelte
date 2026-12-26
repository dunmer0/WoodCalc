<script lang="ts">
  // Alegerea plăcii metalice a unui nod: poziția (pe fețe / în mijloc), plăcuță perforată din
  // catalog sau placă croită, prinderea; apoi datele plăcuței perforate.
  import type { nodeUtils } from "./assembly";
  import { pct } from "../types";
  import type { NodeReport, NodeSpec } from "./nodes";
  import { applySetup, cutPlate, fitPlate, fixProblem, holeCount, passes, LBV_PLATES, LBV_STRIPS, PLATE_FIXES, PLATE_PLACES, setCatalogPlate, setupOf, type PlateSetup } from "./plateSetup";

  let { spec, report = null, utils }: { spec: NodeSpec; report?: NodeReport | null; utils: () => ReturnType<typeof nodeUtils> } = $props();
  const s = $derived(setupOf(spec)!);
  const pf = $derived(spec.plate?.perforated ?? null);
  const set = (x: Partial<PlateSetup>) => applySetup(spec, { ...s, ...x });
  const custom = $derived(!!pf && !LBV_PLATES.some((p) => p.model === pf.model));

  function choose(model: string) {
    const p = LBV_PLATES.find((x) => x.model === model);
    if (p) setCatalogPlate(spec.plate!, p);
    else cut(Number(model.slice(4)), 300);
  }
  const cut = (width: number, length: number) => setCatalogPlate(spec.plate!, cutPlate(width, length));
  let fitting = $state(false);
  let fitText = $state("");
  async function fit() {
    fitting = true;
    try {
      const { quick, full } = utils();
      const copy = $state.snapshot(spec) as NodeSpec;
      const r = await fitPlate(copy, quick, full);
      if (Number.isFinite(r.utilization) && spec.plate) spec.plate = copy.plate;
      fitText = passes(r.utilization)
        ? `${r.model}: cea mai mică plăcuță care ține eforturile (${pct(r.utilization)}).`
        : "Nicio plăcuță din catalog nu ține eforturile cu tijele alese. Alege o placă custom, mai groasă, sau alte tije.";
    } finally {
      fitting = false;
    }
  }
  function setAuto(on: boolean) {
    if (!pf) return;
    if (!on && report?.perforated) {
      pf.cx = Math.round(report.perforated.cx);
      pf.cy = Math.round(report.perforated.cy);
      pf.angle_deg = Math.round(report.perforated.angle_deg * 10) / 10;
    }
    pf.auto_place = on;
  }
  const used = $derived(spec.members.map((m, i) => `${m.name}: ${report?.bolts.filter((b) => b.member === i).length ?? 0}`).join(" · "));
</script>

<div class="ps">
  <div class="row"><span>Placa</span>
    <div role="group" aria-label="Poziția plăcii" class="segmented">
      {#each PLATE_PLACES as p}<button class:active={s.place === p.id} aria-pressed={s.place === p.id} onclick={() => set({ place: p.id })}>{p.label}</button>{/each}
    </div>
  </div>
  <div class="row"><span>Tipul plăcii</span>
    <div role="group" aria-label="Tipul plăcii" class="segmented">
      <button class:active={s.perforated} aria-pressed={s.perforated} disabled={s.place === "slot"} title={s.place === "slot" ? "Plăcuțele perforate se pun pe fețele pieselor" : "Plăcuță zincată gata găurită, din catalog"} onclick={() => set({ perforated: true })}>Perforată, din catalog</button>
      <button class:active={!s.perforated} aria-pressed={!s.perforated} title="Placă de orice grosime și formă, găurită după tijele alese" onclick={() => set({ perforated: false })}>Custom (mai groasă)</button>
    </div>
  </div>
  <div class="row"><span>Prinderea</span>
    <div role="group" aria-label="Prinderea plăcii" class="segmented">
      {#each PLATE_FIXES as f}
        {@const no = fixProblem(s, f.id)}
        <button class:active={s.fix === f.id} aria-pressed={s.fix === f.id} disabled={!!no} title={no ?? ""} onclick={() => set({ fix: f.id })}>{f.label}</button>
      {/each}
    </div>
  </div>
</div>

{#if pf}
  <div class="grid">
    <label><span>Plăcuța (Rothoblaas LBV)</span>
      <select value={custom ? `cut:${pf.width}` : pf.model} onchange={(e) => choose(e.currentTarget.value)}>
        <optgroup label="Plăci 2 mm">{#each LBV_PLATES.filter((p) => p.t === 2) as p}<option value={p.model}>{p.width}×{p.length}×2 · {holeCount(p)} găuri</option>{/each}</optgroup>
        <optgroup label="Plăci 1,5 mm">{#each LBV_PLATES.filter((p) => p.t !== 2) as p}<option value={p.model}>{p.width}×{p.length}×1,5 · {holeCount(p)} găuri</option>{/each}</optgroup>
        <optgroup label="Tăiate din foi de 1200 mm, 2 mm">{#each LBV_STRIPS as w}<option value="cut:{w}">lățime {w}</option>{/each}</optgroup>
      </select>
    </label>
    {#if custom}
      <label><span>Lungimea tăiată [mm] (din 20 în 20)</span><input type="number" min="40" max="1200" step="20" value={pf.length} onchange={(e) => cut(pf.width, Number(e.currentTarget.value))} /></label>
    {/if}
    <label class="inline" title="Programul caută poziția cu cele mai multe găuri pe fiecare piesă"><input type="checkbox" checked={pf.auto_place} onchange={(e) => setAuto(e.currentTarget.checked)} /> Poziție automată</label>
    {#if !pf.auto_place}
      <label><span>Centrul x, de la nod [mm]</span><input type="number" step="5" bind:value={pf.cx} /></label>
      <label><span>Centrul y, de la nod [mm]</span><input type="number" step="5" bind:value={pf.cy} /></label>
      <label><span>Direcția lungimii [°]</span><input type="number" step="5" bind:value={pf.angle_deg} /></label>
    {/if}
    <label><span>Distanța minimă la capăt [mm] (0 = EC5)</span><input type="number" min="0" step="5" bind:value={pf.a3_min} /></label>
    <label><span>Distanța minimă la margine [mm] (0 = EC5)</span><input type="number" min="0" step="5" bind:value={pf.a4_min} /></label>
    <label class="inline" title="Implicit se sar găurile care ar pune tijele mai aproape decât a1 / a2 din EC5"><input type="checkbox" bind:checked={pf.all_holes} /> Bate toate găurile de pe piesă</label>
  </div>
  <p class="small"><button class="small outline" disabled={fitting} onclick={fit}>{fitting ? "Caut…" : "Alege plăcuța după eforturi"}</button> {fitText}</p>
  <p class="small"><strong>Tije pe fiecare față:</strong> {used}. Stau în găurile plăcuței care cad pe piesă, deci rândurile și distanțele nu se mai dau de mână.</p>
{/if}

<style>
  .ps { display: flex; flex-direction: column; gap: 8px; margin: 8px 0 12px; }
  .row { display: flex; flex-wrap: wrap; gap: 6px 12px; align-items: center; }
  .row > span { width: 90px; font-size: 12px; color: var(--muted); }
  .segmented { flex-wrap: wrap; }
  .segmented button { margin: 0 !important; }
  .segmented button:disabled { opacity: 0.45; cursor: not-allowed; }
</style>
