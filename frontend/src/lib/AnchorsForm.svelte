<script lang="ts">
  // Ancorele în beton ale unei plăci de bază: catalogul M12–M22, rezistența calculată după
  // SR EN 1992-4 sau dată din ETA, blocul de beton (margini), pozițiile.
  import { ANCHOR_KINDS, ANCHOR_SIZES, ANCHOR_STEELS, anchorGrid, catalogAnchor, type Anchors } from "./shoe";

  let { anchors, origin = "axa piesei (originea plăcii de bază)", axes = "x y" }: { anchors: Anchors; origin?: string; axes?: string } = $props();

  let catKind = $state(0);
  let catSize = $state(16);
  function applyCatalog() {
    const c = catalogAnchor(catKind, catSize);
    anchors.label = c.label; anchors.d = c.d; anchors.design = c.design;
  }
  function setDesignMode(calc: boolean) {
    if (calc) anchors.design = catalogAnchor(0, anchors.d).design;
    else { anchors.design = null; if (!anchors.n_rd) anchors.n_rd = 10; if (!anchors.v_rd) anchors.v_rd = 10; }
  }
  const anchorSteel = $derived(ANCHOR_STEELS.find((x) => x.f_uk === anchors.design?.f_uk && x.f_yk === anchors.design?.f_yk)?.label ?? "");
  function setAnchorSteel(label: string) {
    const st = ANCHOR_STEELS.find((x) => x.label === label);
    const d = anchors.design;
    if (st && d) { d.f_uk = st.f_uk; d.f_yk = st.f_yk; }
  }
  let grid = $state({ nx: 2, ny: 2, sx: 280, sy: 280 });
  function applyGrid() {
    anchors.positions = anchorGrid(grid.nx, grid.ny, grid.sx, grid.sy);
  }
  const anchorText = $derived(anchors.positions.map((p) => `${Math.round(p[0])} ${Math.round(p[1])}`).join("\n"));
  function applyAnchorText(text: string) {
    anchors.positions = text
      .split(/\n|;/)
      .map((l) => l.trim().split(/[\s,]+/).map(Number))
      .filter((a) => a.length >= 2 && a.every((x) => Number.isFinite(x)))
      .map((a) => [a[0], a[1]]);
  }
</script>

