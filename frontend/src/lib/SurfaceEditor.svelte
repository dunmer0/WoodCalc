<script lang="ts">
  // Încărcările și golurile unei suprafețe din structura 3D (în „Model 3D” și în „Date”).
  import { PANEL_KINDS, fmtNum, pct, utilClass, type Action } from "./types";
  import FastenerForm from "./FastenerForm.svelte";
  import type { PanelResult, Rect, Surface, SurfaceInfo, SurfaceLoad, SurfaceOpening } from "./structure3d";
  import Hint from "./Hint.svelte";

  let { surface: f, info, actions, plate = null }: { surface: Surface; info: SurfaceInfo | null; actions: Action[]; plate?: PanelResult | null } = $props();

  const LOAD_TYPES: { id: SurfaceLoad["type"]; label: string }[] = [
    { id: "area", label: "Permanentă / utilă [kN/m²], verticală" },
    { id: "snow", label: "Zăpadă din proiect (μ1 după pantă)" },
    { id: "wind", label: "Vânt din proiect, c_p" },
    { id: "normal", label: "Presiune normală [kN/m²]" },
    { id: "point", label: "Forță concentrată [kN], în jos" },
  ];
  const r2 = (x: number) => Math.round(x * 100) / 100;
  /** Un dreptunghi w×h în mijlocul suprafeței (cel mult cât ea) */
  function centred(w: number, h: number): Rect {
    const [W, H] = info?.size ?? [w, h];
    const [ww, hh] = [Math.min(w, W), Math.min(h, H)];
    return { x: r2((W - ww) / 2), y: r2((H - hh) / 2), w: r2(ww), h: r2(hh) };
  }
  function setType(li: number, t: SurfaceLoad["type"]) {
    const { action, zone } = f.loads[li];
    const z = zone ? { zone } : {};
    const c = centred(0, 0);
    f.loads[li] = t === "area" ? { type: t, action, value: 0.5, projected: false, ...z }
      : t === "snow" ? { type: t, action, factor: 1, ...z }
      : t === "wind" ? { type: t, action, cp: -0.6, ...z }
      : t === "point" ? { type: t, action, value: 1, x: c.x, y: c.y }
      : { type: t, action, value: 0.5, ...z };
  }
  function addOpening() {
    const o: SurfaceOpening = { name: `Gol ${(f.openings?.length ?? 0) + 1}`, ...centred(0.8, 1.2), glazed: false };
    f.openings = [...(f.openings ?? []), o];
  }
  const setBracing = (on: boolean) => {
    f.bracing = on
      ? { panel: { kind: "osb3", t: 12, rho_k: 600, fastener: { kind: "nail_ring", d: 2.8, length: 60, f_u: 600, predrilled: false } }, sides: 1, spacing: 150, sheet_b: 1.25, sheet_h: 2.5, rib_spacing: 0.625 }
      : null;
  };
  const outside = (r: Rect) => !!info && (r.x < -0.005 || r.y < -0.005 || r.x + r.w > info.size[0] + 0.005 || r.y + r.h > info.size[1] + 0.005);
</script>

