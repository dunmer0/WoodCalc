<script lang="ts">
  // Vântul pe zone, zăpada aglomerată, seismul și ordinul 2 ale unei structuri 3D (fila „Date”).
  import Hint from "../ui/Hint.svelte";
  import { climateDefaults, overhangText, SIDES, type Side, type Structure3dAnalysis, type StructureSpec } from "./structure3d";
  import { fmtNum, type SnowSite, type WindSite } from "../types";

  let { spec, analysis, snow, wind, seismicOn }: { spec: StructureSpec; analysis: Structure3dAnalysis | null; snow: SnowSite | null; wind: WindSite | null; seismicOn: boolean } = $props();

  const wz = $derived(spec.wind_zones ?? null);
  const drift = $derived(spec.snow_drift ?? null);
  const extra = $derived(analysis ? analysis.actions.slice(analysis.reactions[0]?.per_action.length ?? analysis.actions.length) : []);
  const names = (kind: string) => extra.filter((a) => a.kind === kind).map((a) => a.name);
  const cases = $derived([
    { t: "vânt", v: names("wind") }, { t: "zăpadă", v: names("snow") }, { t: "seism", v: names("seismic") },
  ].filter((x) => x.v.length));

  const mode = $derived(!wz ? "cp" : wz.kind.type);
  function setMode(m: string) {
    if (m === "cp") spec.wind_zones = null;
    else spec.wind_zones = { kind: m === "canopy" ? { type: "canopy", obstruction: null } : { type: "enclosed", dominant: null }, z_e: wz?.z_e ?? null, area: wz?.area ?? null };
  }
  const over = $derived(wz?.overhang ?? { type: "auto" as const });
  const overText = $derived(analysis && mode === "enclosed" ? overhangText(spec, analysis) : "");
  function setOverhang(m: string) {
    if (!wz) return;
    const max = (gable: boolean) => Math.max(0, ...(analysis?.overhangs ?? []).filter((o) => o.gable === gable).map((o) => Math.round(o.width * 100) / 100));
    wz.overhang = m === "given" ? { type: "given", eave: max(false), gable: max(true) } : m === "off" ? { type: "off" } : { type: "auto" };
  }
  const opt = (v: string) => (v === "" || !Number.isFinite(Number(v)) ? null : Number(v));
</script>

<h3 class="sub">Vânt</h3>
<label><span>Coeficienții de vânt</span>
  <select value={mode} onchange={(e) => setMode(e.currentTarget.value)}>
    <option value="canopy">pe zone: copertină, garaj sau foișor fără pereți (CR 1-1-4, 4.3)</option>
    <option value="enclosed">pe zone: construcție închisă (CR 1-1-4, 4.2)</option>
    <option value="cp">un c_p dat pe fiecare suprafață</option>
  </select>
