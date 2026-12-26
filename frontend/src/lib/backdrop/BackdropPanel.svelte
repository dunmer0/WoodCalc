<script lang="ts">
  // Fundalurile structurii (planul DXF, modelul IFC): vizibilitate, transparență, straturi, așezare.
  import type Frame3D from "../structure/Frame3D.svelte";
  import Modal from "../ui/Modal.svelte";
  import type { StructureState, V3 } from "../structure/structure3d";
  import { fmtNum } from "../types";
  import BackdropImport from "./BackdropImport.svelte";
  import { getGeo } from "./store";
  import { alignBackdrop, type Backdrop, type BackdropGeo } from "./types";

  let { st, frame, levels, onlevels }: {
    st: StructureState;
    frame: ReturnType<typeof Frame3D> | undefined;
    /** Nivelurile grilei [m] */
    levels: number[];
    /** Pune nivelurile din IFC în grila de desenare */
    onlevels: (z: number[]) => void;
  } = $props();

  let open = $state(false);
  let openId = $state<string | null>(null);
  let msg = $state("");
  const list = $derived(st.backdrops ?? []);

  const toggle = (a: string[], x: string) => (a.includes(x) ? a.filter((y) => y !== x) : [...a, x]);
  const AXES: Record<Backdrop["plane"], [string, 0 | 1 | 2]> = { xy: ["Nivelul z", 2], xz: ["Poziția y", 1], yz: ["Poziția x", 0] };

  /** Așezarea prin puncte: un punct din fundal pe locul lui, apoi (opțional) o direcție */
  async function align(b: Backdrop, fit: boolean) {
    msg = "";
    b.visible = true;
    const steps = [
      { text: "Punctul din fundal", bg: b.id }, { text: "Unde ajunge în model (nod, grilă, alt fundal)", not: b.id },
      { text: "Al doilea punct din fundal, pentru rotire" + (fit ? " și scară" : ""), bg: b.id }, { text: "Unde ajunge al doilea punct", not: b.id },
    ];
    const p = await frame?.pickPoints(steps, fit ? 4 : 2);
    if (!p) return;
    const k = AXES[b.plane][1];
    // un plan rămâne la nivelul lui; modelul 3D se mută și pe înălțime
    const at = (from: V3, to: V3): V3 => { const q: V3 = [...to]; if (b.kind === "dxf") q[k] = from[k]; return q; };
    const r = p.length === 4 ? alignBackdrop(b, p[0], at(p[0], p[1]), p[2], at(p[2], p[3]), fit) : alignBackdrop(b, p[0], at(p[0], p[1]));
    if (!r) { msg = "Cele două puncte coincid în plan, nu dau o direcție."; return; }
    Object.assign(b, r);
  }
  function remove(b: Backdrop) {
    st.backdrops = list.filter((x) => x.id !== b.id);
  }
  const zs = (g: BackdropGeo, b: Backdrop) => g.levels.filter((l) => l.z !== null).map((l) => Math.round((b.pos[2] + (l.z! - b.base[2]) * b.scale) * 1000) / 1000);
</script>

