<script lang="ts">
  // Încărcările și golurile unei suprafețe din structura 3D (în „Model 3D” și în „Date”).
  import { PANEL_KINDS, fmtNum, pct, utilClass, type Action } from "../types";
  import FastenerForm from "../joints/FastenerForm.svelte";
  import { groupLabel, type OpeningFrame, type PanelResult, type Rect, type StructureSpec, type SurfaceInfo, type SurfaceLoad, type SurfaceOpening } from "./structure3d";
  import { addOpening, editOpening, nextOpeningName, removeOpening, surfaceFrame } from "./openingFrame";
  import Hint from "../ui/Hint.svelte";
  import { defaultSheathingPanel } from "../project.svelte";

  let { spec, index, info, actions, plate = null, onchange }: { spec: StructureSpec; index: number; info: SurfaceInfo | null; actions: Action[]; plate?: PanelResult | null;
    /** Barele s-au renumerotat (golul taie sau pune bare la loc) */
    onchange?: () => void } = $props();
  const f = $derived(spec.surfaces[index]);
  /** Dimensiunile suprafeței, și când structura nu se poate calcula */
  const size = $derived(info?.size ?? surfaceFrame(spec, f)?.size ?? null);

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
    const [W, H] = size ?? [w, h];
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
  let notes = $state<{ oi: number; text: string; bad: boolean } | null>(null);
  /** O modificare a golului care mișcă și barele; la eroare modelul rămâne cum era */
  function run(oi: number, g: () => string[]) {
    try {
      const n = g();
      notes = n.length ? { oi, text: n.join(" "), bad: false } : null;
      onchange?.();
      return true;
    } catch (e) {
      notes = { oi, text: `Golul ${(e as Error).message}.`, bad: true };
      return false;
    }
  }
  const newOpening = () => run(f.openings?.length ?? 0, () => addOpening(spec, index, { name: nextOpeningName(f), ...centred(0.8, 1.2), glazed: false }, null));
  const setFrame = (oi: number, frame: Partial<OpeningFrame> | null) => run(oi, () => editOpening(spec, index, oi, { frame }));
  /** Numele, poziția sau mărimea golului; barele tăiate se refac după el */
  function setOpening(oi: number, patch: Partial<SurfaceOpening>, el?: HTMLInputElement) {
    const old = el ? (f.openings![oi] as unknown as Record<string, number>)[Object.keys(patch)[0]] : 0;
    if (!run(oi, () => editOpening(spec, index, oi, patch)) && el) el.value = String(old);
  }
  const setBracing = (on: boolean) => {
    f.bracing = on
      ? { panel: defaultSheathingPanel(), sides: 1, spacing: 150, sheet_b: 1.25, sheet_h: 2.5, rib_spacing: 0.625 }
      : null;
  };
  const outside = (r: Rect) => !!size && (r.x < -0.005 || r.y < -0.005 || r.x + r.w > size[0] + 0.005 || r.y + r.h > size[1] + 0.005);
  const SIDES = [["x", "x"], ["y", "y"], ["w", "lățime"], ["h", "înălțime"]] as const;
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

{#if size}<p class="muted small">Suprafața are {fmtNum(size[0])} m pe orizontală (x) și {fmtNum(size[1])} m pe pantă (y).{info && info.openings > 0 ? ` Goluri: ${fmtNum(info.openings)} m².` : ""}</p>{/if}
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
    <input value={o.name} onchange={(e) => setOpening(oi, { name: e.currentTarget.value })} aria-label="Numele golului" />
    <label class="inline small"><input type="checkbox" bind:checked={o.glazed} /> cu fereastră (zăpada și vântul rămân)</label>
    <button class="ghost small" onclick={() => run(-1, () => { removeOpening(spec, index, oi); return []; })} title={o.frame ? "Șterge golul și pune barele la loc" : "Șterge golul"} aria-label="Șterge golul">✕</button>
    <span class="rect">
      {#each SIDES as [key, label]}
        <label>{label} <input class="num" type="number" step={key === "x" || key === "y" ? 0.05 : 0.01} value={o[key]} onchange={(e) => setOpening(oi, { [key]: Number(e.currentTarget.value) }, e.currentTarget)} /></label>
      {/each}
      {#if outside(o)}<span class="warn small">iese din suprafață</span>{/if}
    </span>
    <label class="inline small" title="Căpriorii din dreptul golului se întrerup și se prind de juguri (grinzi de bordaj)"><input type="checkbox" checked={!!o.frame} onchange={(e) => { if (!setFrame(oi, e.currentTarget.checked ? {} : null)) e.currentTarget.checked = !!f.openings?.[oi].frame; }} /> taie barele și pune bordaj</label>
    {#if o.frame}
      {@const fr = o.frame}
      <span class="rect">
        <label>juguri <select value={fr.section} onchange={(e) => { if (!setFrame(oi, { section: Number(e.currentTarget.value) })) e.currentTarget.value = String(f.openings![oi].frame!.section); }}>{#each spec.sections as g, k}<option value={k}>{g.name} · {groupLabel(g)}</option>{/each}</select></label>
        <label class="inline"><input type="checkbox" checked={fr.sides} onchange={(e) => { if (!setFrame(oi, { sides: e.currentTarget.checked })) e.currentTarget.checked = fr.sides; }} /> bare scurte pe laterale</label>
        <label class="inline"><input type="checkbox" checked={fr.double} onchange={(e) => { if (!setFrame(oi, { double: e.currentTarget.checked })) e.currentTarget.checked = fr.double; }} /> dublează barele de pe margini</label>
        <span class="muted">{fr.cuts.length === 1 ? "o bară tăiată" : `${fr.cuts.length} bare tăiate`}</span>
      </span>
    {/if}
    {#if notes?.oi === oi}<p class="small note" class:warn={notes.bad}>{notes.text}</p>{/if}
  </div>
{/each}
<button class="outline small" onclick={newOpening}>+ Gol (coș, fereastră)</button>
<Hint>x se măsoară pe orizontală și y în sus pe pantă, din colțul de jos al suprafeței (punctul marcat în 3D). Un gol scoate încărcările de pe el; cu fereastră scoate doar învelitoarea. O încărcare cu zonă se aplică pe toată zona, chiar peste un gol: așa pui greutatea ferestrei sau panourile solare. Forța concentrată se împarte la cele două bare vecine, după distanță. Cu bordaj, barele din dreptul golului se întrerup și stau articulat pe juguri, iar jugurile pe barele întregi vecine; dacă muți sau ștergi golul, barele revin la loc.</Hint>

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
  .rect { min-width: 0; display: flex; flex-wrap: wrap; gap: 6px; align-items: center; flex-basis: 100%; font-size: 12px; }
  .rect label { max-width: 100%; display: inline-flex; gap: 4px; align-items: center; }
  .rect select { width: 100%; min-width: 0; }
  .rect.inline { flex-basis: auto; }
  .num { width: 64px; }
  .note { margin: 0; flex-basis: 100%; }
  .warn { color: #b3261e; }
</style>
