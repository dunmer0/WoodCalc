<script lang="ts">
  import DataLayout from "../ui/DataLayout.svelte";
  import Hint from "../ui/Hint.svelte";
  import { expandable } from "../ui/expandable";
  // Conector metalic gata făcut (colțar, papuc, ancoră, placă): capacitățile din ETA pe direcții.
  import { analyzeConnector } from "../api";
  import ChecksPanel from "../element/ChecksPanel.svelte";
  import Crumb from "../ui/Crumb.svelte";
  import ConnectorSketch from "./ConnectorSketch.svelte";
  import FastenerForm from "./FastenerForm.svelte";
  import { connectorFromEta, connectorFromProduct, store } from "../project.svelte";
  import { ETA_CONNECTORS, etaLabel } from "./connectorsEta";
  import { CONNECTOR_KINDS, CONNECTOR_PRODUCTS, DURATIONS, durationLabel, fmtNum, pct, utilClass, type CheckResult, type ConnectorReport, type MaterialEntry } from "../types";

  let { materials }: { materials: MaterialEntry[] } = $props();
  const js = $derived(store.project.joints[store.view.index]);
  const cs = $derived(js?.connector);
  let report = $state<ConnectorReport | null>(null);
  let error = $state("");
  let mode = $state<"actions" | "direct">("actions");

  $effect(() => {
    if (!cs) return;
    const nd = cs.spec.capacities.length;
    while (cs.forces.length < store.project.actions.length) cs.forces.push(Array(nd).fill(0));
    for (const row of cs.forces) while (row.length < nd) row.push(0);
    for (const c of cs.direct) while (c.forces.length < nd) c.forces.push(0);
  });

  let timer: ReturnType<typeof setTimeout> | undefined;
  let lastKey = "";
  $effect(() => {
    if (!cs) return;
    const key = JSON.stringify([cs.spec, mode, cs.forces, cs.direct, store.project.actions]);
    if (key === lastKey) return;
    clearTimeout(timer);
    timer = setTimeout(() => recalc(key), 200);
  });
  $effect(() => {
    store.view.index;
    report = null;
    lastKey = "";
  });

  // numărul cererii: un răspuns mai vechi (mai lent) nu îl suprascrie pe cel nou
  let reqSeq = 0;
  async function recalc(key: string) {
    lastKey = key;
    const my = ++reqSeq;
    const cur = js;
    if (!cur?.connector) return;
    try {
      const actions = $state.snapshot(store.project.actions).map((a) => ({ ...a, exclusive_group: a.exclusive_group || null }));
      const s = $state.snapshot(cur.connector.spec);
      const r = mode === "actions"
        ? await analyzeConnector(s, actions, $state.snapshot(cur.connector.forces).slice(0, actions.length), [])
        : await analyzeConnector(s, [], [], $state.snapshot(cur.connector.direct));
      if (my !== reqSeq) return;
      report = r;
      error = "";
      cur.lastUtil = r.max_utilization;
    } catch (e) {
      if (my !== reqSeq) return;
      report = null;
      error = String(e);
    }
  }

  function choose(model: string) {
    const p = CONNECTOR_PRODUCTS.find((x) => x.model === model);
    if (!p || !js) return;
    js.connector = connectorFromProduct(p, js.connector);
    js.name = `${js.name.split(" · ")[0]} · ${p.model}`;
  }
  const etaFamilies = [...new Set(ETA_CONNECTORS.map((c) => c.family))];
  function chooseEta(id: string) {
    const c = ETA_CONNECTORS.find((x) => x.id === id);
    if (!c || !js) return;
    js.connector = connectorFromEta(c, js.connector);
    js.name = `${js.name.split(" · ")[0]} · ${c.model}`;
  }
  const nullable = (v: number | string) => (v === "" || v === null || Number.isNaN(Number(v)) ? null : Number(v));

  const groups = $derived.by<{ title: string; checks: CheckResult[] }[]>(() => {
    if (!report) return [];
    const g = report.governing !== null ? report.cases[report.governing] : null;
    return [{ title: g ? `Ipoteza determinantă · ${g.name}` : "Ipoteze", checks: g?.checks ?? [] }];
  });
  let jtab: "results" | "data" = $state("results");