</label>
{#if !wind}<p class="muted small">Proiectul nu are date de vânt, deci vântul nu se aplică.</p>{/if}
{#if wz}
  <div class="grid">
    <label><span>Înălțimea structurii z_e [m]</span><input type="number" min="0.5" step="0.1" value={wz.z_e ?? ""} placeholder={wind ? `${fmtNum(wind.z_e)} (din proiect)` : "din proiect"} onchange={(e) => (wz.z_e = opt(e.currentTarget.value))} /></label>
    {#if wz.kind.type === "canopy"}
      {@const k = wz.kind}
      <label><span>Obstrucția φ sub copertină</span><input type="number" min="0" max="1" step="0.1" value={k.obstruction ?? ""} placeholder="cea mai defavorabilă" onchange={(e) => (k.obstruction = opt(e.currentTarget.value))} /></label>
    {:else}
      {@const k = wz.kind}
      <label><span>Latura cu goluri dominante</span>
        <select value={k.dominant ?? ""} onchange={(e) => (k.dominant = (e.currentTarget.value || null) as Side | null)}>
          <option value="">niciuna</option>
          {#each SIDES as s}<option value={s.id}>{s.label}</option>{/each}
        </select>
      </label>
      <label><span>Aria pentru c_pe [m²]</span><input type="number" min="0.1" step="0.5" value={wz.area ?? ""} placeholder="a fiecărei bare" onchange={(e) => (wz.area = opt(e.currentTarget.value))} /></label>
      <label><span>Vântul pe sub streașină</span>
        <select value={over.type} onchange={(e) => setOverhang(e.currentTarget.value)}>
          <option value="auto">automat, până la pereți</option>
          <option value="given">cu lățimile date de mine</option>
          <option value="off">fără</option>
        </select>
      </label>
      {#if over.type === "given"}
        <label><span>Lățimea la streașină [m]</span><input type="number" min="0" step="0.05" value={over.eave} onchange={(e) => (over.eave = Math.max(0, opt(e.currentTarget.value) ?? 0))} /></label>
        <label><span>Lățimea la fronton [m]</span><input type="number" min="0" step="0.05" value={over.gable} onchange={(e) => (over.gable = Math.max(0, opt(e.currentTarget.value) ?? 0))} /></label>
      {/if}
    {/if}
  </div>
  {#if mode === "enclosed" && wind && analysis && over.type !== "off"}
    <p class="muted small">{overText ? `Vânt și pe fața de jos a streșinii: ${overText}.` : "Nu am găsit streșini în afara pereților."}</p>
  {/if}
{/if}
<Hint>Programul recunoaște forma acoperișului din suprafețele care au încărcare de vânt și pune coeficienții pe margini, colțuri și coamă, pentru vânt din patru direcții. c_p-ul scris la suprafață nu mai contează. La copertine intră și vântul pe stâlpi și grinzi, frecarea și încărcarea doar pe o parte. Dacă o latură e deschisă (de ex. poarta unui garaj cu pereți), alege-o la goluri dominante. La construcțiile închise, pe sub streașină vântul apasă ca pe peretele de lângă ea (CR 1-1-4, 4.2.1(4)): o ridică pe partea din vânt. Pe laturile cu sucțiune o trage în jos, dar asta se ia doar la cazurile de apăsare, nu și la cele de ridicare, unde ar fi favorabil. Lățimea se măsoară în plan, de la margine până la peretele sau reazemul cel mai apropiat.</Hint>

<h3 class="sub">Zăpadă</h3>
<label class="inline"><input type="checkbox" checked={!!drift} onchange={(e) => (spec.snow_drift = e.currentTarget.checked ? { obstacles: [] } : null)} /> zăpadă aglomerată: jumătate pe o apă, în dolii, lângă obstacole (CR 1-1-3)</label>
{#if !snow}<p class="muted small">Proiectul nu are date de zăpadă, deci zăpada nu se aplică.</p>{/if}
{#if drift}
  {#each drift.obstacles as o, k}
    {@const d = analysis?.snow_drifts[k]}
    <div class="row small">
      <select value={o.obstacle.type} aria-label="Ce e lângă acoperiș" onchange={(e) => (o.obstacle = e.currentTarget.value === "parapet" ? { type: "parapet" } : { type: "building", b1: 8, slope_deg: 0 })}>
        <option value="building">clădire mai înaltă</option><option value="parapet">parapet, zid</option>
      </select>
      <label class="inline">pe latura <select bind:value={o.side}>{#each SIDES as s}<option value={s.id}>{s.label}</option>{/each}</select></label>
      <label class="inline">mai înaltă cu <input class="num" type="number" min="0" step="0.1" bind:value={o.h} /> m</label>
      {#if o.obstacle.type === "building"}
        {@const b = o.obstacle}
        <label class="inline">lățimea ei <input class="num" type="number" min="0" step="0.5" bind:value={b.b1} /> m</label>
        <label class="inline">panta spre structură <input class="num" type="number" min="0" step="1" bind:value={b.slope_deg} />°</label>
      {/if}
      {#if d}<span class="muted">μ₂ = {fmtNum(d.mu2)}, pe {fmtNum(d.l_s, 1)} m</span>{/if}
      <button class="ghost small" aria-label="Șterge" onclick={() => drift.obstacles.splice(k, 1)}>✕</button>
    </div>
  {/each}
  <button class="outline small" onclick={() => drift.obstacles.push({ side: "y_max", h: 2, obstacle: { type: "building", b1: 8, slope_deg: 0 } })}>+ Clădire mai înaltă sau parapet</button>
  <Hint>Lățimea e a clădirii înalte, măsurată perpendicular pe latura comună. Dacă acoperișul ei e înclinat spre structură, zăpada poate aluneca de pe el și se adaugă.</Hint>
{/if}

<h3 class="sub">Stabilitate</h3>
<label class="inline"><input type="checkbox" checked={!!spec.second_order} onchange={(e) => (spec.second_order = e.currentTarget.checked)} /> calcul de ordinul 2, cu structura înclinată inițial (EC5 5.4.4)</label>
<Hint>Pentru structuri fără pereți: fiecare combinație se calculează cu structura înclinată pe rând spre +X, −X, +Y și −Y și cu efectul forțelor verticale pe structura deformată. α_cr arată de câte ori ar putea crește încărcarea până când structura își pierde stabilitatea.</Hint>

<h3 class="sub">Seism</h3>
{#if seismicOn}
  <label class="inline"><input type="checkbox" checked={!spec.seismic_off} onchange={(e) => (spec.seismic_off = !e.currentTarget.checked)} /> forțe seismice din greutatea structurii și a zăpezii (P100-1)</label>
  {#if analysis?.seismic}<p class="mono small">W = {fmtNum(analysis.seismic.weight)} kN · c = {fmtNum(analysis.seismic.coefficient, 3)} · F_b = {fmtNum(analysis.seismic.base_shear)} kN</p>{/if}
{:else}
  <p class="muted small">Seismul se pornește din datele proiectului („Date proiect”, la seism) și apoi intră singur și aici.</p>
{/if}

{#if cases.length}
  <details class="small"><summary>Cazurile adăugate de program ({extra.length})</summary>
    {#each cases as c}<p><strong>{c.t}:</strong> {c.v.join("; ")}</p>{/each}
    <p class="muted">Le vezi pe model în „Model 3D”, la încărcările arătate.</p>
  </details>
{/if}
{#if spec.wind_zones === undefined && spec.second_order === undefined}
  <button class="outline small" onclick={() => Object.assign(spec, climateDefaults(spec.source ? "enclosed" : "canopy"))}>Pornește tot ce se recomandă</button>
{/if}

<style>
  .sub { font-size: 13px; margin: 8px 0 0; }
  .row { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
  .grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap: 10px; }
  .num { width: 70px; }
  details p { margin: 4px 0; }
</style>
