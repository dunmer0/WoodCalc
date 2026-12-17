<script lang="ts">
  // Încărcările definite o singură dată pe proiect (zăpadă CR 1-1-3; vântul urmează).
  import { roofSnow, roofWindZones } from "./api";
  import { store } from "./project.svelte";
  import { DUCTILITY_CLASSES, EXPOSURES, IMPORTANCE_CLASSES, gammaIe, seismicCoefficient, TERRAINS, WIND_ROOFS, fmtNum, type ImportanceClass, type SnowCaseLoad, type WindRoof, type ZoneWind } from "./types";

  let dlg: HTMLDialogElement | undefined = $state();
  const p = $derived(store.project);
  let a1 = $state(35);
  let a2 = $state(35);
  let cases: SnowCaseLoad[] = $state([]);
  let windRoof: WindRoof = $state("duopitch");
  let windArea = $state(10);
  let zones: ZoneWind[] = $state([]);

  // Clasa de importanță e a construcției: aceeași pentru zăpadă și vânt
  function setImportance(c: ImportanceClass) {
    p.snow.importance = c;
    p.wind.importance = c;
    p.seismic.site.importance = c;
  }

  $effect(() => {
    if (!store.loadsOpen) return;
    const site = $state.snapshot(p.wind);
    roofWindZones(site, windRoof, a1 || 0, windArea || 10).then((z) => (zones = z)).catch(() => (zones = []));
  });

  $effect(() => {
    if (!dlg) return;
    if (store.loadsOpen && !dlg.open) dlg.showModal();
    if (!store.loadsOpen && dlg.open) dlg.close();
  });

  $effect(() => {
    if (!store.loadsOpen) return;
    const site = $state.snapshot(p.snow);
    const roof = { type: "duopitch" as const, alpha1_deg: a1 || 0, alpha2_deg: a2 || 0 };
    roofSnow(site, roof).then((c) => (cases = c)).catch(() => (cases = []));
  });
</script>

