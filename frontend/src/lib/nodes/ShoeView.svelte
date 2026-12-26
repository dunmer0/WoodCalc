<script lang="ts">
  import DataLayout from "../ui/DataLayout.svelte";
  import Hint from "../ui/Hint.svelte";
  import { expandable } from "../ui/expandable";
  // Papuc metalic sudat (plăci laterale + placă de bază + rigidizări + ancore): șabloane
  // parametrice, verificări EC5 pe tije și lemn, EN 1993-1-8 pe suduri / placă, ancore din ETA.
  import AnchorsForm from "./AnchorsForm.svelte";
  import Asm3dPanel from "./Asm3dPanel.svelte";
  import { analyzeConverted, asmCheckGroups, SPACING_CHECKS, shoeToAssembly, type AssemblyReport, type AssemblySpec } from "./assembly";
  import ChecksPanel from "../element/ChecksPanel.svelte";
  import Crumb from "../ui/Crumb.svelte";
  import FastenerForm from "../joints/FastenerForm.svelte";
  import ShoeDrawing from "./ShoeDrawing.svelte";
  import { PLATE_STEELS, type FastenerGroup } from "./nodes";
  import { store } from "../project.svelte";
  import { anchorGrid, analyzeShoe, catalogAnchor, SHOE_TEMPLATES, zeroShoe, type ShoeReport } from "./shoe";
  import { defaultFastener, DURATIONS, FASTENER_KINDS, fmtNum, pct, utilClass, type CheckResult, type MaterialEntry } from "../types";

  let { materials }: { materials: MaterialEntry[] } = $props();
  const js = $derived(store.project.joints[store.view.index]);
  const ss = $derived(js?.shoe);
  let report = $state<ShoeReport | null>(null);
  let error = $state("");
  let caseIdx = $state<number | null>(null);
  // motorul 3D (plăci shell, lemn FE, beton pe arcuri)
  let asmSpec = $state<AssemblySpec | null>(null);
  let asmReport = $state<AssemblyReport | null>(null);
  let asmNote = $state("");
  const want3d = $derived(!!ss && ss.engine3d !== false);
  const use3d = $derived(want3d && !!asmReport && !!asmSpec);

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
    const key = JSON.stringify([ss.spec, js.mode, ss.forces, ss.direct, actionList, ss.engine3d, ss.spacing]);
    if (key === lastKey) return;
    clearTimeout(timer);
    timer = setTimeout(() => recalc(key), 200);
  });
  $effect(() => {
    store.view.index;
    report = null;
    asmReport = null;
    asmSpec = null;
    lastKey = "";
    caseIdx = null;
  });

  let seq = 0;
  async function recalc(key: string) {
    lastKey = key;
    const my = ++seq;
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
      if (my !== seq) return; // a pornit între timp un calcul mai nou
      if (cur.shoe.engine3d !== false) {
        try {
          const conv = cur.mode === "actions"
            ? await shoeToAssembly(s, $state.snapshot(cur.shoe.forces).slice(0, actions.length), [])
            : await shoeToAssembly(s, [], $state.snapshot(cur.shoe.direct));
          conv.spec.fe = true;
          conv.spec.fe_timber = true;
          if (my !== seq) return;
          conv.spec.spacing = cur.shoe.spacing ?? "all";
          const a = await analyzeConverted(conv, cur.mode === "actions" ? actions : null);
          if (my !== seq) return; // a pornit între timp un calcul mai nou
          asmSpec = conv.spec;
          asmReport = a;
          asmNote = "";
          cur.lastUtil = a.max_utilization;
        } catch (e) {
          asmSpec = null;
          asmReport = null;
          asmNote = `Papucul nu se poate calcula cu motorul 3D (${String(e)}); s-a folosit calculul simplificat.`;
        }
      } else {
        asmSpec = null;
        asmReport = null;
        asmNote = "";
      }
    } catch (e) {
      report = null;
      error = String(e);
    }
  }

  const shown = $derived(report ? (caseIdx ?? report.governing ?? 0) : 0);
  const result = $derived(report?.cases[shown] ?? null);
  const nodeCase = $derived(report?.node.cases[shown] ?? null);
  const groups = $derived.by<{ title: string; checks: CheckResult[] }[]>(() => {
    if (use3d) return asmCheckGroups(asmReport, asmReport!.cases[caseIdx ?? asmReport!.governing ?? 0] ?? null);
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
  function addGroup() {
    const g: FastenerGroup = { fastener: { ...defaultFastener("screw"), d: 8, length: 80 }, link: { kind: "plate" }, rows: 2, per_row: 2, a1: 60, a2: 60, a3: 80, offset: 0, plate_position: "both_faces_single" };
    ss!.spec.groups.push(g);
  }
  let jtab: "results" | "data" = $state("results");
</script>

{#if js && ss}
  <main class="center">
    <Crumb />
    <div class="title-row">
      <h1>{js.name}</h1>
      <span class="muted">papuc sudat · {ss.spec.groups.reduce((s, g) => s + g.rows * g.per_row, 0)} tije{ss.spec.anchors ? ` · ${ss.spec.anchors.positions.length} ancore` : ""}</span>
    </div>
    <div role="tablist" class="tabs">
      <button role="tab" aria-selected={jtab === "results"} class:active={jtab === "results"} onclick={() => (jtab = "results")}>Rezultate</button>
      <button role="tab" aria-selected={jtab === "data"} class:active={jtab === "data"} onclick={() => (jtab = "data")}>Date</button>
    </div>
    {#if error}<p class="bad">{error}</p>{/if}
    {#if want3d && asmNote}<Hint>{asmNote}</Hint>{/if}

    {#if use3d}
      <Asm3dPanel spec={asmSpec!} report={asmReport!} bind:caseIdx notes={ss.notes ?? []} />
    {:else}
    <figure class="panel" use:expandable>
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

    {/if}

    {#if jtab === "results"}
    {#if report && result && nodeCase && !use3d}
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
        {#each [...(ss.notes ?? []), ...report.notes] as n}<Hint>{n}</Hint>{/each}
      </section>
    {/if}

    {/if}
    {#if jtab === "data"}
    <DataLayout sections={[{ id: "sh-s1", label: "Șablon" }, { id: "sh-s2", label: "Piesa de lemn" }, { id: "sh-s3", label: "Plăci de oțel și sudură" }, { id: "sh-s4", label: "Ancore în beton" }, { id: "sh-s5", label: "Eforturi în piesă la placa de bază" }]}>
      <fieldset id="sh-s1" class="sec">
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
          <label class="inline" title="Plăcile în element finit shell, lemnul din zona tijelor în element finit ortotrop, betonul pe arcuri, vedere 3D. Debifat = calculul simplificat (plăci rigide)."><input type="checkbox" checked={ss.engine3d !== false} onchange={(e) => (ss!.engine3d = e.currentTarget.checked)} /> Calcul 3D (plăci shell, lemn FE)</label>
          {#if ss.engine3d !== false}
            <label title="Distanțele minime EC5 depind de unghiul forței, deci se verifică pe fiecare ipoteză."><span>Distanțele minime ale tijelor</span>
              <select value={ss.spacing ?? "all"} onchange={(e) => (ss!.spacing = e.currentTarget.value as typeof ss.spacing)}>{#each SPACING_CHECKS as o}<option value={o.id}>{o.label}</option>{/each}</select>
            </label>
          {/if}
        </div>
      </fieldset>

      <fieldset id="sh-s2" class="sec">
        <legend>Piesa de lemn</legend>
        <div class="grid">
          <label><span>Material</span><select bind:value={ss.spec.member.material}>{#each materials as mt}<option value={mt.id}>{mt.name}</option>{/each}</select></label>
          <label><span>Lățime b (între plăci) [mm]</span><input type="number" min="1" bind:value={ss.spec.member.b} /></label>
          <label><span>Înălțime h [mm]</span><input type="number" min="1" bind:value={ss.spec.member.h} /></label>
          <label><span>Înclinarea față de verticală [°]</span><input type="number" min="0" max="75" step="1" bind:value={ss.spec.member.angle_deg} /></label>
        </div>
      </fieldset>

      <fieldset id="sh-s3" class="sec">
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

      <fieldset id="sh-s4" class="sec">
        <legend>Ancore în beton</legend>
        <label class="inline"><input type="checkbox" checked={!!ss.spec.anchors} onchange={(e) => setAnchors(e.currentTarget.checked)} /> Placa de bază e ancorată în beton</label>
        {#if ss.spec.anchors}
          <AnchorsForm anchors={ss.spec.anchors} />
        {/if}
      </fieldset>

      <fieldset id="sh-s5" class="sec">
        <legend>Eforturi în piesă la placa de bază</legend>
        <div role="group" aria-label="Mod eforturi" class="segmented">
          <button class:active={js.mode === "actions"} aria-pressed={js.mode === "actions"} onclick={() => (js.mode = "actions")}>Caracteristice pe acțiuni (CR 0)</button>
          <button class:active={js.mode === "direct"} aria-pressed={js.mode === "direct"} onclick={() => (js.mode = "direct")}>Valori de calcul directe</button>
        </div>
        {#if js.mode === "actions"}
          {#if ss.actions}<Hint>Acțiunile și eforturile vin din modelul din care a fost creat papucul. <button class="small ghost" onclick={() => { ss!.actions = undefined; ss!.forces = []; }}>Folosește acțiunile proiectului</button></Hint>{/if}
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
        <Hint>N &gt; 0 întindere (smulge piesa), N &lt; 0 compresiune în lungul piesei; V perpendicular pe axă, în planul plăcilor laterale; M în același plan [kNm]; V<sub>lat</sub> transversal, perpendicular pe plăcile laterale. Compresiunea normală pe placa de bază trece prin contact; restul trece prin tije.</Hint>
      </fieldset>
    </DataLayout>
    {/if}
  </main>
  <ChecksPanel {groups} />
{/if}

<style>
  table.data { width: 100%; border-collapse: collapse; font-size: 12px; }
  table.data th, table.data td { padding: 3px 6px; border-bottom: 1px solid var(--soft); text-align: left; }
  details { margin-top: 6px; }
</style>
