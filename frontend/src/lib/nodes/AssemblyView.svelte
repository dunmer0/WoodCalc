<script lang="ts">
  import DataLayout from "../ui/DataLayout.svelte";
  import Hint from "../ui/Hint.svelte";
  import { expandable } from "../ui/expandable";
  // Piesa metalică liberă: plăci plane oarecare în spațiu, sudate între ele, piese de lemn prinse
  // cu tije prin plăci, ancore în beton sub o placă. Șabloanele de papuc sunt puncte de plecare.
  import AnchorsForm from "./AnchorsForm.svelte";
  import AssemblyDrawing from "./AssemblyDrawing.svelte";
  import ChecksPanel from "../element/ChecksPanel.svelte";
  import Crumb from "../ui/Crumb.svelte";
  import FastenerForm from "../joints/FastenerForm.svelte";
  import { analyzeAssembly, grid, mirrorY, PLANES, planeOf, rect, removeMember, removePlate, shoeToAssembly, SPACING_CHECKS, zeroAsm, type AsmPlate, type SpacingCheck, type AssemblyReport } from "./assembly";
  import { PLATE_STEELS, type P2 } from "./nodes";
  import { store } from "../project.svelte";
  import { catalogAnchor, SHOE_TEMPLATES, type V3 } from "./shoe";
  import { defaultFastener, DURATIONS, FASTENER_KINDS, fmtNum, pct, utilClass, type CheckResult, type MaterialEntry } from "../types";

  let { materials }: { materials: MaterialEntry[] } = $props();
  const js = $derived(store.project.joints[store.view.index]);
  const as = $derived(js?.assembly);
  let report = $state<AssemblyReport | null>(null);
  let error = $state("");
  let caseIdx = $state<number | null>(null);
  let selected = $state<number | null>(null);

  const actionList = $derived(as?.actions ?? store.project.actions);
  // eforturile: câte un rând pe acțiune, cu o valoare pe fiecare piesă
  $effect(() => {
    if (!as) return;
    while (as.forces.length < actionList.length) as.forces.push([]);
    for (const row of as.forces) while (row.length < as.spec.members.length) row.push(zeroAsm());
    for (const c of as.direct) while (c.forces.length < as.spec.members.length) c.forces.push(zeroAsm());
  });

  let timer: ReturnType<typeof setTimeout> | undefined;
  let lastKey = "";
  $effect(() => {
    if (!as) return;
    const key = JSON.stringify([as.spec, js.mode, as.forces, as.direct, actionList]);
    if (key === lastKey) return;
    clearTimeout(timer);
    timer = setTimeout(() => recalc(key), 250);
  });
  $effect(() => {
    store.view.index;
    report = null;
    lastKey = "";
    caseIdx = null;
    selected = null;
  });

  async function recalc(key: string) {
    lastKey = key;
    const cur = js;
    if (!cur?.assembly) return;
    try {
      const actions = $state.snapshot(cur.assembly.actions ?? store.project.actions).map((a) => ({ ...a, exclusive_group: a.exclusive_group || null }));
      const s = $state.snapshot(cur.assembly.spec);
      const r = cur.mode === "actions"
        ? await analyzeAssembly(s, actions, $state.snapshot(cur.assembly.forces).slice(0, actions.length), [])
        : await analyzeAssembly(s, [], [], $state.snapshot(cur.assembly.direct));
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
  const groups = $derived.by<{ title: string; checks: CheckResult[] }[]>(() => {
    if (!report) return [];
    const out = [{ title: "Alcătuire", checks: report.geometry }];
    if (result) for (const [t, c] of result.groups) if (c.length) out.push({ title: `${t} · ${result.name}`, checks: c });
    return out;
  });

  // ---------------- pornire din șablon / papuc ----------------
  const shoes = $derived(store.project.joints.map((j, i) => ({ j, i })).filter((x) => x.j.shoe));
  let source = $state("t:" + SHOE_TEMPLATES[0].id);
  async function loadSource() {
    if (!as) return;
    try {
      if (source.startsWith("t:")) {
        const t = SHOE_TEMPLATES.find((x) => x.id === source.slice(2));
        if (!t) return;
        const r = await shoeToAssembly(t.make(), [], []);
        as.spec = r.spec;
        as.forces = as.forces.map((row) => row.slice(0, 1));
      } else {
        const j = store.project.joints[Number(source.slice(2))];
        if (!j?.shoe) return;
        const r = await shoeToAssembly($state.snapshot(j.shoe.spec), $state.snapshot(j.shoe.forces), $state.snapshot(j.shoe.direct));
        as.spec = r.spec;
        as.forces = r.forces;
        as.direct = r.direct;
        as.actions = j.shoe.actions ? $state.snapshot(j.shoe.actions) : undefined;
        js.mode = j.mode;
      }
      selected = null;
    } catch (e) {
      error = String(e);
    }
  }

  // ---------------- editare ----------------
  const steelLabel = $derived(PLATE_STEELS.find((s) => s.f_y === as?.spec.f_y)?.label ?? "");
  function setSteel(label: string) {
    const s = PLATE_STEELS.find((x) => x.label === label);
    if (s && as) { as.spec.f_y = s.f_y; as.spec.f_u = s.f_u; }
  }
  function setPlane(p: AsmPlate, id: string) {
    const q = PLANES.find((x) => x.id === id);
    if (q) { p.u = [...q.u]; p.v = [...q.v]; }
  }
  function addPlate() {
    const s = as!.spec;
    s.plates.push({ name: `Placa ${s.plates.length + 1}`, t: 10, origin: [0, 0, 0], u: [1, 0, 0], v: [0, 0, 1], outline: rect(150, 150), parent: s.plates.length ? 0 : null, weld_a: 5 });
    selected = s.plates.length - 1;
  }
  function addMember() {
    const s = as!.spec;
    s.members.push({ name: `Piesa ${s.members.length + 1}`, material: "C24", b: 100, h: 160, origin: [0, 0, 200], axis: [1, 0, 0], up: [0, 0, 1], length: 600, continuous: false });
  }
  function addGroup() {
    const s = as!.spec;
    s.groups.push({ plate: Math.min(1, s.plates.length - 1), member: 0, fastener: { ...defaultFastener("screw"), d: 8, length: 100 }, layout: { kind: "single" }, points: grid(40, 40, 2, 2, 60, 60) });
  }
  function setLayout(g: (typeof as & {})["spec"]["groups"][number], kind: string) {
    if (kind === "through") {
      const other = as!.spec.plates.findIndex((_, i) => i !== g.plate && i !== 0);
      g.layout = { kind: "through", plate2: other >= 0 ? other : 0 };
    } else g.layout = { kind: kind as "single" | "slot" };
  }
  const outlineText = (o: P2[]) => o.map((p) => `${Math.round(p[0] * 10) / 10} ${Math.round(p[1] * 10) / 10}`).join("\n");
  const parsePts = (text: string): P2[] =>
    text.split(/\n|;/).map((l) => l.trim().split(/[\s,]+/).map(Number)).filter((a) => a.length >= 2 && a.every((x) => Number.isFinite(x))).map((a) => [a[0], a[1]] as P2);
  let rectIn = $state({ w: 200, h: 150, centered: false });
  let gridIn = $state({ u0: 40, v0: 40, per: 2, rows: 2, du: 60, dv: 60 });
  function setAnchors(on: boolean) {
    as!.spec.anchors = on ? { ...catalogAnchor(0, 16), positions: [[-100, -80], [100, -80], [100, 80], [-100, 80]], n_rd: 0, v_rd: 0, f_ck: 20, concrete: { h: 0, edges: [0, 0, 0, 0] } } : null;
  }
  const memberName = (i: number) => as?.spec.members[i]?.name ?? `piesa ${i + 1}`;
  let jtab: "results" | "data" = $state("results");
</script>

{#snippet vec(label: string, v: V3, step = 5)}
  <div class="vec">
    <span class="small">{label}</span>
    <input type="number" {step} aria-label="{label} x" bind:value={v[0]} />
    <input type="number" {step} aria-label="{label} y" bind:value={v[1]} />
    <input type="number" {step} aria-label="{label} z" bind:value={v[2]} />
  </div>
{/snippet}

{#if js && as}
  <main class="center">
    <Crumb />
    <div class="title-row">
      <h1>{js.name}</h1>
      <span class="muted">piesă metalică liberă · {as.spec.plates.length} {as.spec.plates.length === 1 ? "placă" : "plăci"} · {as.spec.members.length} {as.spec.members.length === 1 ? "piesă" : "piese"} de lemn · {as.spec.groups.reduce((s, g) => s + g.points.length, 0)} tije{as.spec.anchors ? ` · ${as.spec.anchors.positions.length} ancore` : ""}</span>
    </div>
    <div role="tablist" class="tabs">
      <button role="tab" aria-selected={jtab === "results"} class:active={jtab === "results"} onclick={() => (jtab = "results")}>Rezultate</button>
      <button role="tab" aria-selected={jtab === "data"} class:active={jtab === "data"} onclick={() => (jtab = "data")}>Date</button>
    </div>
    {#if error}<p class="bad">{error}</p>{/if}

    <figure class="panel" use:expandable>
      <figcaption class="muted small">Axele globale: z în sus. Fiecare placă e un plan (origine, axele u, v), cu conturul în axele ei; grosimea e de o parte și de alta a planului. Sudurile se găsesc singure: muchiile unei plăci care stau pe fața plăcii-părinte.</figcaption>
      <AssemblyDrawing spec={as.spec} {report} {result} {selected} />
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

    {#if jtab === "results"}
    {#if report && result}
      <section class="panel">
        <h3>Forțele pe tije · {result.name}</h3>
        <p class="small muted">
          Reacțiunea pe reazem: F = ({fmtNum(result.reaction[0])}; {fmtNum(result.reaction[1])}; {fmtNum(result.reaction[2])}) kN, M = ({fmtNum(result.reaction[3])}; {fmtNum(result.reaction[4])}; {fmtNum(result.reaction[5])}) kNm
          {#if result.fasteners.some((f) => f.plastic)} · {result.fasteners.filter((f) => f.plastic).length} tije plasticizate{/if}
          {#if result.mechanism}<span class="bad"> · piesele nu sunt ținute (mecanism)</span>{/if}
        </p>
        <table class="data">
          <thead><tr><th>Tija</th><th>Grupul</th><th>F<sub>lat</sub> [kN]</th><th>F<sub>ax</sub> [kN]</th><th>α [°]</th><th>F<sub>v,Rd</sub> [kN]</th><th>Utilizare</th></tr></thead>
          <tbody>
            {#each result.fasteners as f, i}
              <tr>
                <td class="mono">{i + 1}</td>
                <td class="mono">{f.group + 1}</td>
                <td class="mono">{fmtNum(f.f_lat)}</td>
                <td class="mono">{fmtNum(f.f_ax)}</td>
                <td class="mono">{fmtNum(f.alpha, 0)}</td>
                <td class="mono">{fmtNum(f.rd)}</td>
                <td class="mono {utilClass(f.utilization)}">{pct(f.utilization)}{f.plastic ? " ◆" : ""}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </section>
      <section class="panel">
        <h3>Extras plăci · {fmtNum(report.mass, 1)} kg</h3>
        <table class="data">
          <thead><tr><th>Placa</th><th>Buc.</th></tr></thead>
          <tbody>{#each report.items as it}<tr><td>{it.label}</td><td class="mono">{it.count}</td></tr>{/each}</tbody>
        </table>
        {#each [...(as.notes ?? []), ...report.notes] as n}<Hint>{n}</Hint>{/each}
      </section>
    {/if}

    {/if}
    {#if jtab === "data"}
    <DataLayout sections={[{ id: "as-s1", label: "Pornește de la" }, { id: "as-s2", label: "General" }, { id: "as-s6", label: "Piesele de lemn" }, { id: "as-s7", label: "Plăcile" }, { id: "as-s8", label: "Tijele" }, { id: "as-s3", label: "Contact (capătul piesei apasă pe placă)" }, { id: "as-s4", label: "Ancore în beton" }, { id: "as-s5", label: "Eforturi în piese, la capătul lor" }]}>
      <fieldset id="as-s1" class="sec">
        <legend>Pornește de la</legend>
        <div class="grid">
          <label><span>Șablon sau papuc existent</span>
            <select bind:value={source}>
              <optgroup label="Șabloane de papuc">{#each SHOE_TEMPLATES as t}<option value={"t:" + t.id}>{t.label}</option>{/each}</optgroup>
              {#if shoes.length}<optgroup label="Papucii din proiect">{#each shoes as s}<option value={"j:" + s.i}>{s.j.name}</option>{/each}</optgroup>{/if}
            </select>
          </label>
          <button class="small" onclick={loadSource}>Încarcă (înlocuiește plăcile)</button>
        </div>
        <Hint>Papucul se transformă în plăci libere (placă de bază, plăci laterale, rigidizări), tije și ancore, pe care apoi le poți muta, adăuga sau șterge.</Hint>
      </fieldset>

      <fieldset id="as-s2" class="sec">
        <legend>General</legend>
        <div class="grid">
          <label><span>Nume</span><input bind:value={js.name} /></label>
          <label><span>Clasa de exploatare</span>
            <select bind:value={as.spec.service_class}><option value="SC1">1</option><option value="SC2">2</option><option value="SC3">3</option></select>
          </label>
          <label><span>Oțel</span>
            <select value={steelLabel} onchange={(e) => setSteel(e.currentTarget.value)}>
              {#each PLATE_STEELS as s}<option value={s.label}>{s.label}</option>{/each}
              {#if !steelLabel}<option value="">fy {as.spec.f_y} / fu {as.spec.f_u}</option>{/if}
            </select>
          </label>
          <label class="inline"><input type="checkbox" checked={as.spec.fe ?? true} onchange={(e) => (as.spec.fe = (e.currentTarget as HTMLInputElement).checked)} /> Plăcile în element finit (shell: membrană + încovoiere)</label>
          <label class="inline"><input type="checkbox" checked={as.spec.fe_timber ?? true} onchange={(e) => (as.spec.fe_timber = (e.currentTarget as HTMLInputElement).checked)} /> Lemnul din zona tijelor în element finit (ortotrop)</label>
          <label class="inline" title="Unde von Mises atinge fy, triunghiul curge (rigiditate secantă) și efortul trece pe vecini; se verifică deformația plastică ≤ 5% (EN 1993-1-5 C.8). Debifat = verificare elastică."><input type="checkbox" checked={as.spec.plate_plastic ?? true} onchange={(e) => (as.spec.plate_plastic = (e.currentTarget as HTMLInputElement).checked)} /> Oțelul plăcilor elastic-perfect plastic</label>
          <label class="inline" title="Analiză liniară de flambaj pe modelul shell (α_cr), cu reducerea χ pe curba c, pentru cele mai solicitate 3 ipoteze."><input type="checkbox" checked={as.spec.plate_buckling ?? true} onchange={(e) => (as.spec.plate_buckling = (e.currentTarget as HTMLInputElement).checked)} /> Flambajul local al plăcilor</label>
          <label class="inline" title="Plăcile la care eroarea estimată a tensiunilor (Zienkiewicz–Zhu) trece de 15% se recalculează cu ochiul înjumătățit, de cel mult două ori. Calculul durează mai mult."><input type="checkbox" checked={as.spec.fe_adaptive ?? false} onchange={(e) => (as.spec.fe_adaptive = (e.currentTarget as HTMLInputElement).checked)} /> Rafinare automată a rețelei (după eroarea estimată)</label>
          <label title="Distanțele minime EC5 depind de unghiul forței, deci se verifică pe fiecare ipoteză."><span>Distanțele minime ale tijelor</span>
            <select value={as.spec.spacing ?? "all"} onchange={(e) => (as.spec.spacing = e.currentTarget.value as SpacingCheck)}>{#each SPACING_CHECKS as o}<option value={o.id}>{o.label}</option>{/each}</select>
          </label>
          <label class="inline"><input type="checkbox" bind:checked={as.spec.plastic} /> Redistribuire plastică între tije</label>
          {#if as.spec.plastic}<label><span>Lunecarea ultimă δ<sub>u</sub> [mm]</span><input type="number" min="1" bind:value={as.spec.slip_limit} /></label>{/if}
        </div>
      </fieldset>

      <h3 class="section sec" id="as-s6">Piesele de lemn</h3>
      {#each as.spec.members as m, mi}
        <fieldset>
          <legend>{m.name}</legend>
          <div class="grid">
            <label><span>Nume</span><input bind:value={m.name} /></label>
            <label><span>Material</span><select bind:value={m.material}>{#each materials as mt}<option value={mt.id}>{mt.name}</option>{/each}</select></label>
            <label><span>b [mm]</span><input type="number" min="1" bind:value={m.b} /></label>
            <label><span>h [mm]</span><input type="number" min="1" bind:value={m.h} /></label>
            <label><span>Lungimea desenată [mm]</span><input type="number" min="10" bind:value={m.length} /></label>
            <label class="inline"><input type="checkbox" bind:checked={m.continuous} /> Trece prin nod (fără capăt)</label>
          </div>
          {@render vec("Capătul (centrul feței) x y z [mm]", m.origin)}
          {@render vec("Axa (spre piesă)", m.axis, 0.1)}
          {@render vec("Direcția înălțimii h", m.up, 0.1)}
          {#if as.spec.members.length > 1}<button class="small ghost" onclick={() => removeMember(as!, mi)}>Șterge piesa</button>{/if}
        </fieldset>
      {/each}
      <button class="dashed" onclick={addMember}>+ Piesă de lemn</button>

      <h3 class="section sec" id="as-s7">Plăcile</h3>
      {#each as.spec.plates as p, pi}
        <details class="plate" open={selected === pi} ontoggle={(e) => { if ((e.currentTarget as HTMLDetailsElement).open) selected = pi; else if (selected === pi) selected = null; }}>
          <summary><b>{p.name}</b> <span class="muted small">PL{p.t} · {p.parent === null ? "rădăcină" : `sudată pe ${as.spec.plates[p.parent]?.name ?? "?"}`}</span></summary>
          <div class="grid">
            <label><span>Nume</span><input bind:value={p.name} /></label>
            <label><span>Grosime [mm]</span><input type="number" min="1" bind:value={p.t} /></label>
            <label><span>Orientarea</span>
              <select value={planeOf(p)} onchange={(e) => setPlane(p, e.currentTarget.value)}>
                {#each PLANES as q}<option value={q.id}>{q.label}</option>{/each}
                <option value="custom" disabled>Oarecare (axele de mai jos)</option>
              </select>
            </label>
            <label><span>Sudată pe</span>
              <select value={p.parent ?? -1} onchange={(e) => { const v = Number(e.currentTarget.value); p.parent = v < 0 ? null : v; }}>
                <option value={-1}>— (placă-rădăcină)</option>
                {#each as.spec.plates as q, qi}{#if qi !== pi}<option value={qi}>{q.name}</option>{/if}{/each}
              </select>
            </label>
            {#if p.parent !== null}<label><span>Sudura de colț a [mm]</span><input type="number" min="2" step="0.5" bind:value={p.weld_a} /></label>{/if}
          </div>
          {@render vec("Originea x y z [mm]", p.origin)}
          <details>
            <summary class="small">Axele plăcii u, v (pentru plăci înclinate)</summary>
            {@render vec("u", p.u, 0.1)}
            {@render vec("v", p.v, 0.1)}
          </details>
          <div class="grid">
            <label><span>Dreptunghi u × v [mm]</span><input type="number" min="1" bind:value={rectIn.w} /></label>
            <label><span>×</span><input type="number" min="1" bind:value={rectIn.h} /></label>
            <label class="inline"><input type="checkbox" bind:checked={rectIn.centered} /> centrat pe origine</label>
            <button class="small" onclick={() => (p.outline = rect(rectIn.w, rectIn.h, rectIn.centered))}>Pune conturul dreptunghi</button>
          </div>
          <label><span>Conturul: colțurile u v [mm], câte unul pe rând</span>
            <textarea rows="4" class="mono" value={outlineText(p.outline)} onchange={(e) => (p.outline = parsePts(e.currentTarget.value))}></textarea>
          </label>
          <div class="side-actions">
            <button class="small" onclick={() => { as!.spec.plates.push(mirrorY(p)); selected = as!.spec.plates.length - 1; }}>Copie oglindită (y → −y)</button>
            <button class="small ghost" onclick={() => { removePlate(as!.spec, pi); selected = null; }}>Șterge placa</button>
          </div>
        </details>
      {/each}
      <button class="dashed" onclick={addPlate}>+ Placă</button>

      <h3 class="section sec" id="as-s8">Tijele</h3>
      {#each as.spec.groups as g, gi}
        <fieldset>
          <legend>Grupul {gi + 1}: {FASTENER_KINDS.find((k) => k.id === g.fastener.kind)?.label ?? g.fastener.kind} Ø{g.fastener.d}</legend>
          <div class="grid">
            <label><span>Prin placa</span>
              <select bind:value={g.plate}>{#each as.spec.plates as q, qi}<option value={qi}>{q.name}</option>{/each}</select>
            </label>
            <label><span>În piesa</span>
              <select bind:value={g.member}>{#each as.spec.members as m, mi}<option value={mi}>{m.name}</option>{/each}</select>
            </label>
            <label><span>Montaj</span>
              <select value={g.layout.kind} onchange={(e) => setLayout(g, e.currentTarget.value)}>
                <option value="single">placa pe o față (o tăietură)</option>
                <option value="through">prin piesă și prin a doua placă (două tăieri)</option>
                <option value="slot">placa în fanta piesei (două tăieri)</option>
              </select>
            </label>
            {#if g.layout.kind === "through"}
              {@const lay = g.layout}
              <label><span>A doua placă</span>
                <select bind:value={lay.plate2}>{#each as.spec.plates as q, qi}{#if qi !== g.plate}<option value={qi}>{q.name}</option>{/if}{/each}</select>
              </label>
            {/if}
          </div>
          <details>
            <summary class="small">Tija</summary>
            <FastenerForm bind:fastener={g.fastener} />
          </details>
          <div class="grid">
            <label><span>Grilă: u₀</span><input type="number" bind:value={gridIn.u0} /></label>
            <label><span>v₀</span><input type="number" bind:value={gridIn.v0} /></label>
            <label><span>pe u [buc]</span><input type="number" min="1" max="20" bind:value={gridIn.per} /></label>
            <label><span>pe v [buc]</span><input type="number" min="1" max="20" bind:value={gridIn.rows} /></label>
            <label><span>pas u [mm]</span><input type="number" bind:value={gridIn.du} /></label>
            <label><span>pas v [mm]</span><input type="number" bind:value={gridIn.dv} /></label>
            <button class="small" onclick={() => (g.points = grid(gridIn.u0, gridIn.v0, gridIn.per, gridIn.rows, gridIn.du, gridIn.dv))}>Pune tijele în grilă</button>
          </div>
          <label><span>Pozițiile tijelor în axele plăcii u v [mm], câte una pe rând</span>
            <textarea rows="3" class="mono" value={outlineText(g.points)} onchange={(e) => (g.points = parsePts(e.currentTarget.value))}></textarea>
          </label>
          <button class="small ghost" onclick={() => as!.spec.groups.splice(gi, 1)}>Șterge grupul</button>
        </fieldset>
      {/each}
      <button class="dashed" onclick={addGroup}>+ Grup de tije</button>

      <fieldset id="as-s3" class="sec">
        <legend>Contact (capătul piesei apasă pe placă)</legend>
        {#each as.spec.contacts as c, ci}
          <div class="grid">
            <label><span>Piesa</span><select bind:value={c.member}>{#each as.spec.members as m, mi}<option value={mi}>{m.name}</option>{/each}</select></label>
            <label><span>Placa</span><select bind:value={c.plate}>{#each as.spec.plates as q, qi}<option value={qi}>{q.name}</option>{/each}</select></label>
            <button class="small ghost" onclick={() => as!.spec.contacts.splice(ci, 1)}>Șterge</button>
          </div>
        {/each}
        <button class="small" onclick={() => as!.spec.contacts.push({ member: 0, plate: 0 })}>+ Contact</button>
        <Hint>Contactul preia doar compresiune, perpendicular pe placă (fără frecare); capătul piesei se consideră tăiat paralel cu placa.</Hint>
      </fieldset>

      <fieldset id="as-s4" class="sec">
        <legend>Ancore în beton</legend>
        <label class="inline"><input type="checkbox" checked={!!as.spec.anchors} onchange={(e) => setAnchors(e.currentTarget.checked)} /> O placă stă pe beton, cu ancore</label>
        {#if as.spec.anchors}
          <div class="grid">
            <label><span>Placa de pe beton</span>
              <select bind:value={as.spec.anchor_plate}>{#each as.spec.plates as q, qi}{#if q.parent === null}<option value={qi}>{q.name}</option>{/if}{/each}</select>
            </label>
          </div>
          <Hint>Normala plăcii (u × v) trebuie să arate dinspre beton spre piesă (la placa orizontală: în sus).</Hint>
          <AnchorsForm anchors={as.spec.anchors} origin="originea plăcii de pe beton, în axele ei u, v" axes="u v" />
        {/if}
      </fieldset>

      <fieldset id="as-s5" class="sec">
        <legend>Eforturi în piese, la capătul lor</legend>
        <div role="group" aria-label="Mod eforturi" class="segmented">
          <button class:active={js.mode === "actions"} aria-pressed={js.mode === "actions"} onclick={() => (js.mode = "actions")}>Caracteristice pe acțiuni (CR 0)</button>
          <button class:active={js.mode === "direct"} aria-pressed={js.mode === "direct"} onclick={() => (js.mode = "direct")}>Valori de calcul directe</button>
        </div>
        {#if js.mode === "actions"}
          {#if as.actions}<Hint>Acțiunile vin din papucul din care a fost creată piesa. <button class="small ghost" onclick={() => { as!.actions = undefined; as!.forces = []; }}>Folosește acțiunile proiectului</button></Hint>{/if}
          <table class="input">
            <thead><tr><th>Acțiunea</th><th>Piesa</th><th>N [kN]</th><th>V [kN]</th><th>V<sub>b</sub> [kN]</th><th>M [kNm]</th><th>M<sub>b</sub> [kNm]</th></tr></thead>
            <tbody>
              {#each actionList as a, ai}
                {#if as.forces[ai]}
                  {#each as.forces[ai] as f, mi}
                    {#if mi < as.spec.members.length}
                      <tr>
                        <td>{mi === 0 ? a.name : ""}</td>
                        <td class="small">{memberName(mi)}</td>
                        <td><input type="number" step="0.1" aria-label="N {a.name}" bind:value={f.n} /></td>
                        <td><input type="number" step="0.1" aria-label="V {a.name}" bind:value={f.v} /></td>
                        <td><input type="number" step="0.1" aria-label="Vb {a.name}" bind:value={f.vb} /></td>
                        <td><input type="number" step="0.01" aria-label="M {a.name}" bind:value={f.m} /></td>
                        <td><input type="number" step="0.01" aria-label="Mb {a.name}" bind:value={f.mb} /></td>
                      </tr>
                    {/if}
                  {/each}
                {/if}
              {/each}
            </tbody>
          </table>
        {:else}
          <table class="input">
            <thead><tr><th>Ipoteza</th><th>Durata</th><th>Piesa</th><th>N<sub>d</sub></th><th>V<sub>d</sub></th><th>V<sub>b,d</sub></th><th>M<sub>d</sub></th><th>M<sub>b,d</sub></th><th></th></tr></thead>
            <tbody>
              {#each as.direct as c, ci}
                {#each c.forces as f, mi}
                  {#if mi < as.spec.members.length}
                    <tr>
                      <td>{#if mi === 0}<input bind:value={c.name} />{/if}</td>
                      <td>{#if mi === 0}<select bind:value={c.duration}>{#each DURATIONS as d}<option value={d.id}>{d.label}</option>{/each}</select>{/if}</td>
                      <td class="small">{memberName(mi)}</td>
                      <td><input type="number" step="0.1" aria-label="N" bind:value={f.n} /></td>
                      <td><input type="number" step="0.1" aria-label="V" bind:value={f.v} /></td>
                      <td><input type="number" step="0.1" aria-label="Vb" bind:value={f.vb} /></td>
                      <td><input type="number" step="0.01" aria-label="M" bind:value={f.m} /></td>
                      <td><input type="number" step="0.01" aria-label="Mb" bind:value={f.mb} /></td>
                      <td>{#if mi === 0}<button class="small ghost" aria-label="Șterge ipoteza" onclick={() => as!.direct.splice(ci, 1)}>✕</button>{/if}</td>
                    </tr>
                  {/if}
                {/each}
              {/each}
            </tbody>
          </table>
          <button class="dashed" onclick={() => as!.direct.push({ name: `Ipoteza ${as!.direct.length + 1}`, duration: "short_term", forces: as!.spec.members.map(() => zeroAsm()) })}>+ Ipoteză</button>
        {/if}
        <Hint>Forța pe care piesa o dă nodului, la capătul ei: N în lungul axei (&lt; 0 compresiune, apasă spre nod), V după direcția înălțimii h, V<sub>b</sub> după lățimea b (axa × h), M în jurul lui b (în planul lui h), M<sub>b</sub> în jurul lui h.</Hint>
      </fieldset>
    </DataLayout>
    {/if}
  </main>
  <ChecksPanel {groups} />
{/if}

<style>
  textarea { width: 100%; font-size: 12px; }
  table.data { width: 100%; border-collapse: collapse; font-size: 12px; }
  table.data th, table.data td { padding: 3px 6px; border-bottom: 1px solid var(--soft); text-align: left; }
  details { margin-top: 6px; }
  details.plate { border: 1px solid var(--soft); border-radius: 6px; padding: 6px 10px; background: var(--panel, #fff); }
  details.plate[open] { border-color: #f2b84b; }
  .vec { display: grid; grid-template-columns: minmax(140px, 1fr) repeat(3, 80px); gap: 6px; align-items: center; margin: 4px 0; }
  .vec input { width: 100%; }
  h3.section { margin: 10px 0 0; font-size: 14px; }
</style>
