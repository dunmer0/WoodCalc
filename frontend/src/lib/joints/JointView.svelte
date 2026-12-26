<script lang="ts">
  import DataLayout from "../ui/DataLayout.svelte";
  import Hint from "../ui/Hint.svelte";
  import { expandable } from "../ui/expandable";
  // Îmbinare cu tije independentă (EC5 cap. 8): date, schiță, rezultate.
  import { analyzeJoint } from "../api";
  import ChecksPanel from "../element/ChecksPanel.svelte";
  import Crumb from "../ui/Crumb.svelte";
  import FastenerForm from "./FastenerForm.svelte";
  import JointReportView from "./JointReportView.svelte";
  import JointSketch from "./JointSketch.svelte";
  import { LBV_PLATES, LBV_STEEL } from "../nodes/plateSetup";
  import { store } from "../project.svelte";
  import { DURATIONS, JOINT_TYPES, PERFORATED_PLATES, RAFTER_TIES, defaultFastener, type CheckResult, type JointReport, type JointType, type MaterialEntry } from "../types";

  let { materials }: { materials: MaterialEntry[] } = $props();
  const js = $derived(store.project.joints[store.view.index]);
  let report = $state<JointReport | null>(null);
  let error = $state("");

  // eforturile pe acțiuni urmăresc lista de acțiuni a proiectului
  $effect(() => {
    if (!js) return;
    while (js.forces.length < store.project.actions.length) js.forces.push({ n: 0, v: 0, m: 0, f_ax: 0 });
  });

  let timer: ReturnType<typeof setTimeout> | undefined;
  let lastKey = "";
  $effect(() => {
    if (!js) return;
    const key = JSON.stringify([js.spec, js.mode, js.forces, js.direct, store.project.actions]);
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
    try {
      const actions = $state.snapshot(store.project.actions).map((a) => ({ ...a, exclusive_group: a.exclusive_group || null }));
      const s = $state.snapshot(cur.spec);
      if (s.joint.kind.startsWith("steel")) s.member2 = null;
      const r = cur.mode === "actions"
        ? await analyzeJoint(s, actions, $state.snapshot(cur.forces).slice(0, actions.length), [])
        : await analyzeJoint(s, [], [], $state.snapshot(cur.direct));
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

  const steel = $derived(js?.spec.joint.kind.startsWith("steel") ?? false);
  function setType(kind: JointType["kind"]) {
    const t = js.spec.joint as { plate_t?: number };
    js.spec.joint = kind.startsWith("steel") ? ({ kind, plate_t: t.plate_t ?? 8 } as JointType) : ({ kind } as JointType);
    if (!kind.startsWith("steel") && !js.spec.member2) js.spec.member2 = { material: js.spec.member1.material, t: 100, h: 180 };
  }
  const t1Label = $derived.by(() => {
    switch (js?.spec.joint.kind) {
      case "timber_single": return "Piesa 1 (sub cap)";
      case "timber_double": return "Piesa 1 (pe ambele fețe, fiecare)";
      case "steel_center": return "Piesa de lemn (lățime totală, cu fanta)";
      default: return "Piesa de lemn";
    }
  });

  // conectori gata făcuți: placa (bandă) cu cuie, prinsă pe piesa 1
  function preset(model: string) {
    const l = LBV_PLATES.find((x) => x.model === model);
    if (l) {
      // jumătate de placă pe piesă: rânduri la 10 mm (găuri decalate), pe rând o gaură la 40 mm
      js.spec.joint = { kind: "steel_single", plate_t: l.t };
      js.spec.fastener = { ...defaultFastener("nail_ring"), length: 40, head_d: 8 };
      js.spec.rows = l.width / 10;
      js.spec.per_row = Math.max(1, Math.floor(l.length / 80));
      js.spec.a1 = 40;
      js.spec.a2 = 10;
      js.spec.a3 = 60;
      js.spec.skip_spacing = true;
      js.spec.strap = { width: l.width, t: l.t, hole_d: 5, holes_across: l.width / 20, f_u: LBV_STEEL.f_u };
      js.name = `${js.name.split(" · ")[0]} · ${l.model}`;
      return;
    }
    const p = PERFORATED_PLATES.find((x) => x.model === model);
    const t = RAFTER_TIES.find((x) => x.model === model);
    if (!p && !t) return;
    const w = p?.width ?? t!.width;
    js.spec.joint = { kind: "steel_single", plate_t: p?.plate_t ?? t!.plate_t };
    js.spec.fastener = { ...defaultFastener("nail_ring"), length: 40, head_d: 8 };
    js.spec.rows = p?.rows ?? 2;
    js.spec.per_row = p?.per_row ?? Math.ceil(t!.nails_rafter / 2);
    js.spec.a1 = p ? Math.round((p.length / 2 - 10) / Math.max(p.per_row - 1, 1)) : 15;
    js.spec.a2 = p ? Math.round((w - 20) / Math.max(p.rows - 1, 1)) : w / 2;
    js.spec.a3 = 20;
    js.spec.skip_spacing = true;
    js.spec.strap = { width: w, t: p?.plate_t ?? t!.plate_t, hole_d: 5, holes_across: p?.rows ?? 2, f_u: 270 };
    js.name = `${js.name.split(" · ")[0]} · ${model}`;
  }
  const groups = $derived.by<{ title: string; checks: CheckResult[] }[]>(() => {
    if (!report) return [];
    const g = report.governing !== null ? report.cases[report.governing] : null;
    return [
      { title: "Alcătuire", checks: report.geometry },
      { title: g ? `Ipoteza determinantă · ${g.name}` : "Ipoteze", checks: g?.checks ?? [] },
    ];
  });
  const solids = $derived(materials);
  let jtab: "results" | "data" = $state("results");
</script>

{#if js}
  <main class="center">
    <Crumb />
    <div class="title-row">
      <h1>{js.name}</h1>
      {#if report}<span class="muted">{report.title}</span>{/if}
    </div>
    <div role="tablist" class="tabs">
      <button role="tab" aria-selected={jtab === "results"} class:active={jtab === "results"} onclick={() => (jtab = "results")}>Rezultate</button>
      <button role="tab" aria-selected={jtab === "data"} class:active={jtab === "data"} onclick={() => (jtab = "data")}>Date</button>
    </div>
    {#if error}<p class="bad">{error}</p>{/if}

    <figure class="panel" use:expandable>
      <figcaption class="muted small">Stânga: în planul îmbinării, piesa 1 orizontală (fibrele în lungul ei), piesa 2 la unghiul α, tijele grupului centrat pe înălțimea piesei 1, cu distanțele a1…a4. N acționează în lungul piesei 1, V perpendicular, M în centrul grupului. Dreapta: secțiune prin tijă, cu grosimile t1 / t2 din formulele Johansen și planurile de forfecare.</figcaption>
      <JointSketch spec={js.spec} />
    </figure>

    {#if jtab === "results"}
    {#if report}<JointReportView {report} />{/if}

    {/if}
    {#if jtab === "data"}
    <DataLayout sections={[{ id: "jt-s1", label: "Alcătuire" }, { id: "jt-s2", label: "Piese" }, { id: "jt-s3", label: "Dispunerea tijelor (în piesa 1)" }, { id: "jt-s4", label: "Eforturi" }]}>
      <fieldset id="jt-s1" class="sec">
        <legend>Alcătuire</legend>
        <div class="grid">
          <label><span>Nume</span><input bind:value={js.name} /></label>
          <label><span>Tip</span>
            <select value={js.spec.joint.kind} onchange={(e) => setType(e.currentTarget.value as JointType["kind"])}>
              {#each JOINT_TYPES as t}<option value={t.id}>{t.label}</option>{/each}
            </select>
          </label>
          {#if "plate_t" in js.spec.joint}
            <label><span>Grosimea plăcii de oțel [mm]</span><input type="number" step="1" min="1" bind:value={js.spec.joint.plate_t} /></label>
          {/if}
          <label><span>Clasa de exploatare</span>
            <select bind:value={js.spec.service_class}><option value="SC1">1</option><option value="SC2">2</option><option value="SC3">3</option></select>
          </label>
          {#if js.spec.joint.kind === "timber_single" || js.spec.joint.kind === "steel_single"}
            <label class="inline" title="Aceeași îmbinare și pe cealaltă față (eclise / plăci pe ambele fețe, cuie din ambele părți): numărul de tije se dublează."><input type="checkbox" bind:checked={js.spec.both_faces} /> Repetată pe ambele fețe</label>
          {/if}
          <label class="inline" title="NP 005-2022 4.5.1: ierarhizarea cedării ductile față de cea fragilă (γRd = 1,2)"><input type="checkbox" bind:checked={js.spec.seismic} /> Îmbinare disipativă (NP 005, DCM/DCH)</label>
        </div>
        {#if js.spec.joint.kind === "steel_single"}
          <div class="grid">
            <label><span>Conector gata făcut (completează datele)</span>
              <select value="" onchange={(e) => { preset(e.currentTarget.value); e.currentTarget.value = ""; }}>
                <option value="">— alege —</option>
                <optgroup label="Plăci perforate Rothoblaas LBV">{#each LBV_PLATES as p}<option value={p.model}>{p.model}</option>{/each}</optgroup>
                <optgroup label="Plăci perforate, alte dimensiuni">{#each PERFORATED_PLATES as p}<option value={p.model}>{p.model}</option>{/each}</optgroup>
                <optgroup label="Ancore de căprior (o latură)">{#each RAFTER_TIES as t}<option value={t.model}>{t.model}</option>{/each}</optgroup>
              </select>
            </label>
            <label class="inline" title="Găurile sunt date de piesă (ETA); distanțele nu se mai compară cu EC5"><input type="checkbox" checked={!!js.spec.skip_spacing} onchange={(e) => (js.spec.skip_spacing = e.currentTarget.checked)} /> Distanțele din piesa metalică (ETA)</label>
            <label class="inline"><input type="checkbox" checked={!!js.spec.strap} onchange={(e) => (js.spec.strap = e.currentTarget.checked ? { width: 40, t: 2, hole_d: 5, holes_across: 2, f_u: 270 } : null)} /> Verifică tabla la întindere</label>
            {#if js.spec.strap}
              <label><span>Tablă: lățime [mm]</span><input type="number" min="10" bind:value={js.spec.strap.width} /></label>
              <label><span>Găuri pe secțiune × Ø [mm]</span><span class="pair"><input type="number" min="0" bind:value={js.spec.strap.holes_across} /><input type="number" min="1" step="0.5" bind:value={js.spec.strap.hole_d} /></span></label>
              <label><span>f<sub>u</sub> tablă [N/mm²]</span><input type="number" min="200" bind:value={js.spec.strap.f_u} /></label>
            {/if}
          </div>
          <Hint>Conectorii gata făcuți se verifică aici prin cuiele de pe o latură (EC5 8.9, placă subțire) și prin întinderea tablei; pentru colțare și papuci de grindă (îndoirea piesei) valorile din ETA-ul producătorului rămân determinante. Pentru plăcuțe perforate sau plăci custom pe mai multe piese folosește „Nod cu plăcuțe pe fețe”.</Hint>
        {/if}
        <h4>Tija</h4>
        <FastenerForm bind:fastener={js.spec.fastener} />
      </fieldset>

      <fieldset id="jt-s2" class="sec">
        <legend>Piese</legend>
        <div class="grid">
          <label><span>{t1Label}: material</span>
            <select bind:value={js.spec.member1.material}>{#each solids as m}<option value={m.id}>{m.name}</option>{/each}</select>
          </label>
          <label><span>grosime t [mm]</span><input type="number" min="1" bind:value={js.spec.member1.t} /></label>
          <label><span>înălțime h [mm]</span><input type="number" min="1" bind:value={js.spec.member1.h} /></label>
        </div>
        {#if !steel && js.spec.member2}
          <div class="grid">
            <label><span>Piesa 2{js.spec.joint.kind === "timber_double" ? " (centrală)" : ""}: material</span>
              <select bind:value={js.spec.member2.material}>{#each solids as m}<option value={m.id}>{m.name}</option>{/each}</select>
            </label>
            <label><span>grosime t [mm]</span><input type="number" min="1" bind:value={js.spec.member2.t} /></label>
            <label><span>înălțime h [mm]</span><input type="number" min="1" bind:value={js.spec.member2.h} /></label>
            <label><span>Unghiul dintre piese [°]</span><input type="number" step="1" min="0" max="90" bind:value={js.spec.angle_deg} /></label>
            <label class="inline" title="EC5 8.1.4(2): la capătul piesei 2 forța ⊥ fibre merge pe o singură parte"><input type="checkbox" bind:checked={js.spec.member2_end} /> La capătul piesei 2</label>
          </div>
        {/if}
      </fieldset>

      <fieldset id="jt-s3" class="sec">
        <legend>Dispunerea tijelor (în piesa 1)</legend>
        <div class="grid">
          <label><span>Rânduri (⊥ fibre)</span><input type="number" min="1" max="20" bind:value={js.spec.rows} /></label>
          <label><span>Tije pe rând (în lungul fibrelor)</span><input type="number" min="1" max="40" bind:value={js.spec.per_row} /></label>
          <label><span>a<sub>1</sub> în lungul fibrelor [mm]</span><input type="number" min="0" bind:value={js.spec.a1} /></label>
          <label><span>a<sub>2</sub> între rânduri [mm]</span><input type="number" min="0" bind:value={js.spec.a2} /></label>
          <label><span>a<sub>3</sub> până la capăt [mm]</span><input type="number" min="0" bind:value={js.spec.a3} /></label>
        </div>
        <Hint>Grupul e centrat pe înălțimea piesei 1, deci distanța la margine a<sub>4</sub> = (h − (rânduri − 1)·a<sub>2</sub>)/2. Distanțele se compară cu minimele EC5 (Tabel 8.2 cuie, 8.4 buloane, 8.5 dorni) la unghiul forței, cu capătul și marginea considerate solicitate.</Hint>
      </fieldset>

      <fieldset id="jt-s4" class="sec">
        <legend>Eforturi</legend>
        <div role="group" aria-label="Mod eforturi" class="segmented">
          <button class:active={js.mode === "actions"} aria-pressed={js.mode === "actions"} onclick={() => (js.mode = "actions")}>Caracteristice pe acțiuni (CR 0)</button>
          <button class:active={js.mode === "direct"} aria-pressed={js.mode === "direct"} onclick={() => (js.mode = "direct")}>Valori de calcul directe</button>
        </div>
        {#if js.mode === "actions"}
          <table class="input">
            <thead><tr><th>Acțiune</th><th>N [kN]</th><th>V [kN]</th><th>M [kNm]</th><th>F<sub>ax</sub> [kN]</th></tr></thead>
            <tbody>
              {#each store.project.actions as a, i}
                {#if js.forces[i]}
                  <tr>
                    <td>{a.name}</td>
                    <td><input type="number" step="0.1" aria-label="N {a.name}" bind:value={js.forces[i].n} /></td>
                    <td><input type="number" step="0.1" aria-label="V {a.name}" bind:value={js.forces[i].v} /></td>
                    <td><input type="number" step="0.01" aria-label="M {a.name}" bind:value={js.forces[i].m} /></td>
                    <td><input type="number" step="0.1" aria-label="Fax {a.name}" bind:value={js.forces[i].f_ax} /></td>
                  </tr>
                {/if}
              {/each}
            </tbody>
          </table>
        {:else}
          <table class="input">
            <thead><tr><th>Ipoteza</th><th>Durată</th><th>N<sub>d</sub> [kN]</th><th>V<sub>d</sub> [kN]</th><th>M<sub>d</sub> [kNm]</th><th>F<sub>ax,d</sub> [kN]</th><th></th></tr></thead>
            <tbody>
              {#each js.direct as c, i}
                <tr>
                  <td><input aria-label="Nume ipoteză" bind:value={c.name} /></td>
                  <td><select aria-label="Durată" bind:value={c.duration}>{#each DURATIONS as d}<option value={d.id}>{d.label}</option>{/each}</select></td>
                  <td><input type="number" step="0.1" aria-label="N" bind:value={c.n} /></td>
                  <td><input type="number" step="0.1" aria-label="V" bind:value={c.v} /></td>
                  <td><input type="number" step="0.01" aria-label="M" bind:value={c.m} /></td>
                  <td><input type="number" step="0.1" aria-label="Fax" bind:value={c.f_ax} /></td>
                  <td><button class="small ghost" aria-label="Șterge ipoteza" onclick={() => js.direct.splice(i, 1)}>✕</button></td>
                </tr>
              {/each}
            </tbody>
          </table>
          <button class="dashed" onclick={() => js.direct.push({ name: `Ipoteza ${js.direct.length + 1}`, duration: "short_term", n: 0, v: 0, m: 0, f_ax: 0 })}>+ Ipoteză</button>
        {/if}
        <Hint>N în lungul fibrelor piesei 1, V perpendicular pe ele (în planul îmbinării), M în centrul grupului, F<sub>ax</sub> forța de întindere totală în tije. Toate forțele sunt pe întreaga îmbinare (la „ambele fețe”, pe ambele fețe împreună).</Hint>
      </fieldset>
    </DataLayout>
    {/if}
  </main>
  <ChecksPanel {groups} />
{/if}

<style>
  .pair { display: flex; gap: 6px; }
  .pair input { width: 50%; }
</style>