<dialog bind:this={dlg} class="loads-dialog" aria-label="Încărcări pe proiect" onclose={() => (store.loadsOpen = false)}>
  <header>
    <h2>Încărcări pe proiect</h2>
    <button class="small ghost" aria-label="Închide" onclick={() => (store.loadsOpen = false)}>✕</button>
  </header>

  <fieldset>
    <legend>Construcție</legend>
    <div class="grid">
      <label><span>Clasă de importanță-expunere</span>
        <select value={p.snow.importance} onchange={(e) => setImportance(e.currentTarget.value as ImportanceClass)}>
          {#each IMPORTANCE_CLASSES as c}<option value={c.id}>{c.label}</option>{/each}
        </select>
      </label>
    </div>
  </fieldset>

  <fieldset>
    <legend>Zăpadă · CR 1-1-3/2012</legend>
    <p class="hint">
      Se definesc o singură dată și se aplică automat fiecărui element care are bifat „Zăpadă din proiect”,
      cu unghiul α egal cu panta elementului: s = γ<sub>Is</sub>·μ<sub>1</sub>·C<sub>e</sub>·C<sub>t</sub>·s<sub>k</sub>.
    </p>
    <div class="grid">
      <label><span>s<sub>k</sub> pe sol [kN/m²]</span><input type="number" step="0.1" min="0" bind:value={p.snow.s_k} /></label>
      <label><span>Condiții de expunere</span>
        <select bind:value={p.snow.exposure}>{#each EXPOSURES as c}<option value={c.id}>{c.label}</option>{/each}</select>
      </label>
      <label><span>C<sub>t</sub></span><input type="number" step="0.05" min="0" bind:value={p.snow.c_t} /></label>
      <label class="inline"><input type="checkbox" bind:checked={p.snow.snow_guards} /> <span>Parazăpezi / atic (μ ≥ 0,8)</span></label>
    </div>

    <h3>Verificare rapidă: acoperiș în două ape</h3>
    <div class="grid">
      <label><span>α<sub>1</sub> apa stângă [°]</span><input type="number" step="1" min="0" max="90" bind:value={a1} /></label>
      <label><span>α<sub>2</sub> apa dreaptă [°]</span><input type="number" step="1" min="0" max="90" bind:value={a2} /></label>
    </div>
    <table class="input">
      <thead><tr><th>Caz</th><th>μ stânga</th><th>s stânga [kN/m²]</th><th>μ dreapta</th><th>s dreapta [kN/m²]</th></tr></thead>
      <tbody>
        {#each cases as c}
          <tr><td>{c.label}</td><td class="mono">{fmtNum(c.mu_left)}</td><td class="mono">{fmtNum(c.s_left)}</td><td class="mono">{fmtNum(c.mu_right)}</td><td class="mono">{fmtNum(c.s_right)}</td></tr>
        {/each}
      </tbody>
    </table>
  </fieldset>

  <fieldset>
    <legend>Vânt · CR 1-1-4/2012</legend>
    <p class="hint">
      w = γ<sub>Iw</sub>·(c<sub>pe</sub> − c<sub>pi</sub>)·q<sub>p</sub>(z<sub>e</sub>), q<sub>p</sub> = c<sub>e</sub>(z)·q<sub>b</sub>.
      Se aplică automat elementelor cu „Vânt din proiect”, pe zona aleasă la element, ca W+ (presiune) și W− (suctiune).
    </p>
    <div class="grid">
      <label><span>q<sub>b</sub> [kN/m²]</span><input type="number" step="0.05" min="0" bind:value={p.wind.q_b} /></label>
      <label><span>Categoria de teren</span>
        <select bind:value={p.wind.terrain}>{#each TERRAINS as t}<option value={t.id}>{t.label}</option>{/each}</select>
      </label>
      <label><span>z<sub>e</sub> = h, înălțimea construcției (la coamă) [m]</span><input type="number" step="0.5" min="1" bind:value={p.wind.z_e} /></label>
      <label class="inline"><input type="checkbox" bind:checked={p.wind.internal_pressure} /> <span>Presiune interioară c<sub>pi</sub> = +0,2 / −0,3</span></label>
    </div>
    <div class="grid">
      <label class="inline"><input type="checkbox" checked={!!p.wind.building} onchange={(e) => (p.wind.building = e.currentTarget.checked ? { length: 12, width: 10 } : null)} /> <span>Dimensiunile clădirii în plan</span></label>
      {#if p.wind.building}
        <label><span>Lungime, în lungul coamei [m]</span><input type="number" step="0.5" min="1" bind:value={p.wind.building.length} /></label>
        <label><span>Lățime, perpendicular pe coamă [m]</span><input type="number" step="0.5" min="1" bind:value={p.wind.building.width} /></label>
      {/if}
    </div>
    <p class="hint">
      {#if p.wind.building}
        e = min(b, 2h): θ = 0° → e = {fmtNum(Math.min(p.wind.building.length, 2 * p.wind.z_e))} m, θ = 90° → e = {fmtNum(Math.min(p.wind.building.width, 2 * p.wind.z_e))} m.
        Pe căpriori, F/G se pun doar pe fâșia e/10 de la streașină și J pe e/10 lângă coamă, plus pozițiile pentru vânt în lungul coamei (θ = 90°).
      {:else}
        Fără dimensiuni, fiecare zonă se pune pe tot căpriorul (acoperitor).
      {/if}
    </p>
    {#if zones.length}{@const pr = zones[0].wind.profile}
      <p class="mono small">
        c<sub>r</sub>² = {fmtNum(pr.cr2, 3)} · I<sub>v</sub> = {fmtNum(pr.iv, 3)} · c<sub>pq</sub> = {fmtNum(pr.cpq, 3)} · c<sub>e</sub> = {fmtNum(pr.ce, 3)}
        · <strong>q<sub>p</sub> = {fmtNum(pr.qp, 3)} kN/m²</strong> · γ<sub>Iw</sub> = {fmtNum(zones[0].wind.gamma_iw)}
      </p>
    {/if}
    <h3>Verificare rapidă pe zone (α = α<sub>1</sub> de mai sus)</h3>
    <div class="grid">
      <label><span>Acoperiș</span>
        <select bind:value={windRoof}>{#each WIND_ROOFS as r}<option value={r.id}>{r.label}</option>{/each}</select>
      </label>
      <label><span>Aria încărcată [m²]</span><input type="number" step="1" min="0" bind:value={windArea} /></label>
    </div>
    <table class="input">
      <thead><tr><th>Zona</th><th>c<sub>pe</sub> presiune</th><th>c<sub>pe</sub> suctiune</th><th>w presiune [kN/m²]</th><th>w suctiune [kN/m²]</th></tr></thead>
      <tbody>
        {#each zones as z}
          <tr><td>{z.zone}</td><td class="mono">{fmtNum(z.wind.cpe.cpe_pos)}</td><td class="mono">{fmtNum(z.wind.cpe.cpe_neg)}</td><td class="mono">{fmtNum(z.wind.w_pressure, 3)}</td><td class="mono">{fmtNum(z.wind.w_suction, 3)}</td></tr>
        {/each}
      </tbody>
    </table>
    <p class="muted small">La o pantă: înfășurătoarea direcțiilor θ = 0° și 180° (Tabel 4.3a). La două pante: θ = 0° (Tabel 4.4a). Direcția θ = 90° urmează.</p>
  </fieldset>

  <fieldset>
    <legend>Seism · P100-1/2013 simplificat, NP 005-2022</legend>
    <label class="inline"><input type="checkbox" bind:checked={p.seismic.enabled} /> <span>Verifică și gruparea seismică (CR 0 6.4.3.4: G + A<sub>Ed</sub> + ψ<sub>2</sub>·Q)</span></label>
    {#if p.seismic.enabled}{@const s = p.seismic.site}
      <p class="hint">
        Forța orizontală pe căpriori și pe barele fermelor: F = c·(G + 0,4·S), cu c = γ<sub>I,e</sub>·a<sub>g</sub>·β<sub>0</sub>·λ/q
        (palierul spectrului, acoperitor). Se aplică pe două acțiuni, AE+ și AE−, cu k<sub>mod</sub> pentru acțiuni instantanee.
      </p>
      <div class="grid">
        <label><span>a<sub>g</sub> [g] (harta de zonare P100-1)</span><input type="number" step="0.05" min="0" max="0.6" bind:value={s.a_g} /></label>
        <label><span>Factorul de comportare q</span><input type="number" step="0.1" min="1" bind:value={s.q} /></label>
        <label><span>Clasa de ductilitate</span>
          <select bind:value={s.ductility}>{#each DUCTILITY_CLASSES as d}<option value={d.id}>{d.label}</option>{/each}</select>
        </label>
        <label><span>β<sub>0</sub></span><input type="number" step="0.1" min="1" bind:value={s.beta0} /></label>
        <label><span>λ (0,85 peste 2 niveluri, T<sub>1</sub> ≤ T<sub>C</sub>)</span><input type="number" step="0.05" min="0.5" max="1" bind:value={s.lambda} /></label>
        <label class="inline"><input type="checkbox" checked={s.coefficient !== null} onchange={(e) => (s.coefficient = e.currentTarget.checked ? Math.round(seismicCoefficient({ ...s, coefficient: null }) * 1000) / 1000 : null)} /> <span>Coeficient seismic dat direct</span></label>
        {#if s.coefficient !== null}
          <label><span>c (F / greutate)</span><input type="number" step="0.01" min="0" bind:value={s.coefficient} /></label>
        {/if}
      </div>
      <p class="mono small">
        γ<sub>I,e</sub> = {fmtNum(gammaIe(s.importance))} (clasa {s.importance}) · <strong>c = {fmtNum(seismicCoefficient(s), 3)}</strong>
      </p>
      <p class="muted small">
        {#if s.ductility === "dcl"}
          DCL (NP 005 4.5.2): verificări EC5 obișnuite, γ<sub>M</sub> din gruparea fundamentală.
        {:else}
          DCM/DCH (NP 005 4.5.1): bifează „Îmbinări disipative” la îmbinări; acolo capacitatea tijelor scade cu β<sub>sd</sub> = 0,8 în gruparea seismică
          și se verifică ierarhizarea γ<sub>Rd</sub> = 1,2. γ<sub>M</sub> rămâne cel din gruparea fundamentală (acoperitor).
        {/if}
      </p>
    {/if}
  </fieldset>
</dialog>

<style>
  .loads-dialog { border: 1px solid var(--line, #ddd); border-radius: 10px; padding: 18px 22px; width: min(760px, 92vw); max-height: 90vh; overflow: auto; }
  .loads-dialog::backdrop { background: rgb(0 0 0 / 0.25); }
  .loads-dialog header { display: flex; justify-content: space-between; align-items: center; margin-bottom: 8px; }
  .loads-dialog h2 { margin: 0; font-size: 18px; }
  .loads-dialog h3 { font-size: 13px; margin: 14px 0 6px; }
  .loads-dialog fieldset { margin-bottom: 12px; }
</style>
