<script lang="ts">
  // Fundație: talpa izolată sau continuă (presiunea pe teren) și ancorele din beton ale piesei de
  // reazem, pe reacțiunile date pe acțiuni, pe ipoteze sau luate dintr-un model calculat.
  import ChecksPanel from "../element/ChecksPanel.svelte";
  import AnchorsForm from "../nodes/AnchorsForm.svelte";
  import { store } from "../project.svelte";
  import { fmtNum, pct, utilClass, type CheckResult } from "../types";
  import CaseSelect from "../ui/CaseSelect.svelte";
  import Crumb from "../ui/Crumb.svelte";
  import DataLayout from "../ui/DataLayout.svelte";
  import { expandable } from "../ui/expandable";
  import Hint from "../ui/Hint.svelte";
  import { autoRecalc } from "../ui/recalc.svelte";
  import Tabs from "../ui/Tabs.svelte";
  import FootingSketch from "./FootingSketch.svelte";
  import {
    analyzeFoundation, applySource, defaultAnchors, defaultLimits, foundationActions, refreshSource, sizeFoundation, structureReactions, trussReactions, zeroForces,
    type FoundationReport, type ReactionSource,
  } from "./foundation";

  const p = $derived(store.project);
  const js = $derived(p.joints[store.view.index]);
  const fs = $derived(js?.foundation);
  let report = $state<FoundationReport | null>(null);
  let error = $state("");
  let tab: "results" | "data" = $state("results");
  let caseIdx = $state<number | null>(null);
  let message = $state("");

  const actions = $derived(fs ? foundationActions(p, fs) : []);
  $effect(() => {
    if (!fs) return;
    fs.footing.limits ??= defaultLimits();
    fs.footing.gamma_mu ??= 1;
    if (!fs.actions) while (fs.forces.length < p.actions.length) fs.forces.push(zeroForces());
  });

  autoRecalc({
    key: () => (fs ? JSON.stringify([fs.footing, fs.anchors, fs.mode, fs.forces, fs.direct, fs.actions, p.actions]) : null),
    delay: 200,
    reset: () => {
      report = null;
    },
    run: async (stale) => {
      const cur = js;
      if (!cur?.foundation) return;
      try {
        const r = await analyzeFoundation(p, cur.foundation);
        if (stale()) return;
        report = r;
        error = "";
        cur.lastUtil = r.max_utilization;
      } catch (e) {
        if (stale()) return;
        report = null;
        error = String(e);
      }
    },
  });

  const shown = $derived(report ? (caseIdx ?? report.footing.governing) : null);
  const footCase = $derived(report && shown !== null ? (report.footing.cases[shown] ?? null) : null);
  const anchorCase = $derived(report?.anchors && shown !== null ? (report.anchors.cases[shown] ?? null) : null);
  const anchorGov = $derived(report?.anchors && report.anchors.governing !== null ? report.anchors.cases[report.anchors.governing] : null);
  const groups = $derived.by<{ title: string; checks: CheckResult[] }[]>(() => {
    if (!report) return [];
    const out = [{ title: footCase ? `Talpa · ${footCase.name}` : "Talpa", checks: footCase?.checks ?? [] }];
    // ancorele au ipoteza lor determinantă (de regulă ridicarea), alta decât a tălpii
    const ac = caseIdx === null ? anchorGov : anchorCase;
    if (ac) out.push({ title: `Ancorele · ${ac.name}`, checks: ac.checks });
    return out;
  });
  /** utilizarea unei ipoteze: talpa sau ancorele, care e mai mare */
  const caseUtil = (i: number) => Math.max(report?.footing.cases[i]?.utilization ?? 0, report?.anchors?.cases[i]?.utilization ?? 0);
  const top = $derived(report ? [...report.footing.cases.keys()].sort((a, b) => caseUtil(b) - caseUtil(a)).slice(0, 8) : []);

  // ---------- reacțiunile din modele ----------
  let sources = $state<ReactionSource[]>([]);
  let model = $state("");
  let loading = $state(false);
  const models = $derived([
    ...(p.structures ?? []).map((s) => ({ key: `structure:${s.id}`, label: `Structură 3D · ${s.spec.name}` })),
    ...p.trusses.map((t) => ({ key: `truss:${t.id}`, label: `Fermă · ${t.truss.name}` })),
  ]);
  async function loadModel() {
    const [kind, id] = model.split(":");
    if (!id) return;
    loading = true;
    message = "";
    try {
      sources = kind === "structure" ? await structureReactions(p, id) : await trussReactions(p, id);
      if (!sources.length) message = "Modelul nu are reazeme.";
    } catch (e) {
      sources = [];
      message = String(e);
    }
    loading = false;
  }
  function take(s: ReactionSource) {
    if (!fs) return;
    applySource(fs, s, p.actions.length);
    message = `Reacțiunile au fost luate din: ${s.label}.`;
  }
  async function refresh() {
    if (!fs) return;
    loading = true;
    try {
      message = (await refreshSource(p, fs)) ? "Reacțiunile au fost recalculate din model." : "Modelul sau reazemul nu mai există.";
    } catch (e) {
      message = String(e);
    }
    loading = false;
  }
  async function size() {
    if (!fs) return;
    const f = await sizeFoundation(p, fs);
    if (f) {
      fs.footing.b = f.b;
      fs.footing.l = f.l;
      message = fs.footing.kind === "strip" ? `Lățimea minimă: B = ${fmtNum(f.b)} m.` : `Talpa minimă: ${fmtNum(f.b)} × ${fmtNum(f.l)} m.`;
    } else message = "Nicio lățime până la 4 m nu trece: verifică p_conv, forța de ridicare sau excentricitatea.";
  }
  const maxDown = (s: ReactionSource) => s.forces.reduce((a, f) => a + Math.max(f.n, 0), 0);
