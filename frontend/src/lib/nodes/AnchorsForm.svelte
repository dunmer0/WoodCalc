<script lang="ts">
  import Hint from "../ui/Hint.svelte";
  // Ancorele în beton ale unei plăci de bază: catalogul M12–M22, rezistența calculată după
  // SR EN 1992-4 sau dată din ETA, blocul de beton (margini), pozițiile.
  import { ANCHOR_PRODUCTS, ANCHOR_SIZES, ANCHOR_STEELS, anchorGrid, catalogAnchor, type Anchors } from "./shoe";

  let { anchors, origin = "axa piesei (originea plăcii de bază)", axes = "x y", fixedConcrete = false }: { anchors: Anchors; origin?: string; axes?: string; /** Betonul vine din altă parte (talpa de fundație): marginile nu se dau aici */ fixedConcrete?: boolean } = $props();

  let catKind = $state(0);
  let catSize = $state(16);
  let catSteel = $state("8.8");
  const product = $derived(ANCHOR_PRODUCTS[catKind] ?? ANCHOR_PRODUCTS[0]);
  const range = $derived(product.h_ef_range?.[catSize]);
  function applyCatalog() {
    const c = catalogAnchor(catKind, catSize, catSteel);
    anchors.label = c.label; anchors.d = c.d; anchors.design = c.design;
  }
  function setDesignMode(calc: boolean) {
    if (calc) anchors.design = catalogAnchor(catKind, anchors.d, catSteel).design;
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
    <select bind:value={catKind}>{#each ANCHOR_PRODUCTS as k, i}<option value={i}>{k.label}</option>{/each}</select>
  </label>
  <label><span>Diametru</span>
    <select bind:value={catSize}>{#each ANCHOR_SIZES as d}<option value={d} disabled={!product.sizes[d]}>M{d}{product.sizes[d] ? "" : " (nu e în ETA)"}</option>{/each}</select>
  </label>
  {#if product.kind === "bonded"}
    <label><span>Tija</span>
      <select bind:value={catSteel}>{#each ANCHOR_STEELS as st}<option value={st.label}>{st.label}</option>{/each}</select>
    </label>
  {/if}
  <button class="small" onclick={applyCatalog}>Pune ancora din catalog</button>
</div>
<Hint>Sursa: {product.source}.{#if range} h<sub>ef</sub> implicit 8·d; ETA admite {range[0]}–{range[1]} mm (h<sub>min</sub> se recalculează la „Pune ancora”).{/if}</Hint>
<div class="grid">
  <label><span>Denumire</span><input bind:value={anchors.label} /></label>
  <label><span>Diametru [mm]</span><input type="number" min="6" bind:value={anchors.d} /></label>
  <label><span>Betonul f<sub>ck</sub> [N/mm²]</span><input type="number" min="8" bind:value={anchors.f_ck} /></label>
</div>
{#if fixedConcrete}
  <!-- marginile vin din talpă -->
{:else if anchors.concrete}
  {@const cb = anchors.concrete}
  <div class="grid">
    <label><span>Grosimea betonului h [mm] (0 = masiv)</span><input type="number" min="0" step="10" bind:value={cb.h} /></label>
    <label><span>Margine x− [mm]</span><input type="number" min="0" step="10" bind:value={cb.edges[0]} /></label>
    <label><span>Margine x+ [mm]</span><input type="number" min="0" step="10" bind:value={cb.edges[1]} /></label>
    <label><span>Margine y− [mm]</span><input type="number" min="0" step="10" bind:value={cb.edges[2]} /></label>
    <label><span>Margine y+ [mm]</span><input type="number" min="0" step="10" bind:value={cb.edges[3]} /></label>
  </div>
  <Hint>Marginile se dau ca distanță de la {origin} până la fața betonului; 0 = departe. La o centură, de obicei marginile y± (lățimea centurii) și grosimea.</Hint>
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
      <label><span>N<sub>Rk,p</sub> smulgere, fisurat (ETA) [kN]</span><input type="number" min="0" step="0.5" bind:value={d.n_rk_p} /></label>
      <label><span>N<sub>Rk,p</sub> nefisurat (ETA; 0 = idem) [kN]</span><input type="number" min="0" step="0.5" bind:value={d.n_rk_p_ucr} /></label>
    {:else}
      <label><span>τ<sub>Rk</sub> aderență, fisurat (ETA) [N/mm²]</span><input type="number" min="0" step="0.5" bind:value={d.tau_rk} /></label>
      <label><span>τ<sub>Rk</sub> nefisurat (ETA; 0 = idem) [N/mm²]</span><input type="number" min="0" step="0.5" bind:value={d.tau_rk_ucr} /></label>
      <label><span>ψ<sup>0</sup><sub>sus</sub> lungă durată (ETA; 0 = nu se aplică)</span><input type="number" min="0" max="1" step="0.01" bind:value={d.psi0_sus} /></label>
      <label><span>α<sub>sus</sub> = N<sub>Ed,sus</sub> / N<sub>Ed</sub> (1 = toată întinderea e permanentă)</span><input type="number" min="0" max="1" step="0.05" value={d.alpha_sus ?? 1} oninput={(e) => (d.alpha_sus = Number(e.currentTarget.value))} /></label>
    {/if}
    <label><span>ψ<sub>c</sub> = (f<sub>ck</sub>/20)^e, e (ETA)</span><input type="number" min="0" max="1" step="0.1" bind:value={d.psi_c_exp} /></label>
    <label><span>N<sub>Rk,s</sub> (ETA; 0 = A<sub>s</sub>·f<sub>uk</sub>) [kN]</span><input type="number" min="0" step="0.1" bind:value={d.n_rk_s} /></label>
    <label><span>V<sub>Rk,s</sub> (ETA; 0 = k<sub>6</sub>·A<sub>s</sub>·f<sub>uk</sub>) [kN]</span><input type="number" min="0" step="0.1" bind:value={d.v_rk_s} /></label>
    <label><span>k<sub>8</sub> pryout (din ETA)</span><input type="number" min="1" step="0.5" bind:value={d.k8} /></label>
    <label><span>c<sub>cr,sp</sub> despicare (din ETA) [mm]</span><input type="number" min="0" step="5" bind:value={d.c_cr_sp} disabled={!!d.c_cr_sp_by_h} /></label>
    <label class="inline"><input type="checkbox" bind:checked={d.c_cr_sp_by_h} /> c<sub>cr,sp</sub> după h (regula ETA a chimicelor)</label>
    <label><span>h<sub>min</sub> (din ETA) [mm]</span><input type="number" min="0" step="10" bind:value={d.h_min} /></label>
  </div>
  <Hint>Se calculează oțelul (A<sub>s</sub>·f<sub>uk</sub>), conul de beton (k<sub>1</sub>·√f<sub>ck</sub>·h<sub>ef</sub><sup>1,5</sup>), smulgerea / aderența din ETA și pryout-ul, pe tot grupul, cu marginile betonului: conul, despicarea (dacă dai c<sub>cr,sp</sub>), pryout-ul și cedarea marginii la forfecare. Valorile din catalog sunt cele din ETA-ul produsului (sursa e scrisă mai sus și în raport); la alt produs completează-le din ETA-ul lui.{#if d.source} <b>Sursa:</b> {d.source}.{/if}</Hint>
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
