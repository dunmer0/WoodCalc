<script lang="ts">
  // Panoul peretelui sau al panoului PAECO selectat în modelul 3D: geometria, golurile, ce stă pe el
  // și ce forțe primește de la structură. Restul se editează în pagina lui de calcul.
  import { setWallKind, deckState, floorState, loadsOn, roofState, wallAnalysisOf, wallLen, wallState, WALL_KINDS } from "./structureShell";
  import { setFloorPanel } from "../building/building";
  import Hint from "../ui/Hint.svelte";
  import OpeningsEditor from "../wall/OpeningsEditor.svelte";
  import { store } from "../project.svelte";
  import { round, type StructureState, type Structure3dAnalysis, type SWall } from "./structure3d";
  import { fmtNum, pct, utilClass } from "../types";

  let { st, kind, index, analysis = null, error = null, onopen, ondelete }: {
    st: StructureState; kind: "wall" | "deck"; index: number;
    analysis?: Structure3dAnalysis | null; error?: string | null;
    onopen: () => void; ondelete: () => void;
  } = $props();
  const p = $derived(store.project);
  const w = $derived(kind === "wall" ? st.spec.walls?.[index] : undefined);
  const ws = $derived(wallState(p, w));
  const d = $derived(kind === "deck" ? st.spec.decks?.[index] : undefined);
  const fs = $derived(floorState(p, d));
  const rs = $derived(roofState(p, d));
  const util = $derived(ws ? ws.lastUtil : d ? deckState(p, d)?.lastUtil : null);
  const react = $derived(w ? analysis?.walls?.[index] : undefined);
  const act = (i: number) => p.actions[i]?.name ?? "?";
  const on = $derived.by(() => { JSON.stringify([st.spec.nodes, st.spec.bars, ws?.source, ws?.floor, ws?.floors]); return w ? loadsOn(p, st, w) : []; });
  /** Punctul cu cea mai mare ridicare */
  const uplift = $derived(react ? Math.min(0, ...react.nodes.flatMap((n) => n.values)) : 0);
  const base = $derived.by(() => { void ws?.lastUtil; return w ? wallAnalysisOf(w.id)?.base : null; });

  function setLength(L: number) {
    if (!w || !(L > 0.1)) return;
    const k = L / wallLen(w);
    w.b = [round(w.a[0] + (w.b[0] - w.a[0]) * k), round(w.a[1] + (w.b[1] - w.a[1]) * k)];
  }
  const setPt = (o: { a: [number, number]; b: [number, number] }, e: "a" | "b", q: 0 | 1, v: number) => { const n: [number, number] = [...o[e]]; n[q] = v; o[e] = n; };
</script>

