<script lang="ts">
  // Papuc metalic sudat (plăci laterale + placă de bază + rigidizări + ancore): șabloane
  // parametrice, verificări EC5 pe tije și lemn, EN 1993-1-8 pe suduri / placă, ancore din ETA.
  import ChecksPanel from "./ChecksPanel.svelte";
  import FastenerForm from "./FastenerForm.svelte";
  import ShoeDrawing from "./ShoeDrawing.svelte";
  import { PLATE_STEELS, type FastenerGroup } from "./nodes";
  import { store } from "./project.svelte";
  import { ANCHOR_KINDS, ANCHOR_SIZES, ANCHOR_STEELS, anchorGrid, analyzeShoe, catalogAnchor, SHOE_TEMPLATES, zeroShoe, type ShoeReport } from "./shoe";
  import { defaultFastener, DURATIONS, FASTENER_KINDS, fmtNum, pct, utilClass, type CheckResult, type MaterialEntry } from "./types";

  let { materials }: { materials: MaterialEntry[] } = $props();
  const js = $derived(store.project.joints[store.selectedJoint ?? 0]);
  const ss = $derived(js?.shoe);
  let report = $state<ShoeReport | null>(null);
  let error = $state("");
  let caseIdx = $state<number | null>(null);

  // acțiunile: ale papucului (preluat din model) sau ale proiectului
  const actionList = $derived(ss?.actions ?? store.project.actions);
  $effect(() => {
    if (!ss) return;
    while (ss.forces.length < actionList.length) ss.forces.push(zeroShoe());
  });

  let timer: ReturnType<typeof setTimeout> | undefined;
  let lastKey = "";
  $effect(() => {
    if (!ss) return;
    const key = JSON.stringify([ss.spec, js.mode, ss.forces, ss.direct, actionList]);
    if (key === lastKey) return;
    clearTimeout(timer);
    timer = setTimeout(() => recalc(key), 200);
  });
  $effect(() => {
    store.selectedJoint;
    report = null;
    lastKey = "";
    caseIdx = null;
  });

  async function recalc(key: string) {
    lastKey = key;
    const cur = js;
    if (!cur?.shoe) return;
    try {
      const actions = $state.snapshot(cur.shoe.actions ?? store.project.actions).map((a) => ({ ...a, exclusive_group: a.exclusive_group || null }));
      const s = $state.snapshot(cur.shoe.spec);
      const r = cur.mode === "actions"
        ? await analyzeShoe(s, actions, $state.snapshot(cur.shoe.forces).slice(0, actions.length), [])
        : await analyzeShoe(s, [], [], $state.snapshot(cur.shoe.direct));
      report = r;
      error = "";
      cur.lastUtil = r.max_utilization;
      if (caseIdx !== null && caseIdx >= r.cases.length) caseIdx = null;
    } catch (e) {
      report = null;
      error = String(e);
    }
  }

  const shown = $derived(report ? (caseIdx ?? report.governing ?? 0) : 0);
  const result = $derived(report?.cases[shown] ?? null);
  const nodeCase = $derived(report?.node.cases[shown] ?? null);
  const groups = $derived.by<{ title: string; checks: CheckResult[] }[]>(() => {
    if (!report) return [];
    const out = [{ title: "Alcătuire", checks: report.geometry }];
    if (result) for (const [t, c] of result.groups) if (c.length) out.push({ title: `${t} · ${result.name}`, checks: c });
    return out;
  });

  // ---------------- editare ----------------
  let template = $state(SHOE_TEMPLATES[0].id);
  function applyTemplate() {
    const t = SHOE_TEMPLATES.find((x) => x.id === template);
    if (t && ss) ss.spec = t.make();
  }
  const steelLabel = $derived(PLATE_STEELS.find((s) => s.f_y === ss?.spec.f_y)?.label ?? "");
  function setSteel(label: string) {
    const s = PLATE_STEELS.find((x) => x.label === label);
    if (s && ss) { ss.spec.f_y = s.f_y; ss.spec.f_u = s.f_u; }
  }
  function setGussets(on: boolean) {
    ss!.spec.gussets = on ? { count: 2, t: 6, width: 50, height: 100 } : null;
  }
  function setAnchors(on: boolean) {
    ss!.spec.anchors = on ? { ...catalogAnchor(0, 16), positions: anchorGrid(2, 2, 200, 200), n_rd: 0, v_rd: 0, f_ck: 20, concrete: { h: 0, edges: [0, 0, 0, 0] } } : null;
  }
  let catKind = $state(0);
  let catSize = $state(16);
  function applyCatalog() {
    const a = ss?.spec.anchors;
    if (!a) return;
    const c = catalogAnchor(catKind, catSize);
    a.label = c.label; a.d = c.d; a.design = c.design;
  }
  function setDesignMode(calc: boolean) {
    const a = ss?.spec.anchors;
    if (!a) return;
    if (calc) a.design = catalogAnchor(0, a.d).design;
    else { a.design = null; if (!a.n_rd) a.n_rd = 10; if (!a.v_rd) a.v_rd = 10; }
  }
  const anchorSteel = $derived(ANCHOR_STEELS.find((x) => x.f_uk === ss?.spec.anchors?.design?.f_uk && x.f_yk === ss?.spec.anchors?.design?.f_yk)?.label ?? "");
  function setAnchorSteel(label: string) {
    const st = ANCHOR_STEELS.find((x) => x.label === label);
    const d = ss?.spec.anchors?.design;
    if (st && d) { d.f_uk = st.f_uk; d.f_yk = st.f_yk; }
  }
  let grid = $state({ nx: 2, ny: 2, sx: 280, sy: 280 });
  function applyGrid() {
    if (ss?.spec.anchors) ss.spec.anchors.positions = anchorGrid(grid.nx, grid.ny, grid.sx, grid.sy);
  }
  function addGroup() {
    const g: FastenerGroup = { fastener: { ...defaultFastener("screw"), d: 8, length: 80 }, link: { kind: "plate" }, rows: 2, per_row: 2, a1: 60, a2: 60, a3: 80, offset: 0, plate_position: "both_faces_single" };
    ss!.spec.groups.push(g);
  }
  const anchorText = $derived(ss?.spec.anchors ? ss.spec.anchors.positions.map((p) => `${Math.round(p[0])} ${Math.round(p[1])}`).join("\n") : "");
  function applyAnchorText(text: string) {
    if (!ss?.spec.anchors) return;
    ss.spec.anchors.positions = text
      .split(/\n|;/)
      .map((l) => l.trim().split(/[\s,]+/).map(Number))
      .filter((a) => a.length >= 2 && a.every((x) => Number.isFinite(x)))
      .map((a) => [a[0], a[1]]);
  }