<div class="grid">
  <label><span>Din catalog</span>
    <select bind:value={catKind}>{#each ANCHOR_KINDS as k, i}<option value={i}>{k.label}</option>{/each}</select>
  </label>
  <label><span>Diametru</span>
    <select bind:value={catSize}>{#each ANCHOR_SIZES as d}<option value={d}>M{d}</option>{/each}</select>
  </label>
  <button class="small" onclick={applyCatalog}>Pune ancora din catalog</button>
</div>
<div class="grid">
  <label><span>Denumire</span><input bind:value={anchors.label} /></label>
  <label><span>Diametru [mm]</span><input type="number" min="6" bind:value={anchors.d} /></label>
  <label><span>Betonul f<sub>ck</sub> [N/mm²]</span><input type="number" min="8" bind:value={anchors.f_ck} /></label>
</div>
{#if anchors.concrete}
  {@const cb = anchors.concrete}
  <div class="grid">
    <label><span>Grosimea betonului h [mm] (0 = masiv)</span><input type="number" min="0" step="10" bind:value={cb.h} /></label>
    <label><span>Margine x− [mm]</span><input type="number" min="0" step="10" bind:value={cb.edges[0]} /></label>
    <label><span>Margine x+ [mm]</span><input type="number" min="0" step="10" bind:value={cb.edges[1]} /></label>
    <label><span>Margine y− [mm]</span><input type="number" min="0" step="10" bind:value={cb.edges[2]} /></label>
    <label><span>Margine y+ [mm]</span><input type="number" min="0" step="10" bind:value={cb.edges[3]} /></label>
  </div>
  <p class="hint">Marginile se dau ca distanță de la {origin} până la fața betonului; 0 = departe. La o centură, de obicei marginile y± (lățimea centurii) și grosimea.</p>
{:else}
  <button class="small" onclick={() => (anchors.concrete = { h: 0, edges: [0, 0, 0, 0] })}>Dă marginile betonului</button>
{/if}
<div role="group" aria-label="Rezistența ancorei" class="segmented">
  <button class:active={!!anchors.design} aria-pressed={!!anchors.design} onclick={() => setDesignMode(true)}>Calculată (SR EN 1992-4)</button>
  <button class:active={!anchors.design} aria-pressed={!anchors.design} onclick={() => setDesignMode(false)}>N<sub>Rd</sub> / V<sub>Rd</sub> direct din ETA</button>
</div>
{#if anchors.design}
  {@const d = anchors.design}
  <div class="grid">
    <label><span>Tipul</span>
      <select bind:value={d.kind}><option value="expansion">mecanică cu expansiune</option><option value="bonded">chimică (tijă în rășină)</option></select>
    </label>
    <label><span>h<sub>ef</sub> (din ETA) [mm]</span><input type="number" min="20" step="5" bind:value={d.h_ef} /></label>
    <label><span>Oțel</span>
      <select value={anchorSteel} onchange={(e) => setAnchorSteel(e.currentTarget.value)}>
        {#each ANCHOR_STEELS as st}<option value={st.label}>{st.label}</option>{/each}
        {#if !anchorSteel}<option value="">fuk {d.f_uk} / fyk {d.f_yk}</option>{/if}
      </select>
    </label>
    <label class="inline"><input type="checkbox" bind:checked={d.cracked} /> Beton fisurat</label>
    <label><span>γ<sub>inst</sub> (din ETA)</span><input type="number" min="1" max="1.4" step="0.1" bind:value={d.gamma_inst} /></label>
    {#if d.kind === "expansion"}
      <label><span>N<sub>Rk,p</sub> smulgere (din ETA) [kN]</span><input type="number" min="0" step="0.5" bind:value={d.n_rk_p} /></label>
    {:else}
      <label><span>τ<sub>Rk</sub> aderență (din ETA) [N/mm²]</span><input type="number" min="0" step="0.5" bind:value={d.tau_rk} /></label>
    {/if}
    <label><span>k<sub>8</sub> pryout (din ETA)</span><input type="number" min="1" step="0.5" bind:value={d.k8} /></label>
    <label><span>c<sub>cr,sp</sub> despicare (din ETA) [mm]</span><input type="number" min="0" step="5" bind:value={d.c_cr_sp} /></label>
    <label><span>h<sub>min</sub> (din ETA) [mm]</span><input type="number" min="0" step="10" bind:value={d.h_min} /></label>
  </div>
  <p class="hint">Se calculează oțelul (A<sub>s</sub>·f<sub>uk</sub>), conul de beton (k<sub>1</sub>·√f<sub>ck</sub>·h<sub>ef</sub><sup>1,5</sup>), smulgerea / aderența din ETA și pryout-ul, pe tot grupul, cu marginile betonului: conul, despicarea (dacă dai c<sub>cr,sp</sub>), pryout-ul și cedarea marginii la forfecare. h<sub>ef</sub> implicit din catalog e orientativ: ia-l din ETA-ul produsului, la fel N<sub>Rk,p</sub> / τ<sub>Rk</sub>.</p>
{:else}
  <div class="grid">
    <label><span>N<sub>Rd</sub> pe ancoră (ETA) [kN]</span><input type="number" min="0" step="0.1" bind:value={anchors.n_rd} /></label>
    <label><span>V<sub>Rd</sub> pe ancoră (ETA) [kN]</span><input type="number" min="0" step="0.1" bind:value={anchors.v_rd} /></label>
  </div>
{/if}
<div class="grid">
  <label><span>Grilă: pe x</span><input type="number" min="1" max="6" bind:value={grid.nx} /></label>
  <label><span>pe y</span><input type="number" min="1" max="6" bind:value={grid.ny} /></label>
  <label><span>s<sub>x</sub> [mm]</span><input type="number" min="0" bind:value={grid.sx} /></label>
  <label><span>s<sub>y</sub> [mm]</span><input type="number" min="0" bind:value={grid.sy} /></label>
  <button class="small" onclick={applyGrid}>Pune ancorele în grilă</button>
</div>
<label><span>Pozițiile ancorelor {axes} [mm], câte una pe rând</span>
  <textarea rows="4" class="mono" value={anchorText} onchange={(e) => applyAnchorText(e.currentTarget.value)}></textarea>
</label>

<style>
  textarea { width: 100%; font-size: 12px; }
</style>