<h3>Fundal de la arhitect</h3>
{#each list as b (b.id)}
  <div class="bd">
    <div class="row">
      <label class="inline" title={b.name}><input type="checkbox" bind:checked={b.visible} /> <span class="nm">{b.name}</span></label>
      <span class="muted">{b.kind.toUpperCase()}</span>
      <button class="ghost small" aria-expanded={openId === b.id} onclick={() => (openId = openId === b.id ? null : b.id)}>{openId === b.id ? "Închide" : "Setări"}</button>
    </div>
    {#if openId === b.id}
      <label class="inline">Vizibil <input type="range" min="0.05" max="1" step="0.05" bind:value={b.opacity} aria-label="Cât de vizibil e fundalul" /> <input type="color" bind:value={b.color} aria-label="Culoarea fundalului" /></label>
      <div class="btns">
        <button class="outline small" onclick={() => align(b, false)} title="Un punct din fundal ajunge unde alegi; cu încă o pereche de puncte se și rotește">Așază prin puncte</button>
        <button class="outline small" onclick={() => align(b, true)} title="Două puncte din fundal ajung peste două puncte din model; se potrivește și scara">…și scara</button>
        <button class="outline small" onclick={() => frame?.frameBackdrop(b.id)}>Încadrează</button>
      </div>
      <div class="xyz">
        {#each ["x", "y", "z"] as n, k}<label><span>{n} [m]</span><input type="number" step="0.05" bind:value={() => b.pos[k], (v) => { if (Number.isFinite(v)) b.pos[k] = v; }} /></label>{/each}
      </div>
      <div class="xyz">
        <label><span>Rotire [°]</span><input type="number" step="1" bind:value={() => b.rot, (v) => { if (Number.isFinite(v)) b.rot = v; }} /></label>
        {#if b.kind === "dxf"}<label><span>Unitatea</span><input value={fmtNum(b.scale * 1000, 3)} onchange={(e) => { const v = Number(e.currentTarget.value.replace(/\s/g, "").replace(",", ".")); if (v > 0) b.scale = v / 1000; }} title="Câți mm are o unitate din desen" /></label>{/if}
      </div>
      {#await getGeo(b.data) then g}
        {#if g}
          {#if b.kind === "dxf" && g.texts.length}<label class="inline"><input type="checkbox" bind:checked={b.texts} /> textele și cotele scrise</label>{/if}
          {#if g.levels.length}
            <strong>Niveluri</strong>
            {#each g.levels as l (l.name)}<label class="inline"><input type="checkbox" checked={!b.offLevels.includes(l.name)} onchange={() => (b.offLevels = toggle(b.offLevels, l.name))} /> {l.name}{l.z !== null ? ` (${fmtNum(l.z)} m)` : ""}</label>{/each}
            {#if zs(g, b).length > 1}<button class="outline small" onclick={() => onlevels([...new Set(zs(g, b))].sort((x, y) => x - y))} title="Înlocuiește nivelurile grilei de desenare">Pune nivelurile în grilă</button>{/if}
          {/if}
          <strong>{b.kind === "ifc" ? "Elemente" : "Straturi"}</strong>
          <div class="lay">{#each g.layers as l (l)}<label class="inline"><input type="checkbox" checked={!b.offLayers.includes(l)} onchange={() => (b.offLayers = toggle(b.offLayers, l))} /> {l}</label>{/each}</div>
        {:else}<p class="bad">Desenul nu mai e pe acest calculator. Adaugă-l din nou sau deschide proiectul din fișierul salvat.</p>{/if}
      {/await}
      <button class="ghost small" onclick={() => remove(b)}>Șterge fundalul</button>
    {/if}
  </div>
{:else}
  <p class="muted">Pune un plan DXF sau un model IFC sub structură și desenează peste el. Nu intră în calcul.</p>
{/each}
{#if msg}<p class="bad">{msg}</p>{/if}
<button class="outline small" onclick={() => (open = true)}>Adaugă plan DXF sau model IFC…</button>
<Modal bind:open title="Fundal de la arhitect" width={1040}>
  {#if open}<BackdropImport {levels} onadd={(b) => { st.backdrops = [...(st.backdrops ?? []), b]; }} onclose={() => (open = false)} />{/if}
</Modal>

<style>
  .bd { border: 1px solid var(--line); border-radius: 6px; padding: 4px 6px; margin-bottom: 6px; display: flex; flex-direction: column; gap: 5px; }
  .row { display: flex; align-items: center; gap: 6px; }
  .row label { flex: 1; min-width: 0; }
  .nm { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .inline { display: flex; flex-direction: row; align-items: center; gap: 5px; margin: 0; }
  .btns { display: flex; flex-wrap: wrap; gap: 4px; }
  .xyz { display: grid; grid-template-columns: repeat(3, 1fr); gap: 4px; }
  .xyz label { min-width: 0; }
  .xyz input { width: 100%; min-width: 0; }
  .lay { max-height: 180px; overflow: auto; display: flex; flex-direction: column; gap: 2px; }
  .bd input[type="checkbox"] { margin: 0; min-height: 0; }
  input[type="color"] { width: 28px; height: 22px; padding: 0; min-height: 0; }
  input[type="range"] { flex: 1; padding: 0; min-width: 0; }
</style>