{#snippet rect(r: Rect)}
  <span class="rect">
    <label>x <input class="num" type="number" step="0.1" bind:value={r.x} /></label>
    <label>y <input class="num" type="number" step="0.1" bind:value={r.y} /></label>
    <label>lățime <input class="num" type="number" step="0.1" min="0" bind:value={r.w} /></label>
    <label>înălțime <input class="num" type="number" step="0.1" min="0" bind:value={r.h} /></label>
    {#if outside(r)}<span class="warn small">iese din suprafață</span>{/if}
  </span>
{/snippet}

{#if info}<p class="muted small">Suprafața are {fmtNum(info.size[0])} m pe orizontală (x) și {fmtNum(info.size[1])} m pe pantă (y).{info.openings > 0 ? ` Goluri: ${fmtNum(info.openings)} m².` : ""}</p>{/if}
{#each f.loads as l, li}
  <div class="load">
    <select value={l.action} onchange={(e) => (l.action = Number(e.currentTarget.value))} aria-label="Acțiunea">{#each actions as a, ai}<option value={ai}>{a.name}</option>{/each}</select>
    <select value={l.type} onchange={(e) => setType(li, e.currentTarget.value as SurfaceLoad["type"])} aria-label="Tipul încărcării">{#each LOAD_TYPES as t}<option value={t.id}>{t.label}</option>{/each}</select>
    {#if l.type === "area"}
      <input class="num" type="number" step="0.05" bind:value={l.value} aria-label="Valoarea" /><label class="inline small"><input type="checkbox" bind:checked={l.projected} /> pe proiecție</label>
    {:else if l.type === "snow"}
      <label class="inline small">× <input class="num" type="number" step="0.1" bind:value={l.factor} aria-label="Factor zăpadă" /></label>
    {:else if l.type === "wind"}
      <label class="inline small">c_p <input class="num" type="number" step="0.1" bind:value={l.cp} /></label>
    {:else if l.type === "point"}
      <input class="num" type="number" step="0.1" bind:value={l.value} aria-label="Forța [kN]" />
      <span class="rect inline"><label>x <input class="num" type="number" step="0.1" bind:value={l.x} /></label><label>y <input class="num" type="number" step="0.1" bind:value={l.y} /></label></span>
    {:else}
      <input class="num" type="number" step="0.05" bind:value={l.value} aria-label="Presiunea" />
    {/if}
    {#if l.type !== "point"}<label class="inline small"><input type="checkbox" checked={!!l.zone} onchange={(e) => (l.zone = e.currentTarget.checked ? centred(1, 1) : null)} /> doar pe o zonă</label>{/if}
    <button class="ghost small" onclick={() => f.loads.splice(li, 1)} aria-label="Șterge încărcarea">✕</button>
    {#if l.type !== "point" && l.zone}{@render rect(l.zone)}{/if}
  </div>
{/each}
<button class="outline small" onclick={() => f.loads.push({ type: "area", action: 0, value: 0.5, projected: false })}>+ Încărcare pe suprafață</button>
{#each f.openings ?? [] as o, oi}
  <div class="load">
    <input bind:value={o.name} aria-label="Numele golului" />
    <label class="inline small"><input type="checkbox" bind:checked={o.glazed} /> cu fereastră (zăpada și vântul rămân)</label>
    <button class="ghost small" onclick={() => (f.openings = f.openings!.filter((_, k) => k !== oi))} aria-label="Șterge golul">✕</button>
    {@render rect(o)}
  </div>
{/each}
<button class="outline small" onclick={addOpening}>+ Gol (coș, fereastră)</button>
<Hint>x se măsoară pe orizontală și y în sus pe pantă, din colțul de jos al suprafeței (punctul marcat în 3D). Un gol scoate încărcările de pe el; cu fereastră scoate doar învelitoarea. O încărcare cu zonă se aplică pe toată zona, chiar peste un gol: așa pui greutatea ferestrei sau panourile solare. Forța concentrată se împarte la cele două bare vecine, după distanță. Golul nu taie barele: căpriorii întrerupți și jugul se desenează în model.</Hint>

<label class="inline small"><input type="checkbox" checked={!!f.bracing} onchange={(e) => setBracing(e.currentTarget.checked)} /> Placă OSB / placaj care contravântuiește structura</label>
{#if f.bracing}
  {@const b = f.bracing}
  <div class="plate">
    <label><span>Placa</span><select bind:value={b.panel.kind}>{#each PANEL_KINDS as k}<option value={k.id}>{k.label}</option>{/each}</select></label>
    <label><span>Grosime [mm]</span><input type="number" step="1" min="6" bind:value={b.panel.t} /></label>
    <label><span>Fețe placate</span><select bind:value={b.sides}><option value={1}>o față</option><option value={2}>ambele fețe</option></select></label>
    <label><span>Foaia: lățime × înălțime [m]</span><span class="two"><input type="number" step="0.05" min="0.3" bind:value={b.sheet_b} aria-label="Lățimea foii" /> × <input type="number" step="0.05" min="0.3" bind:value={b.sheet_h} aria-label="Înălțimea foii" /></span></label>
    <label><span>Tije pe margini, la [mm]</span><input type="number" step="10" min="20" bind:value={b.spacing} /></label>
    <label><span>Interax căpriori / montanți [m]</span><input type="number" step="0.025" min="0.1" bind:value={b.rib_spacing} /></label>
    <FastenerForm bind:fastener={b.panel.fastener} kinds={["nail_smooth", "nail_ring", "screw"]} />
  </div>
  {#if plate?.idle}<p class="warn small">Placa nu contravântuiește: {plate.idle}.</p>
  {:else if plate}
    <p class="small">Lunecare v = {fmtNum(plate.v_ed)} kN/m din {fmtNum(plate.v_rd)} kN/m · rigiditate {fmtNum(plate.gt, 0)} kN/m</p>
    <ul class="small checks">{#each plate.checks as c}<li><span>{c.title} <span class="muted">({c.reference})</span></span> <strong class={utilClass(c.utilization)}>{pct(c.utilization)}</strong></li>{/each}</ul>
  {/if}
  <Hint>Placa lucrează la forfecare în planul ei și e legată în nodurile conturului; compresiunile și întinderile rămân în barele de pe margini, deci conturul trebuie să fie din bare. Foile se consideră prinse pe tot conturul lor (la îmbinări, pe traverse). Barele de sub placă nu mai flambează în planul ei. La un perete cu ușă sau fereastră fă câte o suprafață plină pe fiecare parte a golului. Smulgerea de la capete o vezi la reacțiuni.</Hint>
{/if}

<style>
  .plate { display: grid; gap: 6px; margin: 6px 0; }
  .plate .two { display: inline-flex; gap: 4px; align-items: center; }
  .plate .two input { width: 64px; }
  .checks { list-style: none; padding: 0; margin: 4px 0; }
  .checks li { display: flex; justify-content: space-between; gap: 8px; }
  .load { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; margin-bottom: 8px; }
  .load select { min-width: 0; max-width: 100%; }
  .rect { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; flex-basis: 100%; font-size: 12px; }
  .rect label { display: inline-flex; gap: 4px; align-items: center; }
  .rect.inline { flex-basis: auto; }
  .num { width: 64px; }
  .warn { color: #b3261e; }
</style>