</script>

{#if js && fs}
  <main class="center">
    <Crumb />
    <div class="title-row">
      <h1>{js.name}</h1>
      {#if report}<span class="muted">{report.footing.title}{report.anchors ? ` · ${report.anchors.title}` : ""}</span>{/if}
    </div>
    <Tabs bind:value={tab} tabs={[{ id: "results", label: "Rezultate" }, { id: "data", label: "Date" }]} />
    {#if error}<p class="bad">{error}</p>{/if}
    {#if message}<p class="muted small" role="status">{message}</p>{/if}

    {#if tab === "results"}
      <figure class="panel" use:expandable>
        <figcaption class="muted small" style="padding-right: 96px">Talpa în plan, cu stâlpul, ancorele și punctul prin care trece rezultanta (roșu); dedesubt, presiunea pe teren la ipoteza afișată.</figcaption>
        <FootingSketch footing={fs.footing} anchors={fs.anchors} result={footCase} />
      </figure>
      {#if report}
        {#if report.footing.cases.length}
          <CaseSelect cases={report.footing.cases.map((c, i) => ({ ...c, utilization: caseUtil(i) }))} governing={top[0] ?? null} bind:value={caseIdx} />
          <table class="mono small">
            <thead><tr><th>Ipoteza</th><th>N total [kN]</th><th>e<sub>x</sub> / e<sub>y</sub> [m]</th><th>p<sub>ef</sub> [kPa]</th><th>p<sub>max</sub> [kPa]</th><th>Zona activă</th><th>Talpă</th>{#if report.anchors}<th>Ancore</th>{/if}</tr></thead>
            <tbody>
              {#each top as i}
                {@const c = report.footing.cases[i]}
                {@const a = report.anchors?.cases[i]}
                <tr class:governing={i === report.footing.governing}>
                  <td>{c.name}{c.seismic ? " (seism)" : ""}</td><td>{fmtNum(c.n_total, 1)}</td><td>{fmtNum(c.e_x, 3)} / {fmtNum(c.e_y, 3)}</td>
                  <td>{fmtNum(c.p_mean, 0)}</td><td>{Number.isFinite(c.p_max) ? fmtNum(c.p_max, 0) : "∞"}</td><td>{fmtNum(c.active * 100, 0)}%</td>
                  <td class={utilClass(c.utilization)}>{pct(c.utilization)}</td>
                  {#if a}<td class={utilClass(a.utilization)}>{pct(a.utilization)}</td>{/if}
                </tr>
              {/each}
            </tbody>
          </table>
          <p class="muted small">Greutatea tălpii: {fmtNum(report.footing.weight, 1)} {fs.footing.kind === "strip" ? "kN/m" : "kN"}. N total = forța din structură + 1,35 × greutatea tălpii.{report.footing.cases.length > 8 ? ` Sunt afișate cele mai solicitate 8 din ${report.footing.cases.length} ipoteze.` : ""}</p>
        {:else}
          <p class="muted">Nicio ipoteză: completează reacțiunile în „Date”.</p>
        {/if}
        {#each report.footing.notes as n}<p class="muted small">{n}</p>{/each}
        {#if report.anchors}
          <h3 class="sub">Ancorele</h3>
          <p class="small">Betonul luat din talpă: grosime {fmtNum(report.anchors.concrete.h, 0)} mm, margini față de stâlp x− {fmtNum(report.anchors.concrete.edges[0], 0)}, x+ {fmtNum(report.anchors.concrete.edges[1], 0)}{#if fs.footing.kind === "pad"}, y− {fmtNum(report.anchors.concrete.edges[2], 0)}, y+ {fmtNum(report.anchors.concrete.edges[3], 0)}{/if} mm.</p>
          {#each report.anchors.notes as n}<p class="muted small">{n}</p>{/each}
        {/if}
      {/if}
    {/if}

    {#if tab === "data"}
      <DataLayout sections={[{ id: "fd-s1", label: "Talpa" }, { id: "fd-s2", label: "Terenul și limitele" }, { id: "fd-s3", label: "Reacțiunile" }, { id: "fd-s4", label: "Ancorele în beton" }]}>
        <fieldset id="fd-s1" class="sec">
          <legend>Talpa</legend>
          <div class="grid">
            <label><span>Nume</span><input bind:value={js.name} /></label>
            <label><span>Tip</span>
              <select bind:value={fs.footing.kind}><option value="pad">izolată (sub stâlp)</option><option value="strip">continuă (sub perete), pe metru</option></select>
            </label>
            <label><span>Lățimea B, pe x [m]</span><input type="number" min="0.2" step="0.05" bind:value={fs.footing.b} /></label>
            {#if fs.footing.kind === "pad"}<label><span>Lungimea L, pe y [m]</span><input type="number" min="0.2" step="0.05" bind:value={fs.footing.l} /></label>{/if}
            <label><span>Înălțimea blocului H [m]</span><input type="number" min="0.2" step="0.05" bind:value={fs.footing.h} /></label>
            <label><span>Stâlpul față de centru, pe x [m]</span><input type="number" step="0.05" bind:value={fs.footing.offset_x} /></label>
            {#if fs.footing.kind === "pad"}<label><span>pe y [m]</span><input type="number" step="0.05" bind:value={fs.footing.offset_y} /></label>{/if}
            <label><span>Greutatea betonului [kN/m³]</span><input type="number" min="0" step="1" bind:value={fs.footing.gamma_c} /></label>
            <label><span>Altă greutate pe talpă [{fs.footing.kind === "strip" ? "kN/m" : "kN"}]</span><input type="number" min="0" step="0.5" bind:value={fs.footing.extra_weight} /></label>
          </div>
          <button class="small" onclick={size}>Alege lățimea minimă</button>
          <Hint>„Alege lățimea minimă” caută cel mai mic B (din 5 în 5 cm) la care trec toate verificările tălpii; la talpa izolată L crește odată cu B, în același raport, iar p<sub>conv</sub> rămâne cel dat (corecția de lățime se reface de mână dacă B se schimbă mult). Greutatea tălpii se adaugă singură.</Hint>
        </fieldset>

        <fieldset id="fd-s2" class="sec">
          <legend>Terenul și limitele</legend>
          <div class="grid">
            <label><span>p<sub>conv</sub> de calcul [kPa]</span><input type="number" min="10" step="10" bind:value={fs.footing.p_conv} /></label>
            <label><span>Frecarea talpă–teren μ</span><input type="number" min="0" max="1" step="0.05" bind:value={fs.footing.mu} /></label>
            <label><span>Coeficient parțial pe frecare γ<sub>μ</sub></span><input type="number" min="1" step="0.05" bind:value={fs.footing.gamma_mu} /></label>
            <label><span>p<sub>ef</sub> / p<sub>conv</sub> cel mult</span><input type="number" min="0.5" step="0.05" bind:value={fs.footing.limits.mean} /></label>
            <label><span>p<sub>max</sub> / p<sub>conv</sub>, excentric pe o direcție</span><input type="number" min="0.5" step="0.05" bind:value={fs.footing.limits.one_way} /></label>
            <label><span>pe două direcții</span><input type="number" min="0.5" step="0.05" bind:value={fs.footing.limits.two_way} /></label>
            <label><span>Adaos în gruparea seismică</span><input type="number" min="0" step="0.05" bind:value={fs.footing.limits.seismic_bonus} /></label>
            <label><span>(e<sub>x</sub>/B)² + (e<sub>y</sub>/L)² cel mult</span><input type="number" min="0.01" step="0.01" bind:value={fs.footing.limits.eccentricity} /></label>
          </div>
          <Hint>
            p<sub>conv</sub> se ia din studiul geotehnic, cu corecțiile de lățime și de adâncime deja făcute (NP 112-2014, Anexa D: p<sub>conv</sub> = p̄<sub>conv</sub> + C<sub>B</sub> + C<sub>D</sub>, valorile de bază fiind pentru B = 1 m și D = 2 m; la adâncimi mai mici corecția scade presiunea).
            Limitele implicite sunt cele din tabelul I.5: 1,0 / 1,2 / 1,4 din p<sub>conv</sub>, cu 0,2 în plus în gruparea seismică, și 1/9 la excentricitate (I.14a). Separat se verifică aria comprimată: toată talpa în gruparea fundamentală; peste 75% în cea seismică, cu aria efectivă peste 50% (I.6.1.1).
            Frecarea μ, orientativ (tabelul G.1): argile 0,20–0,30 după consistență; argile nisipoase, nisipuri argiloase, pământuri prăfoase 0,30; nisip fin 0,40; nisip mijlociu și mare 0,45; pietriș 0,50; stâncă 0,60. Lunecarea se verifică cu H ≤ μ·N/γ<sub>μ</sub>: γ<sub>μ</sub> = 1,0 pentru valorile din tabelul G.1 (γ<sub>R;h</sub> = 1,0 în anexa națională SR EN 1997-1, tabelul A.5 (RO)); pune 1,25 dacă μ este tan δ caracteristic din încercări (setul M2).
            La ridicare, încărcările permanente care apasă și greutatea tălpii intră cu 0,9 (tabelul A.15 (RO)).
          </Hint>
        </fieldset>

        <fieldset id="fd-s3" class="sec">
          <legend>Reacțiunile</legend>
          <div class="grid">
            <label class="wide"><span>Ia reacțiunile dintr-un model calculat</span>
              <select bind:value={model} onchange={loadModel}>
                <option value="">— alege structura 3D sau ferma —</option>
                {#each models as m}<option value={m.key}>{m.label}</option>{/each}
              </select>
            </label>
            {#if fs.source}<button class="small" onclick={refresh} disabled={loading}>Recalculează din „{fs.source.label}”</button>{/if}
          </div>
          {#if loading}<p class="muted small">Se calculează modelul…</p>{/if}
          {#if sources.length}
            <table class="mono small">
              <thead><tr><th>Reazemul</th><th>Σ apăsare caracteristică [kN]</th><th></th></tr></thead>
              <tbody>
                {#each sources as s}
                  <tr><td>{s.label}</td><td>{fmtNum(maxDown(s), 1)}</td><td><button class="small" onclick={() => take(s)}>Folosește</button></td></tr>
                {/each}
              </tbody>
            </table>
          {/if}
          <div role="group" aria-label="Mod reacțiuni" class="segmented">
            <button class:active={fs.mode === "actions"} aria-pressed={fs.mode === "actions"} onclick={() => (fs.mode = "actions")}>Caracteristice pe acțiuni (CR 0)</button>
            <button class:active={fs.mode === "direct"} aria-pressed={fs.mode === "direct"} onclick={() => (fs.mode = "direct")}>Valori de calcul directe</button>
          </div>
          {#if fs.mode === "actions"}
            {#if fs.actions}<p class="muted small">Acțiunile sunt cele ale modelului din care vin reacțiunile. <button class="link small" onclick={() => { fs.actions = null; fs.source = null; fs.forces = p.actions.map(() => zeroForces()); }}>Treci pe acțiunile proiectului</button></p>{/if}
            <table class="input">
              <thead><tr><th>Acțiune</th><th>N ↓ [kN]</th><th>H<sub>x</sub> [kN]</th>{#if fs.footing.kind === "pad"}<th>H<sub>y</sub> [kN]</th>{/if}<th>M<sub>x</sub> [kNm]</th>{#if fs.footing.kind === "pad"}<th>M<sub>y</sub> [kNm]</th>{/if}</tr></thead>
              <tbody>
                {#each actions as a, i}
                  {#if fs.forces[i]}
                    <tr>
                      <td>{a.name}</td>
                      <td><input type="number" step="0.5" aria-label="N {a.name}" bind:value={fs.forces[i].n} /></td>
                      <td><input type="number" step="0.5" aria-label="Hx {a.name}" bind:value={fs.forces[i].hx} /></td>
                      {#if fs.footing.kind === "pad"}<td><input type="number" step="0.5" aria-label="Hy {a.name}" bind:value={fs.forces[i].hy} /></td>{/if}
                      <td><input type="number" step="0.5" aria-label="Mx {a.name}" bind:value={fs.forces[i].mx} /></td>
                      {#if fs.footing.kind === "pad"}<td><input type="number" step="0.5" aria-label="My {a.name}" bind:value={fs.forces[i].my} /></td>{/if}
                    </tr>
                  {/if}
                {/each}
              </tbody>
            </table>
          {:else}
            <table class="input">
              <thead><tr><th>Ipoteza</th><th>Seism</th><th>N ↓ [kN]</th><th>H<sub>x</sub></th>{#if fs.footing.kind === "pad"}<th>H<sub>y</sub></th>{/if}<th>M<sub>x</sub> [kNm]</th>{#if fs.footing.kind === "pad"}<th>M<sub>y</sub></th>{/if}<th></th></tr></thead>
              <tbody>
                {#each fs.direct as d, i}
                  <tr>
                    <td><input aria-label="Nume ipoteză" bind:value={d.name} /></td>
                    <td><input type="checkbox" aria-label="Gruparea seismică" bind:checked={d.seismic} /></td>
                    <td><input type="number" step="0.5" aria-label="N" bind:value={d.n} /></td>
                    <td><input type="number" step="0.5" aria-label="Hx" bind:value={d.hx} /></td>
                    {#if fs.footing.kind === "pad"}<td><input type="number" step="0.5" aria-label="Hy" bind:value={d.hy} /></td>{/if}
                    <td><input type="number" step="0.5" aria-label="Mx" bind:value={d.mx} /></td>
                    {#if fs.footing.kind === "pad"}<td><input type="number" step="0.5" aria-label="My" bind:value={d.my} /></td>{/if}
                    <td><button class="small ghost" aria-label="Șterge ipoteza" onclick={() => fs.direct.splice(i, 1)}>✕</button></td>
                  </tr>
                {/each}
              </tbody>
            </table>
            <button class="dashed" onclick={() => fs.direct.push({ name: `Ipoteza ${fs.direct.length + 1}`, seismic: false, n: 0, hx: 0, hy: 0, mx: 0, my: 0 })}>+ Ipoteză</button>
          {/if}
          <Hint>Forțele sunt cele cu care structura apasă pe talpă, la fața de sus a betonului, în dreptul stâlpului: N pozitiv în jos (negativ = ridicare), H<sub>x</sub> și H<sub>y</sub> orizontale, M<sub>x</sub> momentul care împinge rezultanta spre +x, M<sub>y</sub> spre +y. La talpa continuă, pe metru de perete. Forța orizontală își adaugă singură momentul H·H<sub>bloc</sub> la baza tălpii.</Hint>
        </fieldset>

        <fieldset id="fd-s4" class="sec">
          <legend>Ancorele în beton</legend>
          {#if fs.anchors}
            <AnchorsForm anchors={fs.anchors} origin="poziția stâlpului" fixedConcrete />
            <button class="small ghost" onclick={() => (fs.anchors = null)}>Fără ancore</button>
            <Hint>Grosimea și marginile betonului se iau din talpă, nu se mai dau aici. Ancorele duc ridicarea, momentele și forța orizontală din aceleași ipoteze ca talpa (SR EN 1992-4: oțel, smulgere, con de beton, despicare, pryout, cedarea marginii).</Hint>
          {:else}
            <button class="dashed" onclick={() => (fs.anchors = defaultAnchors())}>+ Ancore pentru piesa de reazem</button>
          {/if}
        </fieldset>
      </DataLayout>
    {/if}
  </main>
  <ChecksPanel {groups} title="Verificări" />
{/if}

<style>
  .sub { font-size: 14px; margin: 14px 0 6px; }
</style>