</script>

{#if js && cs}
  <main class="center">
    <Crumb />
    <div class="title-row">
      <h1>{js.name}</h1>
      {#if report}<span class="muted">{report.title}{cs.spec.eta ? ` · ${cs.spec.eta}` : ""}</span>{/if}
    </div>
    <div role="tablist" class="tabs">
      <button role="tab" aria-selected={jtab === "results"} class:active={jtab === "results"} onclick={() => (jtab = "results")}>Rezultate</button>
      <button role="tab" aria-selected={jtab === "data"} class:active={jtab === "data"} onclick={() => (jtab = "data")}>Date</button>
    </div>
    {#if error}<p class="bad">{error}</p>{/if}

    <figure class="panel" use:expandable>
      <figcaption class="muted small">Conectorul, cuiele de pe fiecare latură și direcțiile forțelor, cu numele din ETA. Forțele se dau pe tot grupul de conectori, pe fiecare direcție.</figcaption>
      <ConnectorSketch spec={cs.spec} dims={cs.dims} />
    </figure>

    {#if jtab === "results"}
    {#if report}
      <table class="mono small">
        <thead><tr><th>Direcția</th><th>R<sub>k</sub> [kN]</th><th>R<sub>k,oțel</sub> [kN]</th><th>Sursa</th></tr></thead>
        <tbody>
          {#each report.directions as d}
            <tr><td>{d.direction}</td><td>{fmtNum(d.r_k)}</td><td>{d.r_k_steel !== null ? fmtNum(d.r_k_steel) : "—"}</td>
              <td class={d.declared ? "" : d.r_k > 0 ? "warn" : "bad"}>{d.declared ? "ETA" : d.r_k > 0 ? "estimare din cuie" : "lipsește (ETA)"}</td></tr>
          {/each}
        </tbody>
      </table>
      <table class="mono small">
        <thead><tr><th>Latura</th><th>Cuie</th><th>F<sub>v,Rk</sub> / cui [kN]</th><th>n·F<sub>v,Rk</sub> [kN]</th><th>Mod</th></tr></thead>
        <tbody>
          {#each report.flanges as f}<tr><td>{f.name}</td><td>{f.count}</td><td>{fmtNum(f.f_v_rk, 3)}</td><td>{fmtNum(f.r_k)}</td><td>{f.mode}</td></tr>{/each}
        </tbody>
      </table>
      <table class="mono small">
        <thead><tr><th>Ipoteza</th><th>Durată · k<sub>mod</sub></th><th>Utilizare</th></tr></thead>
        <tbody>
          {#each [...report.cases.keys()].sort((a, b) => report!.cases[b].utilization - report!.cases[a].utilization).slice(0, 8) as i}
            {@const c = report.cases[i]}
            <tr class:governing={i === report.governing}><td>{c.name}</td><td>{durationLabel(c.duration)} · {c.k_mod}</td><td class={utilClass(c.utilization)}>{pct(c.utilization)}</td></tr>
          {/each}
        </tbody>
      </table>
      {#each report.notes as n}<p class="muted small">{n}</p>{/each}
      {#if cs.eta_id}{#each cs.eta_notes ?? [] as n}<p class="muted small">{n}</p>{/each}{/if}
    {/if}

    {/if}
    {#if jtab === "data"}
    <DataLayout sections={[{ id: "cn-s1", label: "Conectorul" }, { id: "cn-s2", label: "Capacități caracteristice din ETA (pe un conector)" }, { id: "cn-s3", label: "Cuiele pe fiecare latură" }, { id: "cn-s4", label: "Forțe pe direcții (pe tot grupul)" }]}>
      <fieldset id="cn-s1" class="sec">
        <legend>Conectorul</legend>
        <div class="grid">
          <label><span>Nume</span><input bind:value={js.name} /></label>
          <label><span>Produs din bibliotecă</span>
            <select value={cs.spec.model} onchange={(e) => { choose(e.currentTarget.value); if (cs) cs.eta_id = undefined; }}>
              {#each CONNECTOR_KINDS as k}
                {@const list = CONNECTOR_PRODUCTS.filter((p) => p.kind === k.id)}
                {#if list.length}<optgroup label={k.label}>{#each list as p}<option value={p.model}>{p.model}</option>{/each}</optgroup>{/if}
              {/each}
              {#if !CONNECTOR_PRODUCTS.some((p) => p.model === cs.spec.model)}<option value={cs.spec.model}>{cs.spec.model}</option>{/if}
            </select>
          </label>
          <label class="wide"><span>Din ETA Rothoblaas (valori completate)</span>
            <select value={cs.eta_id ?? ""} onchange={(e) => chooseEta(e.currentTarget.value)}>
              <option value="">— alege produsul, schema și tijele —</option>
              {#each etaFamilies as fam}
                <optgroup label={fam}>{#each ETA_CONNECTORS.filter((c) => c.family === fam) as c}<option value={c.id}>{etaLabel(c)}</option>{/each}</optgroup>
              {/each}
            </select>
          </label>
          <label><span>Model (cum apare în ETA)</span><input bind:value={cs.spec.model} /></label>
          <label><span>Agrement (ETA)</span><input placeholder="ex. ETA-22/0631" bind:value={cs.spec.eta} /></label>
          <label><span>Conectori care lucrează împreună</span><input type="number" min="1" max="20" bind:value={cs.spec.count} /></label>
          <label><span>Grosimea tablei [mm]</span><input type="number" min="0.5" step="0.5" bind:value={cs.spec.plate_t} /></label>
          <label><span>Clasa de exploatare</span>
            <select bind:value={cs.spec.service_class}><option value="SC1">1</option><option value="SC2">2</option><option value="SC3">3</option></select>
          </label>
          <label><span>Interacțiunea direcțiilor</span>
            <select bind:value={cs.spec.interaction}><option value="linear">liniară Σ F/R ≤ 1</option><option value="quadratic">pătratică Σ (F/R)² ≤ 1</option></select>
          </label>
        </div>
      </fieldset>

      <fieldset id="cn-s2" class="sec">
        <legend>Capacități caracteristice din ETA (pe un conector)</legend>
        <table class="input">
          <thead><tr><th>Direcția</th><th>R<sub>k</sub> lemn / tije [kN]</th><th>R<sub>k</sub> oțel [kN]</th><th>Estimare din cuie (gol = estimare)</th></tr></thead>
          <tbody>
            {#each cs.spec.capacities as c, i}
              <tr>
                <td><input aria-label="Direcția" bind:value={c.direction} /></td>
                <td><input type="number" step="0.1" min="0" aria-label="Rk {c.direction}" value={c.r_k ?? ""} oninput={(e) => (c.r_k = nullable(e.currentTarget.value))} /></td>
                <td><input type="number" step="0.1" min="0" aria-label="Rk oțel {c.direction}" value={c.r_k_steel ?? ""} oninput={(e) => (c.r_k_steel = nullable(e.currentTarget.value))} /></td>
                <td class="flags">
                  {#each cs.spec.flanges as f, k}
                    <label class="inline small"><input type="checkbox" checked={c.shear_flanges.includes(k)} onchange={(e) => (c.shear_flanges = e.currentTarget.checked ? [...c.shear_flanges, k] : c.shear_flanges.filter((x) => x !== k))} /> {f.name}</label>
                  {/each}
                </td>
                <td><button class="small ghost" aria-label="Șterge direcția" onclick={() => { cs.spec.capacities.splice(i, 1); for (const r of cs.forces) r.splice(i, 1); for (const d of cs.direct) d.forces.splice(i, 1); }}>✕</button></td>
              </tr>
            {/each}
          </tbody>
        </table>
        <button class="dashed" onclick={() => cs.spec.capacities.push({ direction: `F${cs.spec.capacities.length + 1}`, r_k: null, r_k_steel: null, shear_flanges: [] })}>+ Direcție</button>
        <Hint>
          R<sub>d</sub> = min(k<sub>mod</sub>·R<sub>k</sub>/γ<sub>M</sub> ; R<sub>k,oțel</sub>/γ<sub>M0</sub>), γ<sub>M</sub> = 1,3, γ<sub>M0</sub> = 1,0. Valorile depind de cuiele folosite
          (cuie ancoră / șuruburi, număr complet sau parțial) și de clasa lemnului din ETA. Unde lipsesc, capacitatea se poate estima din cuiele care lucrează la forfecare
          pe direcția respectivă (n·F<sub>v,Rk</sub>, EC5 8.9); ridicarea la colțare și forțele laterale la papuci depind de îndoirea tablei, deci acolo e nevoie de ETA.
        </Hint>
      </fieldset>

      <fieldset id="cn-s3" class="sec">
        <legend>Cuiele pe fiecare latură</legend>
        {#each cs.spec.flanges as f}
          <h4>{f.name}</h4>
          <div class="grid">
            <label><span>Număr de cuie</span><input type="number" min="0" max="80" bind:value={f.count} /></label>
            <label><span>Lemnul: material</span><select bind:value={f.member.material}>{#each materials as m}<option value={m.id}>{m.name}</option>{/each}</select></label>
            <label><span>grosime [mm]</span><input type="number" min="1" bind:value={f.member.t} /></label>
          </div>
          <FastenerForm bind:fastener={f.fastener} kinds={["nail_ring", "nail_smooth", "screw"]} />
        {/each}
      </fieldset>

      <fieldset id="cn-s4" class="sec">
        <legend>Forțe pe direcții (pe tot grupul)</legend>
        <div role="group" aria-label="Mod forțe" class="segmented">
          <button class:active={mode === "actions"} aria-pressed={mode === "actions"} onclick={() => (mode = "actions")}>Caracteristice pe acțiuni (CR 0)</button>
          <button class:active={mode === "direct"} aria-pressed={mode === "direct"} onclick={() => (mode = "direct")}>Valori de calcul directe</button>
        </div>
        {#if mode === "actions"}
          <table class="input">
            <thead><tr><th>Acțiune</th>{#each cs.spec.capacities as c}<th>{c.direction} [kN]</th>{/each}</tr></thead>
            <tbody>
              {#each store.project.actions as a, i}
                {#if cs.forces[i]}
                  <tr><td>{a.name}</td>{#each cs.spec.capacities as c, k}<td><input type="number" step="0.1" aria-label="{c.direction} {a.name}" bind:value={cs.forces[i][k]} /></td>{/each}</tr>
                {/if}
              {/each}
            </tbody>
          </table>
        {:else}
          <table class="input">
            <thead><tr><th>Ipoteza</th><th>Durată</th>{#each cs.spec.capacities as c}<th>{c.direction} [kN]</th>{/each}<th></th></tr></thead>
            <tbody>
              {#each cs.direct as d, i}
                <tr>
                  <td><input aria-label="Nume ipoteză" bind:value={d.name} /></td>
                  <td><select aria-label="Durată" bind:value={d.duration}>{#each DURATIONS as x}<option value={x.id}>{x.label}</option>{/each}</select></td>
                  {#each cs.spec.capacities as c, k}<td><input type="number" step="0.1" aria-label={c.direction} bind:value={d.forces[k]} /></td>{/each}
                  <td><button class="small ghost" aria-label="Șterge ipoteza" onclick={() => cs.direct.splice(i, 1)}>✕</button></td>
                </tr>
              {/each}
            </tbody>
          </table>
          <button class="dashed" onclick={() => cs.direct.push({ name: `Ipoteza ${cs.direct.length + 1}`, duration: "short_term", forces: cs.spec.capacities.map(() => 0) })}>+ Ipoteză</button>
        {/if}
        <Hint>O forță negativă (în sens opus direcției) nu încarcă direcția; pentru ambele sensuri pune două direcții (ex. F1 ridicare și F1 apăsare), fiecare cu R<sub>k</sub>-ul ei din ETA.</Hint>
      </fieldset>
    </DataLayout>
    {/if}
  </main>
  <ChecksPanel {groups} />
{/if}

<style>
  .flags { display: flex; flex-direction: column; gap: 2px; }
  .flags label { display: flex; align-items: center; gap: 6px; font-size: 12px; }
  .flags input[type="checkbox"] { width: auto; height: auto; margin: 0; }
</style>
