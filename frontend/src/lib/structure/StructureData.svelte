<script lang="ts">
  // Fila „Date” a unei structuri 3D: șablonul și importurile, grila, secțiunile, tabelele de noduri,
  // bare și încărcări, suprafețele de încărcare, clima și opțiunile de calcul.
  import type { Snippet } from "svelte";
  import { store } from "../project.svelte";
  import { fmtNum, type MaterialEntry } from "../types";
  import DataLayout from "../ui/DataLayout.svelte";
  import DataSection from "../ui/DataSection.svelte";
  import Hint from "../ui/Hint.svelte";
  import DxfImport from "./DxfImport.svelte";
  import type { Pick } from "./frame3d/types";
  import SectionsEditor from "./SectionsEditor.svelte";
  import StructureClimate from "./StructureClimate.svelte";
  import type { TableKind } from "./structureTable";
  import SurfaceEditor from "./SurfaceEditor.svelte";
  import TemplateForm from "./TemplateForm.svelte";
  import { climateDefaults, climateKind, type Grid, type Structure3dAnalysis, type StructureSpec, type SurfaceLoad } from "./structure3d";

  let {
    spec, analysis, materials, grid, tplBusy, selection = $bindable(), buildOpen = $bindable(),
    table, groupUtil, regenerate, defaultSurfaceLoads, fmtList, setGrid,
  }: {
    spec: StructureSpec;
    analysis: Structure3dAnalysis | null;
    materials: MaterialEntry[];
    grid: Grid | null;
    /** Se generează modelul din șablon */
    tplBusy: boolean;
    selection: Pick[];
    /** Deschide „Construiește din Excel” */
    buildOpen: boolean;
    /** Tabelul de tip Excel al felurilor date, cu înălțimea lui și cu editarea în bloc */
    table: Snippet<[TableKind[] | undefined, number, boolean?]>;
    /** Utilizarea maximă a barelor cu secțiunea g */
    groupUtil: (g: number) => number | null;
    regenerate: () => void;
    defaultSurfaceLoads: () => SurfaceLoad[];
    fmtList: (v: number[]) => string;
    setGrid: (k: "xs" | "ys" | "levels", text: string) => void;
  } = $props();

  const p = $derived(store.project);
  const dataSections = $derived([
    { id: "s3-tpl", label: "Șablon / DXF" },
    { id: "s3-sec", label: "Secțiuni", count: spec.sections.length ?? 0 },
    { id: "s3-nodes", label: "Noduri și reazeme", count: spec.nodes.length ?? 0 },
    { id: "s3-bars", label: "Bare", count: spec.bars.length ?? 0 },
    { id: "s3-surf", label: "Suprafețe de încărcare", count: spec.surfaces.length ?? 0 },
    { id: "s3-loads", label: "Încărcări pe bare și noduri", count: (spec.bar_loads.length ?? 0) + (spec.node_loads.length ?? 0) },
    { id: "s3-clim", label: "Vânt, zăpadă, seism, stabilitate" },
    { id: "s3-opt", label: "Opțiuni" },
  ]);
</script>