{#snippet head(title: string)}
  <div class="head"><h3>{title}</h3>{#if util != null}<span class="mono {utilClass(util)}">{pct(util)}</span>{/if}</div>
  {#if error}<p class="bad">{error}</p>{/if}
{/snippet}
{#snippet corners(o: { a: [number, number]; b: [number, number]; z: number }, na: string, nb: string)}
  <div class="grid3">
    <label class="field"><span>{na} x</span><input type="number" step="0.05" value={o.a[0]} onchange={(e) => setPt(o, "a", 0, Number(e.currentTarget.value))} /></label>
    <label class="field"><span>{na} y</span><input type="number" step="0.05" value={o.a[1]} onchange={(e) => setPt(o, "a", 1, Number(e.currentTarget.value))} /></label>
    <label class="field"><span>cota [m]</span><input type="number" step="0.05" bind:value={o.z} /></label>
    <label class="field"><span>{nb} x</span><input type="number" step="0.05" value={o.b[0]} onchange={(e) => setPt(o, "b", 0, Number(e.currentTarget.value))} /></label>
    <label class="field"><span>{nb} y</span><input type="number" step="0.05" value={o.b[1]} onchange={(e) => setPt(o, "b", 1, Number(e.currentTarget.value))} /></label>
  </div>
{/snippet}

{#if w && ws}
  {@render head(ws.group === "paeco" ? "Perete de compartimentare" : w.kind === "paeco" ? "Perete PAECO" : "Perete timberframe")}
  <label class="field"><span>Nume</span><input bind:value={ws.wall.name} /></label>
  <label class="field"><span>Tip</span>
    <select value={w.kind} onchange={(e) => setWallKind(p, st, w, e.currentTarget.value as SWall["kind"])}>{#each WALL_KINDS as k}<option value={k.id}>{k.label}</option>{/each}</select>
  </label>
  <div class="grid3">
    <label class="field"><span>lungime [m]</span><input type="number" step="0.05" min="0.1" value={round(wallLen(w), 3)} onchange={(e) => setLength(Number(e.currentTarget.value))} /></label>
    <label class="field"><span>înălțime [m]</span><input type="number" step="0.05" min="0.3" bind:value={w.height} /></label>
    <label class="field"><span>gros. [mm]</span><input disabled value={fmtNum(w.thickness * 1000, 0)} title="Vine din montanți sau din modulul PAECO" /></label>
  </div>
  <details><summary>Poziția capetelor</summary>{@render corners(w, "a", "b")}</details>
  <OpeningsEditor wall={ws.wall} />
  <div class="group-title">Forțe orizontale</div>
  <label class="inline"><input type="checkbox" bind:checked={ws.wall.racking.enabled} /> preia forțe în planul lui</label>
  {#if ws.wall.racking.enabled}
    <label class="inline"><input type="checkbox" bind:checked={w.facade} /> aria de fațadă din model{#if w.facade}: {fmtNum(ws.wall.racking.facade_area)} m²{/if}</label>
    {#if !w.facade}<label class="field"><span>aria de fațadă [m²]</span><input type="number" step="0.5" min="0" bind:value={ws.wall.racking.facade_area} /></label>{/if}
  {/if}
  {#if ws.wall.racking.enabled}
    <label class="inline"><input type="checkbox" checked={!!w.rigid} onchange={(e) => (w.rigid = e.currentTarget.checked)} /> rigid în planul lui</label>
    {#if !w.rigid}<p class="muted small">{#if w.k_plane}Rigiditatea în plan, din plăci și tije: {fmtNum(w.k_plane, 2)} kN/mm. Forțele orizontale se împart între pereți și cadre după rigiditate.{:else}Rigiditatea în plan se ia din calculul peretelui (plăcile cu lunecarea tijelor); până atunci, sau la pereții fără plăci colaborante, peretele e rigid.{/if}</p>{/if}
  {/if}
  <label class="inline"><input type="checkbox" bind:checked={ws.wall.auto_wind} /> perete exterior (vânt pe fața lui)</label>
  <label class="inline"><input type="checkbox" bind:checked={w.hold_out} /> ținut sus, perpendicular pe el</label>
  <Hint>Barele reazemă pe perete doar în nodurile lor de pe talpa de sus. În planul lui peretele are rigiditatea plăcilor cu tijele lor (fără deformația ancorajelor) sau e rigid, dacă bifezi; sus e ținut perpendicular de planșeu, de acoperiș sau de pereții transversali; la colțuri forța verticală se împarte egal. Aria de fațadă = lățimea casei perpendiculară pe perete × jumătățile de etaj (plus acoperișul PAECO), împărțită între pereții paraleli după lungimea fără goluri.</Hint>
  <div class="group-title">Ce stă pe el</div>
  {#if on.length}<ul>{#each on as t}<li>{t}</li>{/each}</ul>{:else}<p class="muted">Nimic deocamdată: doar greutatea lui și vântul.</p>{/if}
  {#if react?.nodes.length}
    <table>
      <thead><tr><th>x [m]</th>{#each p.actions as a}<th>{a.name}</th>{/each}</tr></thead>
      <tbody>{#each react.nodes as n}<tr><td>{fmtNum(n.x)}</td>{#each n.values as v}<td>{Math.abs(v) < 0.005 ? "—" : fmtNum(v)}</td>{/each}</tr>{/each}</tbody>
    </table>
    <p class="muted">Forțe din noduri, în kN, caracteristice; plus = apasă.</p>
    {#if uplift < -0.05}<p class="warn">Structura trage peretele în sus într-un nod cu până la {fmtNum(-uplift)} kN ({act(react.nodes.flatMap((n) => n.values.map((v, i) => ({ v, i }))).sort((a, b) => a.v - b.v)[0].i)}): bara trebuie ancorată de el.</p>{/if}
    {#if react.out > 0.05}<p class="muted">Împinge perpendicular pe perete cu cel mult {fmtNum(react.out)} kN într-un nod (SLU); forța asta trebuie dusă de planșeu, de acoperiș sau de pereții transversali.</p>{/if}
  {/if}
  {#if ws.wall.racking.enabled}
    <p class="muted">În planul lui, din structură: vânt {fmtNum(ws.wall.racking.wind_force ?? 0)} kN · seism {fmtNum(ws.wall.racking.seismic_force ?? 0)} kN (cu masa pereților și a panourilor).</p>
  {/if}
  {#if base}<p class="muted">Reacțiunile la bază, cu export pentru fundații, sunt în pagina peretelui.</p>{/if}
{:else if d && (fs || rs)}
  {@render head(rs ? "Acoperiș din panouri PAECO" : fs!.floor.kind === "panel" ? "Planșeu din panouri PAECO" : "Planșeu din dulapi")}
  {#if fs}<label class="field"><span>Nume</span><input bind:value={fs.floor.name} /></label>
    <label class="field"><span>Tip</span><select value={fs.floor.kind} onchange={(e) => setFloorPanel(p, fs, e.currentTarget.value === "panel")}><option value="panel">panouri PAECO</option><option value="joists">dulapi</option></select></label>
  {:else if rs}<label class="field"><span>Nume</span><input bind:value={rs.roof.name} /></label>
    <div class="grid3">
      <label class="field"><span>pantă [°]</span><input type="number" step="1" min="5" max="70" bind:value={rs.roof.geometry.slope_deg} /></label>
      <label class="field"><span>streașină [m]</span><input type="number" step="0.05" min="0" bind:value={rs.roof.geometry.overhang} /></label>
      <label class="field"><span>modul [m]</span><input type="number" step="0.05" min="0.3" bind:value={rs.roof.geometry.rafter_spacing} /></label>
    </div>
  {/if}
  <label class="field"><span>{rs ? "Coama" : "Deschiderea"}</span>
    <select value={d.span_x !== !!rs ? "x" : "y"} onchange={(e) => (d.span_x = (e.currentTarget.value === "x") !== !!rs)}><option value="x">pe X</option><option value="y">pe Y</option></select>
  </label>
  {@render corners(d, "colț 1", "colț 2")}
  <p class="muted">{rs ? `Deschidere ${fmtNum(rs.roof.geometry.span)} m între axele de reazem.` : `Deschideri: ${fs!.floor.spans.map((x) => fmtNum(x)).join(" + ")} m, la interax de ${fmtNum(fs!.floor.spacing)} m.`}</p>
  <Hint>Panoul reazemă pe pereții și pe grinzile orizontale de la cota lui, perpendiculare pe deschidere. Pe pereți îi încarcă direct în calculul lor, iar pe grinzi pune încărcări liniare, refăcute la fiecare calcul.</Hint>
{/if}
<div class="actions">
  <button class="dark small" onclick={onopen}>Deschide calculul complet</button>
  <button class="outline small danger" onclick={ondelete}>Șterge</button>
</div>

<style>
  .head { display: flex; justify-content: space-between; align-items: baseline; gap: 8px; }
  h3 { margin: 4px 0 0; font-size: 13px; }
  .field { display: flex; flex-direction: column; gap: 3px; font-size: 12px; min-width: 0; }
  .field span { color: var(--muted); }
  .field input, .field select { width: 100%; min-width: 0; }
  .grid3 { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 6px; }
  ul { margin: 0; padding-left: 16px; }
  p { margin: 0; }
  table { width: 100%; border-collapse: collapse; font-size: 11px; }
  th, td { text-align: right; padding: 2px 3px; border-bottom: 1px solid var(--soft); }
  .actions { display: flex; gap: 6px; flex-wrap: wrap; }
</style>