</script>

{#if js && ss}
  <main class="center">
    <div class="title-row">
      <h1>{js.name}</h1>
      <span class="muted">papuc sudat · {ss.spec.groups.reduce((s, g) => s + g.rows * g.per_row, 0)} tije{ss.spec.anchors ? ` · ${ss.spec.anchors.positions.length} ancore` : ""}</span>
    </div>
    {#if error}<p class="bad">{error}</p>{/if}

    <figure class="panel">
      <figcaption class="muted small">Stânga: vedere izometrică (plăcile de oțel, piesa de lemn, tijele, ancorele). Dreapta: vedere în planul plăcilor laterale, cu tijele colorate după utilizare în ipoteza afișată.</figcaption>
      <ShoeDrawing spec={ss.spec} {report} />
      {#if report && report.cases.length}
        <div class="grid">
          <label><span>Ipoteza afișată</span>
            <select value={caseIdx ?? -1} onchange={(e) => { const v = Number(e.currentTarget.value); caseIdx = v < 0 ? null : v; }}>
              <option value={-1}>Determinantă ({report.governing !== null ? report.cases[report.governing].name : "—"})</option>
              {#each report.cases as c, i}<option value={i}>{c.name} · {pct(c.utilization)}</option>{/each}
            </select>
          </label>
        </div>
      {/if}
    </figure>

    {#if report && result && nodeCase}
      <section class="panel">
        <h3>Cum se împarte forța · {result.name}</h3>
        <p class="small muted">
          Contact lemn pe placa de bază: {fmtNum(result.contact)} kN
          {#if nodeCase.plastic_bolts} · {nodeCase.plastic_bolts} tije plasticizate{/if}
          {#if nodeCase.mechanism}<span class="bad"> · colaps plastic al prinderii</span>{/if}
        </p>
        <table class="data">
          <thead><tr><th>Tija</th><th>F [kN]</th><th>α [°]</th><th>F<sub>v,Rd</sub> [kN]</th><th>Mod</th><th>Lunecare [mm]</th><th>Utilizare</th></tr></thead>
          <tbody>
            {#each nodeCase.bolts as b, i}
              <tr>
                <td class="mono">{i + 1}</td>
                <td class="mono">{fmtNum(b.f_abs)}</td>
                <td class="mono">{fmtNum(b.alpha1, 0)}</td>
                <td class="mono">{fmtNum(b.rd)}</td>
                <td class="mono small">{b.mode}{b.ductile ? "" : " (fragil)"}</td>
                <td class="mono">{fmtNum(b.slip, 2)}</td>
                <td class="mono {utilClass(b.utilization)}">{pct(b.utilization)}{b.plastic ? " ◆" : ""}</td>
              </tr>
            {/each}
          </tbody>
        </table>
        {#each report.node.groups as g}<p class="small muted">{g.title} · K<sub>ser</sub> = {fmtNum(g.k_ser, 0)} N/mm pe tijă</p>{/each}
      </section>
      <section class="panel">
        <h3>Extras plăci</h3>
        <table class="data">
          <thead><tr><th>Piesa</th><th>Buc.</th></tr></thead>
          <tbody>{#each report.items as it}<tr><td>{it.label}</td><td class="mono">{it.count}</td></tr>{/each}</tbody>
        </table>
        {#each [...(ss.notes ?? []), ...report.notes] as n}<p class="hint">{n}</p>{/each}
      </section>
    {/if}

    <div class="form-stack">
      <fieldset>
        <legend>Șablon</legend>
        <div class="grid">
          <label><span>Tipul papucului</span>
            <select bind:value={template}>{#each SHOE_TEMPLATES as t}<option value={t.id}>{t.label}</option>{/each}</select>
          </label>
          <button class="small" onclick={applyTemplate}>Încarcă șablonul (înlocuiește datele)</button>
          <label><span>Nume</span><input bind:value={js.name} /></label>
          <label><span>Clasa de exploatare</span>
            <select bind:value={ss.spec.service_class}><option value="SC1">1</option><option value="SC2">2</option><option value="SC3">3</option></select>
          </label>
        </div>
      </fieldset>

      <fieldset>
        <legend>Piesa de lemn</legend>
        <div class="grid">
          <label><span>Material</span><select bind:value={ss.spec.member.material}>{#each materials as mt}<option value={mt.id}>{mt.name}</option>{/each}</select></label>
          <label><span>Lățime b (între plăci) [mm]</span><input type="number" min="1" bind:value={ss.spec.member.b} /></label>
          <label><span>Înălțime h [mm]</span><input type="number" min="1" bind:value={ss.spec.member.h} /></label>
          <label><span>Înclinarea față de verticală [°]</span><input type="number" min="0" max="75" step="1" bind:value={ss.spec.member.angle_deg} /></label>
        </div>
      </fieldset>

      <fieldset>
        <legend>Plăci de oțel și sudură</legend>
        <div class="grid">
          <label><span>Oțel</span>
            <select value={steelLabel} onchange={(e) => setSteel(e.currentTarget.value)}>
              {#each PLATE_STEELS as s}<option value={s.label}>{s.label}</option>{/each}
              {#if !steelLabel}<option value="">fy {ss.spec.f_y} / fu {ss.spec.f_u}</option>{/if}
            </select>
          </label>
          <label><span>Plăci laterale: grosime [mm]</span><input type="number" min="1" bind:value={ss.spec.side.t} /></label>
          <label><span>înălțime (⊥ axă) [mm]</span><input type="number" min="1" bind:value={ss.spec.side.height} /></label>
          <label><span>lungime (în lungul piesei) [mm]</span><input type="number" min="1" bind:value={ss.spec.side.length} /></label>
          <label><span>Placa de bază: grosime [mm]</span><input type="number" min="1" bind:value={ss.spec.base.t} /></label>
          <label><span>lungime x [mm]</span><input type="number" min="1" bind:value={ss.spec.base.length} /></label>
          <label><span>lățime y [mm]</span><input type="number" min="1" bind:value={ss.spec.base.width} /></label>
          <label><span>decalaj x [mm]</span><input type="number" step="5" bind:value={ss.spec.base.offset_x} /></label>
          <label><span>Sudura de colț a [mm]</span><input type="number" min="2" step="0.5" bind:value={ss.spec.weld_a} /></label>
        </div>
        <label class="inline"><input type="checkbox" checked={!!ss.spec.gussets} onchange={(e) => setGussets(e.currentTarget.checked)} /> Rigidizări pe fața exterioară a plăcilor laterale</label>
        {#if ss.spec.gussets}
          <div class="grid">
            <label><span>Pe fiecare placă [buc]</span><input type="number" min="1" max="6" bind:value={ss.spec.gussets.count} /></label>
            <label><span>Grosime [mm]</span><input type="number" min="1" bind:value={ss.spec.gussets.t} /></label>
            <label><span>Lățime (pe placa de bază) [mm]</span><input type="number" min="1" bind:value={ss.spec.gussets.width} /></label>
            <label><span>Înălțime [mm]</span><input type="number" min="1" bind:value={ss.spec.gussets.height} /></label>
          </div>
        {/if}
      </fieldset>

      {#each ss.spec.groups as g, gi}
        <fieldset>
          <legend>Grup de tije {gi + 1}</legend>
          <div class="grid">
            <label><span>Montaj</span>
              <select bind:value={g.plate_position}>
                <option value="outer_both">tijă prin tot (prin ambele plăci)</option>
                <option value="both_faces_single">din fiecare față (holzșuruburi)</option>
              </select>
            </label>
            <label><span>Rânduri (⊥ fibre)</span><input type="number" min="1" max="20" bind:value={g.rows} /></label>
            <label><span>Pe rând</span><input type="number" min="1" max="20" bind:value={g.per_row} /></label>
            <label><span>a<sub>1</sub> [mm]</span><input type="number" min="0" bind:value={g.a1} /></label>
            <label><span>a<sub>2</sub> [mm]</span><input type="number" min="0" bind:value={g.a2} /></label>
            <label><span>a<sub>3</sub>: capătul piesei → primul rând [mm]</span><input type="number" min="0" bind:value={g.a3} /></label>
            <label><span>Excentricitate ⊥ axă [mm]</span><input type="number" step="5" bind:value={g.offset} /></label>
          </div>
          <details>
            <summary class="small">Tija: {FASTENER_KINDS.find((k) => k.id === g.fastener.kind)?.label ?? g.fastener.kind} Ø{g.fastener.d}</summary>
            <FastenerForm bind:fastener={g.fastener} />
          </details>
          <button class="small ghost" onclick={() => ss!.spec.groups.splice(gi, 1)}>Șterge grupul</button>
        </fieldset>
      {/each}
      <button class="dashed" onclick={addGroup}>+ Grup de tije</button>

      <fieldset>
        <legend>Ancore în beton</legend>
        <label class="inline"><input type="checkbox" checked={!!ss.spec.anchors} onchange={(e) => setAnchors(e.currentTarget.checked)} /> Placa de bază e ancorată în beton</label>
        {#if ss.spec.anchors}
          <div class="grid">
            <label><span>Din catalog</span>
              <select bind:value={catKind}>{#each ANCHOR_KINDS as k, i}<option value={i}>{k.label}</option>{/each}</select>
            </label>
            <label><span>Diametru</span>
              <select bind:value={catSize}>{#each ANCHOR_SIZES as d}<option value={d}>M{d}</option>{/each}</select>
            </label>
            <button class="small" onclick={applyCatalog}>Pune ancora din catalog</button>
          </div>
          <div class="grid">
            <label><span>Denumire</span><input bind:value={ss.spec.anchors.label} /></label>
            <label><span>Diametru [mm]</span><input type="number" min="6" bind:value={ss.spec.anchors.d} /></label>
            <label><span>Betonul f<sub>ck</sub> [N/mm²]</span><input type="number" min="8" bind:value={ss.spec.anchors.f_ck} /></label>
          </div>
          {#if ss.spec.anchors.concrete}
            {@const cb = ss.spec.anchors.concrete}
            <div class="grid">
              <label><span>Grosimea betonului h [mm] (0 = masiv)</span><input type="number" min="0" step="10" bind:value={cb.h} /></label>
              <label><span>Margine x− [mm]</span><input type="number" min="0" step="10" bind:value={cb.edges[0]} /></label>
              <label><span>Margine x+ [mm]</span><input type="number" min="0" step="10" bind:value={cb.edges[1]} /></label>
              <label><span>Margine y− [mm]</span><input type="number" min="0" step="10" bind:value={cb.edges[2]} /></label>
              <label><span>Margine y+ [mm]</span><input type="number" min="0" step="10" bind:value={cb.edges[3]} /></label>
            </div>
            <p class="hint">Marginile se dau ca distanță de la axa piesei (originea plăcii de bază) până la fața betonului; 0 = departe. La o centură, de obicei marginile y± (lățimea centurii) și grosimea.</p>
          {:else}
            <button class="small" onclick={() => (ss!.spec.anchors!.concrete = { h: 0, edges: [0, 0, 0, 0] })}>Dă marginile betonului</button>
          {/if}
          <div role="group" aria-label="Rezistența ancorei" class="segmented">
            <button class:active={!!ss.spec.anchors.design} aria-pressed={!!ss.spec.anchors.design} onclick={() => setDesignMode(true)}>Calculată (SR EN 1992-4)</button>
            <button class:active={!ss.spec.anchors.design} aria-pressed={!ss.spec.anchors.design} onclick={() => setDesignMode(false)}>N<sub>Rd</sub> / V<sub>Rd</sub> direct din ETA</button>
          </div>
          {#if ss.spec.anchors.design}
            {@const d = ss.spec.anchors.design}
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
                <label><span>N<sub>Rk,p</sub> smulgere (din ETA) [kN]</span><input type="number" min="0" step="0.5" bind:value={d.n_rk_p} /></label>
              {:else}
                <label><span>τ<sub>Rk</sub> aderență (din ETA) [N/mm²]</span><input type="number" min="0" step="0.5" bind:value={d.tau_rk} /></label>
              {/if}
              <label><span>k<sub>8</sub> pryout (din ETA)</span><input type="number" min="1" step="0.5" bind:value={d.k8} /></label>
              <label><span>c<sub>cr,sp</sub> despicare (din ETA) [mm]</span><input type="number" min="0" step="5" bind:value={d.c_cr_sp} /></label>
              <label><span>h<sub>min</sub> (din ETA) [mm]</span><input type="number" min="0" step="10" bind:value={d.h_min} /></label>
            </div>
            <p class="hint">Se calculează oțelul (A<sub>s</sub>·f<sub>uk</sub>), conul de beton (k<sub>1</sub>·√f<sub>ck</sub>·h<sub>ef</sub><sup>1,5</sup>), smulgerea / aderența din ETA și pryout-ul, pe tot grupul, cu marginile betonului: conul, despicarea (dacă dai c<sub>cr,sp</sub>), pryout-ul și cedarea marginii la forfecare. h<sub>ef</sub> implicit din catalog e orientativ: ia-l din ETA-ul produsului, la fel N<sub>Rk,p</sub> / τ<sub>Rk</sub>.</p>
          {:else}
            <div class="grid">
              <label><span>N<sub>Rd</sub> pe ancoră (ETA) [kN]</span><input type="number" min="0" step="0.1" bind:value={ss.spec.anchors.n_rd} /></label>
              <label><span>V<sub>Rd</sub> pe ancoră (ETA) [kN]</span><input type="number" min="0" step="0.1" bind:value={ss.spec.anchors.v_rd} /></label>
            </div>
          {/if}
          <div class="grid">
            <label><span>Grilă: pe x</span><input type="number" min="1" max="6" bind:value={grid.nx} /></label>
            <label><span>pe y</span><input type="number" min="1" max="6" bind:value={grid.ny} /></label>
            <label><span>s<sub>x</sub> [mm]</span><input type="number" min="0" bind:value={grid.sx} /></label>
            <label><span>s<sub>y</sub> [mm]</span><input type="number" min="0" bind:value={grid.sy} /></label>
            <button class="small" onclick={applyGrid}>Pune ancorele în grilă</button>
          </div>
          <label><span>Pozițiile ancorelor x y [mm], câte una pe rând</span>
            <textarea rows="4" class="mono" value={anchorText} onchange={(e) => applyAnchorText(e.currentTarget.value)}></textarea>
          </label>
        {/if}
      </fieldset>

      <fieldset>
        <legend>Eforturi în piesă la placa de bază</legend>
        <div role="group" aria-label="Mod eforturi" class="segmented">
          <button class:active={js.mode === "actions"} aria-pressed={js.mode === "actions"} onclick={() => (js.mode = "actions")}>Caracteristice pe acțiuni (CR 0)</button>
          <button class:active={js.mode === "direct"} aria-pressed={js.mode === "direct"} onclick={() => (js.mode = "direct")}>Valori de calcul directe</button>
        </div>
        {#if js.mode === "actions"}
          {#if ss.actions}<p class="hint">Acțiunile și eforturile vin din modelul din care a fost creat papucul. <button class="small ghost" onclick={() => { ss!.actions = undefined; ss!.forces = []; }}>Folosește acțiunile proiectului</button></p>{/if}
          <table class="input">
            <thead><tr><th>Acțiunea</th><th>N [kN]</th><th>V [kN]</th><th>M [kNm]</th><th>V<sub>lat</sub> [kN]</th></tr></thead>
            <tbody>
              {#each actionList as a, ai}
                {#if ss.forces[ai]}
                  <tr>
                    <td>{a.name}</td>
                    <td><input type="number" step="0.1" aria-label="N {a.name}" bind:value={ss.forces[ai].n} /></td>
                    <td><input type="number" step="0.1" aria-label="V {a.name}" bind:value={ss.forces[ai].v} /></td>
                    <td><input type="number" step="0.01" aria-label="M {a.name}" bind:value={ss.forces[ai].m} /></td>
                    <td><input type="number" step="0.1" aria-label="Vlat {a.name}" bind:value={ss.forces[ai].v_lat} /></td>
                  </tr>
                {/if}
              {/each}
            </tbody>
          </table>
        {:else}
          <table class="input">
            <thead><tr><th>Ipoteza</th><th>Durata</th><th>N<sub>d</sub></th><th>V<sub>d</sub></th><th>M<sub>d</sub></th><th>V<sub>lat,d</sub></th><th></th></tr></thead>
            <tbody>
              {#each ss.direct as c, ci}
                <tr>
                  <td><input bind:value={c.name} /></td>
                  <td><select bind:value={c.duration}>{#each DURATIONS as d}<option value={d.id}>{d.label}</option>{/each}</select></td>
                  <td><input type="number" step="0.1" aria-label="N" bind:value={c.forces.n} /></td>
                  <td><input type="number" step="0.1" aria-label="V" bind:value={c.forces.v} /></td>
                  <td><input type="number" step="0.01" aria-label="M" bind:value={c.forces.m} /></td>
                  <td><input type="number" step="0.1" aria-label="Vlat" bind:value={c.forces.v_lat} /></td>
                  <td><button class="small ghost" aria-label="Șterge ipoteza" onclick={() => ss!.direct.splice(ci, 1)}>✕</button></td>
                </tr>
              {/each}
            </tbody>
          </table>
          <button class="dashed" onclick={() => ss!.direct.push({ name: `Ipoteza ${ss!.direct.length + 1}`, duration: "short_term", forces: zeroShoe() })}>+ Ipoteză</button>
        {/if}
        <p class="hint">N &gt; 0 întindere (smulge piesa), N &lt; 0 compresiune în lungul piesei; V perpendicular pe axă, în planul plăcilor laterale; M în același plan [kNm]; V<sub>lat</sub> transversal, perpendicular pe plăcile laterale. Compresiunea normală pe placa de bază trece prin contact; restul trece prin tije.</p>
      </fieldset>
    </div>
  </main>
  <ChecksPanel {groups} />
{/if}

<style>
  textarea { width: 100%; font-size: 12px; }
  table.data { width: 100%; border-collapse: collapse; font-size: 12px; }
  table.data th, table.data td { padding: 3px 6px; border-bottom: 1px solid var(--soft); text-align: left; }
  details { margin-top: 6px; }
</style>