<DataLayout sections={dataSections}>
  <DataSection id="s3-tpl" n={1} title="Șablon sau import DXF">
    <TemplateForm bind:template={spec.template} onkind={(from, to) => { if (spec.wind_zones && climateKind(from) !== climateKind(to)) Object.assign(spec!, climateDefaults(climateKind(to))); }} />
    {#if spec.template.kind !== "free"}
    <button class="dark small" onclick={regenerate} disabled={tplBusy}>{spec.bars.length ? "Generează din nou din șablon" : "Generează din șablon"}</button>
    {/if}
    <h3 class="sub" id="s3-dxf">Import din DXF</h3>
    <DxfImport {spec} surfaceLoads={defaultSurfaceLoads} onimported={() => { selection = []; }} />
    <h3 class="sub">Listă de noduri și bare din Excel</h3>
    <button class="outline small" onclick={() => (buildOpen = true)}>Construiește din Excel…</button>
    <h3 class="sub">Axe și niveluri (grila de desenare)</h3>
    {#if grid}
      <div class="grid">
        <label><span>Axe X [m]</span><input value={fmtList(grid.xs)} onchange={(e) => setGrid("xs", e.currentTarget.value)} /></label>
        <label><span>Axe Y [m]</span><input value={fmtList(grid.ys)} onchange={(e) => setGrid("ys", e.currentTarget.value)} /></label>
        <label><span>Niveluri Z [m]</span><input value={fmtList(grid.levels)} onchange={(e) => setGrid("levels", e.currentTarget.value)} /></label>
      </div>
    {/if}
    <Hint>Valorile se despart cu spațiu (zecimale cu virgulă sau punct). Fără grilă dată, se iau coordonatele distincte ale nodurilor.</Hint>
  </DataSection>

  <DataSection id="s3-sec" n={2} title="Secțiuni">
    <SectionsEditor {spec} {materials} util={groupUtil} />
  </DataSection>

  <DataSection id="s3-nodes" n={3} title="Noduri și reazeme">
    {@render table(["nodes"], 300, true)}
  </DataSection>

  <DataSection id="s3-bars" n={4} title="Bare">
    {@render table(["bars"], 340, true)}
    <Hint>Barele coliniare legate rigid se verifică împreună, ca o singură piesă. Lungimea de flambaj = β × distanța dintre nodurile în care piesa e ținută lateral (β = 1 implicit); la fel deversarea și săgeata. Un nod ține piesa doar dacă restul structurii e destul de rigid acolo (EC5 9.2.5.2).</Hint>
  </DataSection>

  <DataSection id="s3-surf" n={5} title="Suprafețe de încărcare">
    <Hint>Fiecare punct al suprafeței își dă încărcarea celei mai apropiate bare purtătoare din planul ei. Automat: barele paralele de pe cel puțin 3 drepte (căpriorii), altfel toate barele din plan (fețele unui foișor: căpriorii de colț și cosoroaba).</Hint>
    {#each spec.surfaces as f, si}
      <div class="surf panel">
        <div class="row">
          <input bind:value={f.name} aria-label="Numele suprafeței" />
          <span class="muted small">noduri {f.nodes.map((n) => n + 1).join(", ")}{analysis?.surfaces[si] ? ` · A = ${fmtNum(analysis.surfaces[si].area)} m², ${fmtNum(analysis.surfaces[si].slope_deg, 1)}°` : ""}</span>
          <button class="ghost small" onclick={() => spec.surfaces.splice(si, 1)} aria-label="Șterge suprafața">✕</button>
        </div>
        <SurfaceEditor {spec} index={si} onchange={() => (selection = [])} info={analysis?.surfaces[si] ?? null} plate={analysis?.panels?.find((x) => x.surface === si) ?? null} actions={p.actions} />
      </div>
    {:else}
      <p class="muted small">Nicio suprafață. În „Model 3D”, selectează cu Shift nodurile conturului și apasă „Suprafață de încărcare din noduri”.</p>
    {/each}
  </DataSection>

  <DataSection id="s3-loads" n={6} title="Încărcări pe bare și noduri">
    {@render table(["bar_loads", "node_loads"], 240, true)}
    <Hint>Valorile sunt caracteristice, pe acțiunile proiectului; combinațiile CR 0 se fac automat. Forța în jos pe Z se dă negativă.</Hint>
  </DataSection>

  <DataSection id="s3-clim" n={7} title="Vânt, zăpadă, seism, stabilitate">
    <StructureClimate {spec} {analysis} snow={p.snow} wind={p.wind} seismicOn={!!p.seismic?.enabled} />
  </DataSection>

  <DataSection id="s3-opt" n={8} title="Opțiuni">
    <label class="inline"><input type="checkbox" bind:checked={spec.self_weight} /> greutatea proprie a barelor (la prima acțiune permanentă)</label>
    <label><span>Elemente finite pe bară</span><input type="number" min="2" max="40" step="1" value={spec.segments ?? 8} onchange={(e) => (spec.segments = Number(e.currentTarget.value))} /></label>
    <Hint>Calcul elastic, cu deformația din forfecare; ordinul 2 se alege la secțiunea 7. Flambajul și deversarea se verifică pe bară, cu metoda coeficienților din EC5 6.3, pe lungimile de flambaj date.</Hint>
  </DataSection>
</DataLayout>

<style>
  h3.sub { font-size: 13px; margin: 10px 0 0; }
  .row { display: flex; gap: 8px; align-items: end; flex-wrap: wrap; }
  .surf { display: flex; flex-direction: column; gap: 6px; }
</style>
