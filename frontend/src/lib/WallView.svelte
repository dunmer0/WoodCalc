<script lang="ts">
  import Hint from "./Hint.svelte";
  import { expandable } from "./expandable";
  // Pereți timberframe: date, elevație, montanți / tălpi / buiandrugi, diafragma și ancorajele.
  import { analyzeWall } from "./api";
  import WallBaseTable from "./WallBaseTable.svelte";
  import ChecksPanel from "./ChecksPanel.svelte";
  import DataLayout from "./DataLayout.svelte";
  import DataSection from "./DataSection.svelte";
  import MembersTable, { type MemberRow } from "./MembersTable.svelte";
  import Crumb from "./Crumb.svelte";
  import FastenerForm from "./FastenerForm.svelte";
  import JointReportView from "./JointReportView.svelte";
  import MemberForm from "./MemberForm.svelte";
  import { defaultFaceLinks, defaultModuleJoint, defaultVierendeel, defaultVierendeelDiagonals, store, upperWallOptions, wallFloorInput, wallFloorsInput, wallSourceInput } from "./project.svelte";
  import WallDrawing from "./WallDrawing.svelte";
  import WallEditor from "./WallEditor.svelte";
  import {
    DEFLECTION_CATEGORIES, PANEL_KINDS, WALL_ZONES, fmtNum, pct, utilClass,
    type BracingMember, type PostLine, type CheckResult, type Fastener, type MaterialEntry, type WallActionValue, type WallAnalysis, type WallMemberResult,
  } from "./types";

  let { materials }: { materials: MaterialEntry[] } = $props();

  const ws = $derived(store.project.walls[store.view.index]);
  const w = $derived(ws?.wall);
  /** module PAECO cu cadru dublu */
  const dbl = $derived(w?.frame?.kind === "double");
  type BracingChoice = "none" | "timber" | "strap";
  const bracingChoice = $derived<BracingChoice>(!w?.racking.enabled ? "none" : w.racking.bracing ? w.racking.bracing.member.kind : "none");
  function setBracing(v: BracingChoice) {
    if (v === "none") {
      w.racking.enabled = false;
      return;
    }
    w.racking.enabled = true;
    const prev = w.racking.bracing;
    const member: BracingMember = v === "timber"
      ? { kind: "timber", member: { ...$state.snapshot(w.members.stud) } }
      : { kind: "strap", strap: { width: 40, t: 2, hole_d: 5, holes_across: 2, f_u: 360 } };
    const fastener: Fastener = v === "timber"
      ? { kind: "screw", d: 8, length: 140, f_u: 800, predrilled: false }
      : { kind: "nail_ring", d: 4, length: 50, f_u: 600, predrilled: false };
    w.racking.bracing = { member, panels: prev?.panels ?? 2, panel_width: prev?.panel_width ?? w.stud_spacing, faces: prev?.faces ?? (v === "timber" ? 2 : 1), bays: prev?.bays ?? (v === "timber" ? 4 : 1), fastener, fastener_count: v === "timber" ? 4 : 12 };
  }
  let analysis = $state<WallAnalysis | null>(null);
  let error = $state("");
  let tab: "results" | "editor" | "data" = $state("results");
  let sel = $state<string | null>(null);

  const p = $derived(store.project);
  const sourceInput = () => wallSourceInput(p, ws.source);

  let timer: ReturnType<typeof setTimeout> | undefined;
  let lastKey = "";
  $effect(() => {
    if (!ws) return;
    const key = JSON.stringify([ws.wall, ws.source, sourceInput(), wallFloorInput(p, ws.floor), wallFloorsInput(p, ws.floors), p.actions, p.snow, p.wind]);
    if (key === lastKey) return;
    clearTimeout(timer);
    timer = setTimeout(() => recalc(key), 250);
  });
  $effect(() => {
    store.view.index;
    analysis = null;
    lastKey = "";
    sel = null;
  });

  // numărul cererii: un răspuns mai vechi (mai lent) nu îl suprascrie pe cel nou
  let reqSeq = 0;
  async function recalc(key: string) {
    lastKey = key;
    const my = ++reqSeq;
    const current = ws;
    try {
      const actions = $state.snapshot(p.actions).map((a) => ({ ...a, exclusive_group: a.exclusive_group || null }));
      const r = await analyzeWall({ ...$state.snapshot(current.wall), source: sourceInput(), floor: wallFloorInput(p, ws.floor), floors: wallFloorsInput(p, ws.floors), actions, snow: $state.snapshot(p.snow), wind: $state.snapshot(p.wind) });
      if (my !== reqSeq) return;
      analysis = r;
      error = "";
      current.lastUtil = r.max_utilization;
    } catch (e) {
      if (my !== reqSeq) return;
      analysis = null;
      error = String(e);
    }
  }

  type Row = { key: string; name: string; description: string; combo: string; util: number };
  const rows = $derived.by<Row[]>(() => {
    if (!analysis) return [];
    const out: Row[] = analysis.members.map((m, i) => ({ key: `m:${i}`, name: m.name, description: m.description, combo: m.combination, util: m.max_utilization }));
    analysis.bearings.forEach((b, i) => out.push({ key: `b:${i}`, name: b.name, description: `strivire ⊥ fibre, F = ${fmtNum(b.result.force_d)} kN`, combo: b.result.combination, util: b.result.max_utilization }));
    (analysis.vierendeels ?? []).forEach((vr, i) => out.push({ key: `v:${i}`, name: `Nodul montant–talpă · ${vr.name.replace("Buiandrug Vierendeel · ", "")}`, description: `M = ${fmtNum(vr.result.joint.m)} kNm, N = ${fmtNum(vr.result.joint.n)} kN, V = ${fmtNum(vr.result.joint.v)} kN${vr.result.k_r ? ` · k_r = ${fmtNum(vr.result.k_r, 0)} kNm/rad` : ""} · săgeată ${fmtNum(vr.result.deflection.reduce((a, x) => a + Math.max(x, 0), 0), 1)} mm`, combo: vr.result.joint.combination, util: vr.result.joint.max_utilization }));
    analysis.lintels.forEach((l, i) => out.push({ key: `l:${i}`, name: l.name, description: `L = ${fmtNum(l.span)} m, SLU + reazem + săgeată`, combo: l.uls.combination, util: l.max_utilization }));
    if (analysis.bracing) {
      const b = analysis.bracing;
      out.push({ key: "br", name: "Contravântuirea cu diagonale", description: `${b.active} diagonale active pe o direcție, L = ${fmtNum(b.length)} m la ${fmtNum(b.angle_deg, 0)}° · F_h,Ed = ${fmtNum(b.f_h_ed)} kN, în diagonală ${fmtNum(b.f_d_ed)} kN, la montanți ±${fmtNum(b.f_vert_ed)} kN`, combo: b.combination, util: b.max_utilization });
      if (b.diagonal) out.push({ key: "d", name: b.diagonal.name, description: b.diagonal.description, combo: b.diagonal.combination, util: b.diagonal.max_utilization });
    }
    if (analysis.racking) out.push({ key: "r", name: "Diafragma (șaiba) peretelui", description: `EC5 ${analysis.racking.method === "B" ? "9.2.4.3 metoda B" : "9.2.4.2 metoda A"} · F_v,Ed = ${fmtNum(analysis.racking.f_v_ed)} kN, F_v,Rd = ${fmtNum(analysis.racking.f_v_rd)} kN`, combo: analysis.racking.combination, util: analysis.racking.max_utilization });
    analysis.joints.forEach((j, i) => out.push({ key: `j:${i}`, name: j.name, description: j.description, combo: j.report.governing !== null ? j.report.cases[j.report.governing].name : "", util: j.report.max_utilization }));
    out.push({ key: "rules", name: "Reguli de alcătuire", description: "NP 005 5.3.1.2, EC5 9.2.4.2 / 10.8.2", combo: "", util: analysis.rules.reduce((a, c) => Math.max(a, c.utilization), 0) });
    return out;
  });
  const worstKey = $derived(rows.reduce<Row | null>((a, r) => (!a || r.util > a.util ? r : a), null)?.key ?? null);
  const key = $derived(sel ?? worstKey);
  const member = (m: WallMemberResult) => `${m.name} · ${m.combination}${m.x ? ` · x = ${fmtNum(m.x)} m` : ""} · N = ${fmtNum(m.forces.n)} kN, M = ${fmtNum(m.forces.m_y)} kNm`;
  const groups = $derived.by<{ title: string; checks: CheckResult[] }[]>(() => {
    if (!analysis || !key) return [];
    const [k, s] = key.split(":");
    const i = Number(s);
    if (k === "m") return [{ title: member(analysis.members[i]), checks: analysis.members[i].report.checks }];
    if (k === "v" && analysis.vierendeels?.[i]) return [{ title: `${analysis.vierendeels[i].name} · nodul · ${analysis.vierendeels[i].result.joint.combination}`, checks: analysis.vierendeels[i].result.joint.checks }];
    if (k === "b") return [{ title: `${analysis.bearings[i].name} · ${analysis.bearings[i].result.combination}`, checks: analysis.bearings[i].result.report.checks }];
    if (k === "l") {
      const l = analysis.lintels[i];
      return [
        { title: member(l.uls), checks: l.uls.report.checks },
        { title: `${l.bearing.name} · ${l.bearing.combination}`, checks: l.bearing.report.checks },
        { title: "SLS · săgeată", checks: l.sls.map((c) => ({ ...c, title: c.title.replace(/ \(predominantă: .*\)/, "") })) },
      ];
    }
    if ((k === "d" || k === "br") && analysis.bracing?.diagonal) return [{ title: member(analysis.bracing.diagonal), checks: analysis.bracing.diagonal.report.checks }];
    if (k === "br") return [];
    if (k === "r" && analysis.racking) return [{ title: `Diafragma · ${analysis.racking.combination}`, checks: analysis.racking.checks }];
    if (k === "j") {
      const r = analysis.joints[i].report;
      const g = r.governing !== null ? r.cases[r.governing] : null;
      return [{ title: `${analysis.joints[i].name} · alcătuire`, checks: r.geometry }, { title: g ? `SLU · ${g.name}` : "SLU", checks: g?.checks ?? [] }];
    }
    return [{ title: "Reguli de alcătuire", checks: analysis.rules }];
  });
  const selJoint = $derived(key?.startsWith("j:") && analysis ? analysis.joints[Number(key.slice(2))] : null);

  const roofOptions = $derived([
    ...p.roofs.map((r) => ({ kind: "roof" as const, id: r.id, label: `Șarpantă: ${r.roof.name}` })),
    ...p.roofs.flatMap((r) => [
      ...(r.roof.geometry.ridge_purlin ? [{ kind: "posts" as const, id: `${r.id}|ridge`, label: `Popii penei de coamă: ${r.roof.name}` }] : []),
      ...(r.roof.geometry.purlin_x != null ? [{ kind: "posts" as const, id: `${r.id}|intermediate`, label: `Popii penei intermediare: ${r.roof.name}` }, { kind: "posts" as const, id: `${r.id}|intermediate_right`, label: `Popii penei intermediare din dreapta (ape diferite): ${r.roof.name}` }] : []),
    ]),
    ...p.trusses.map((t) => ({ kind: "truss" as const, id: t.id, label: `Fermă: ${t.truss.name}` })),
    ...upperWallOptions(p, ws.id).map((x) => ({ kind: "wall" as const, id: x.id, label: `Perete de la etaj: ${x.wall.name}` })),
  ]);
  function setSource(v: string) {
    if (!v) {
      ws.source = null;
      return;
    }
    const [kind, id, purlin] = v.split("|") as ["roof" | "truss" | "wall" | "posts", string, PostLine | undefined];
    ws.source = { kind, id, side: ws.source?.side ?? "left", ...(kind === "posts" ? { purlin: purlin ?? "ridge" } : {}) };
  }
  const defaultLedger = () => ({
    member: { ...$state.snapshot(w.members.top_plate), section: { b: 50, h: 200 } },
    fastener: { kind: "screw", d: 8, length: 140, f_u: 800, predrilled: false } as Fastener,
    count: 4,
    panel_fix: { fastener: { kind: "screw", d: 8, length: 100, f_u: 800, predrilled: false } as Fastener, per_row: 3, end_t: 50 },
  });
  // utilizarea pe piese, după numele verificărilor din rezultate (montanții, tălpile cu strivirea lor, buiandrugii)
  const wallUtil = (test: (name: string) => boolean, extra: number[] = []) => {
    if (!analysis) return null;
    const u = [...analysis.members.filter((m) => test(m.name)).map((m) => m.max_utilization), ...analysis.bearings.filter((b) => test(b.name)).map((b) => b.result.max_utilization), ...extra];
    return u.length ? Math.max(...u) : null;
  };
  const own = (n: string) => !/vierendeel|buiandrug|cleștele/i.test(n);
  const memberRows = $derived.by((): MemberRow[] => [
    { key: "stud", label: "Montanți", note: "b în planul peretelui; k_sys 1,1 cu placare", member: w.members.stud, stability: false, util: wallUtil((n) => n.startsWith("Montan") && own(n)) },
    { key: "top_plate", label: "Talpa superioară", note: "b = lățimea, h = grosimea", member: w.members.top_plate, stability: false, util: wallUtil((n) => /^Talp[ăa] superioar/.test(n) && own(n)) },
    { key: "bottom_plate", label: "Talpa inferioară", note: "b = lățimea, h = grosimea", member: w.members.bottom_plate, stability: false, util: wallUtil((n) => /^Talp[ăa] inferioar/.test(n) && own(n)) },
    { key: "lintel", label: "Buiandrugi", member: w.members.lintel, stability: false, util: wallUtil(() => false, analysis?.lintels.map((l) => l.max_utilization) ?? []) },
  ]);
  const addValue = (list: WallActionValue[]) => list.push({ action: 0, value: 0 });
  const num = (v: string) => (v === "" ? null : Number(v));
</script>

{#if ws && w}
{#snippet rackingCommon()}
  <div class="grid">
    <label><span>Aria fațadei preluate (vânt ∥ perete) [m²]</span><input type="number" step="0.5" min="0" bind:value={w.racking.facade_area} /></label>
    <label><span>Forța seismică la partea de sus, AE± [kN] (din „Date proiect” → Seism global)</span><input type="number" step="0.1" min="0" value={w.racking.seismic_force ?? 0} onchange={(e) => (w.racking.seismic_force = Number(e.currentTarget.value) || 0)} /></label>
    <label><span>Distanța dintre ancorele tălpii [m]</span><input type="number" step="0.1" min="0.2" bind:value={w.racking.anchor_spacing} /></label>
  </div>
  <h4>Forțe orizontale suplimentare la partea superioară [kN]</h4>
  <table class="input small">
    <thead><tr><th>Acțiune</th><th>H [kN]</th><th></th></tr></thead>
    <tbody>
      {#each w.racking.forces as l, i}
        <tr>
          <td><select bind:value={l.action}>{#each p.actions as a, k}<option value={k}>{a.name}</option>{/each}</select></td>
          <td><input type="number" step="0.5" bind:value={l.value} /></td>
          <td><button class="small ghost" aria-label="Șterge forța" onclick={() => w.racking.forces.splice(i, 1)}>✕</button></td>
        </tr>
      {/each}
    </tbody>
  </table>
  <button class="dashed" onclick={() => addValue(w.racking.forces)}>+ Forță</button>
  <h4>Ancora tălpii inferioare (în fundație)</h4>
  <FastenerForm bind:fastener={w.racking.anchor} kinds={["bolt", "screw"]} />
  <h4>Ancorajul la răsturnare (placă / colțar pe montantul de capăt)</h4>
  <div class="grid">
    <label><span>Număr de tije</span><input type="number" step="1" min="1" bind:value={w.racking.hold_down_count} /></label>
    <label><span>Grosimea plăcii [mm]</span><input type="number" step="0.5" min="1" bind:value={w.racking.hold_down_plate_t} /></label>
  </div>
  <FastenerForm bind:fastener={w.racking.hold_down} kinds={["nail_ring", "nail_smooth", "screw", "bolt"]} />
{/snippet}
  <main class="center">
    <Crumb />
    <div class="title-row">
      <h1>{w.name}</h1>
      <span class="muted">{dbl ? "panouri PAECO (module cu cadru dublu)" : ws.group === "paeco" ? "perete de compartimentare (dulapi, fără plăci)" : "perete timberframe"} · L = {fmtNum(w.length)} m · h = {fmtNum(w.height)} m · montanți {w.members.stud.section.b}×{w.members.stud.section.h} la {fmtNum(w.stud_spacing, 3)} m{dbl && w.frame?.kind === "double" ? ` · grosime ${w.frame.thickness} mm, ${w.frame.studs_per_face} montanți pe față la îmbinări` : ""}</span>
    </div>
    <div role="tablist" class="tabs">
      <button role="tab" aria-selected={tab === "results"} class:active={tab === "results"} onclick={() => (tab = "results")}>Rezultate</button>
      <button role="tab" aria-selected={tab === "editor"} class:active={tab === "editor"} onclick={() => (tab = "editor")}>Montanți și goluri</button>
      <button role="tab" aria-selected={tab === "data"} class:active={tab === "data"} onclick={() => (tab = "data")}>Date</button>
    </div>
    {#if error}<p class="bad">{error}</p>{/if}

    {#if tab === "editor"}
      <figure class="panel" use:expandable>
        <WallEditor bind:wall={ws.wall} />
      </figure>
      {#if analysis}<p class="small">Utilizarea maximă: <span class="mono {utilClass(analysis.max_utilization)}">{pct(analysis.max_utilization)}</span> · detaliile în „Elevație și rezultate”.</p>{/if}
    {:else if tab === "results"}
      <figure class="panel" use:expandable>
        <figcaption class="muted small">Culoarea = utilizarea (verde &lt; 90%, galben 90–100%, roșu &gt; 100%). {dbl ? "Diagonalele de contravântuire sunt desenate în panourile de la capete; montanții de la îmbinări sunt câte " + (w.frame?.kind === "double" ? w.frame.studs_per_face : 2) + " pe fiecare față." : "Plăcile diafragmei sunt hașurate; cele gri au lățimea < h/4 și nu contează (EC5 9.2.4.2(2))."}</figcaption>
        <WallDrawing wall={w} {analysis} onselect={(k) => (sel = k)} />
      </figure>
      {#if !analysis}
        <p class="muted">Se calculează…</p>
      {:else}
        {#if analysis.ok}<p class="ok small">Toate verificările trec (utilizarea maximă {pct(analysis.max_utilization)}).</p>
        {:else}<p class="bad">Nu trec: {#each rows.filter((r) => r.util > 1 + 1e-9) as r, k}{k ? ", " : ""}<button class="link" onclick={() => (sel = r.key)}>{r.name} ({pct(r.util)})</button>{/each}</p>{/if}
        <table class="input wall-rows small">
          <thead><tr><th>Element / verificare</th><th>Model</th><th>Combinația determinantă</th><th>Utilizare</th></tr></thead>
          <tbody>
            {#each rows as r}
              <tr class:active={key === r.key}>
                <td><button class="link" onclick={() => (sel = r.key)}>{r.name}</button></td>
                <td class="muted">{r.description}</td>
                <td class="muted mono">{r.combo}</td>
                <td class="mono {utilClass(r.util)}">{pct(r.util)}</td>
              </tr>
            {/each}
          </tbody>
        </table>

        {#if selJoint}
          <JointReportView report={selJoint.report} />
        {/if}

        <h4>Încărcări pe acțiuni</h4>
        <table class="input mono small">
          <thead><tr><th>Acțiune</th><th>q talpa sup. [kN/m]</th><th>q la ridicare [kN/m]</th><th>w perete [kN/m²]</th><th>H în plan [kN]</th>{#if analysis.loads.some((l) => l.q_face)}<th>planșeu la față [kN/m]</th>{/if}</tr></thead>
          <tbody>
            {#each analysis.actions as a, i}
              {@const l = analysis.loads[i]}
              <tr><td>{a.name}</td><td>{fmtNum(l.q_top)}</td><td>{fmtNum(l.q_top_uplift)}</td><td>{l.w ? fmtNum(l.w, 3) : "–"}</td><td>{l.h ? fmtNum(l.h) : "–"}</td>{#if analysis.loads.some((x) => x.q_face)}<td>{l.q_face ? fmtNum(l.q_face) : "–"}</td>{/if}</tr>
            {/each}
          </tbody>
        </table>
        {#if analysis.source}
          <Hint>Din {analysis.source.label}: {#each analysis.source.loads as [a, q], k}{k ? " · " : ""}{analysis.actions[a]?.name} {fmtNum(q)} kN/m{/each}{analysis.source.wind_down > 0 ? ` · vânt pe acoperiș: apăsare max ${fmtNum(analysis.source.wind_down)} kN/m (adăugată la fiecare ipoteză de vânt pe perete)` : ""}{analysis.source.wind_up < 0 ? `, ridicare max ${fmtNum(-analysis.source.wind_up)} kN/m (pentru ancorarea la răsturnare)` : ""}{analysis.source.wind_h ? ` · forța în plan din peretele de sus ${fmtNum(analysis.source.wind_h)} kN (adăugată la W ∥ perete)` : ""}{analysis.source.spacing > 0 ? `; căpriori / ferme la ${fmtNum(analysis.source.spacing)} m` : ""}.</Hint>
        {/if}
        {#if analysis.wind.length}
          <Hint>Vânt pe perete (CR 1-1-4 Tabel 4.1, aria {fmtNum(w.height * w.stud_spacing)} m², q<sub>p</sub> = {fmtNum(analysis.wind[0].wind.profile.qp, 3)} kN/m²):
            {#each analysis.wind as c, k}{k ? " · " : ""}{c.wind.zone}: c<sub>pe</sub> {fmtNum(c.wind.cpe)}, c<sub>pi</sub> {fmtNum(c.wind.cpi, 1)} → {fmtNum(c.wind.w, 3)} kN/m²{/each}. Zonele sunt ipoteze exclusive: un montant poate fi oriunde pe perete.</Hint>
        {/if}
        {#if analysis.racking}
          {@const r = analysis.racking}
          <Hint>Diafragma (metoda {r.method}{r.method === "B" && r.s0 ? `, s0 = ${fmtNum(r.s0 * 1000, 0)} mm, ks = ${fmtNum(r.k_s ?? 0, 3)}` : ""}){r.fastener2 ? `; fața 2: Fv,Rk = ${fmtNum(r.fastener2.f_v_rk / 1000, 3)} kN` : ""}: tija plăcii F<sub>v,Rk</sub> = {fmtNum(r.fastener.f_v_rk / 1000, 3)} kN (f<sub>h,placă</sub> {fmtNum(r.fastener.f_h1, 1)}, f<sub>h,lemn</sub> {fmtNum(r.fastener.f_h2, 1)} N/mm², pătrundere {fmtNum(r.fastener.t2, 0)} mm), F<sub>f,Rd</sub> = {fmtNum(r.f_f_rd, 3)} kN {r.method === "A" ? " (×1,2 pe margini)" : ""}.
            {#if r.facade_force > 0}Vânt paralel cu peretele: {fmtNum(r.facade_pressure, 3)} kN/m² × {fmtNum(w.racking.facade_area, 1)} m² = {fmtNum(r.facade_force)} kN.{/if}
            Panouri: {#each r.segments as g, k}{k ? " · " : ""}{fmtNum(g.x1)}–{fmtNum(g.x2)} m ({fmtNum(g.share * 100, 0)}%, F<sub>v</sub> {fmtNum(g.f_v_ed)} kN, F<sub>t</sub> {fmtNum(Math.max(g.f_t_ed, 0))} kN{g.k_d !== null ? `, kd ${fmtNum(g.k_d, 3)}, ki,q ${fmtNum(g.k_iq ?? 1, 3)}` : ""}){/each}.</Hint>
        {/if}
        {#each analysis.notes as n}<Hint>{n}</Hint>{/each}
        <WallBaseTable {analysis} name={w.name} />
      {/if}
    {:else}
      <DataLayout sections={[{ id: "wall-geo", label: "Geometrie și goluri" }, { id: "wall-members", label: "Piese", count: 4 }, { id: "wall-loads", label: "Încărcări" }, { id: "wall-opt", label: dbl ? "Forțe în plan, ancoraje" : "Diafragmă, ancoraje" }]}>
        <DataSection id="wall-geo" n={1} title="Geometrie și goluri">
        <fieldset>
          <legend>Geometrie</legend>
          <div class="grid">
            <label><span>Nume</span><input bind:value={w.name} /></label>
            <label><span>Lungime [m]</span><input type="number" step="0.1" min="0.5" bind:value={w.length} /></label>
            <label><span>Înălțimea montanților [m]</span><input type="number" step="0.05" min="0.5" bind:value={w.height} /></label>
            <label><span>{dbl ? "Lățimea modulului = distanța dintre îmbinări [m]" : "Distanța dintre montanți [m]"}{w.studs ? " (desenați în editor)" : ""}</span><input type="number" step="0.025" min="0.2" bind:value={w.stud_spacing} /></label>
            <label><span>{dbl ? "Montanți pe o față la capătul panoului contravântuit" : "Montanți la capătul panourilor"}</span><input type="number" step="1" min="1" max="4" bind:value={w.end_studs} /></label>
            <label><span>{dbl ? "Rigle orizontale pe fețe la [m] (flambaj în plan; gol = fără)" : "Rigidizări orizontale la [m] (fără placare; gol = fără)"}</span><input type="number" step="0.05" min="0.2" value={w.nogging_spacing ?? ""} oninput={(e) => (w.nogging_spacing = num(e.currentTarget.value))} /></label>
            {#if w.frame?.kind === "double"}
              <label><span>Grosimea panoului [mm]</span><input type="number" step="10" min="100" bind:value={w.frame.thickness} /></label>
              <label><span>Montanți pe o față la îmbinarea a două module</span><input type="number" step="1" min="1" max="3" bind:value={w.frame.studs_per_face} /></label>
            {/if}
          </div>
          {#if dbl}<Hint>Fiecare modul are câte un cadru pe fiecare față, legate prin traverse; modulele puse unul lângă altul dublează montanții la îmbinări. Se calculează doar cadrul de lemn: miezul de paie și tencuiala nu se iau în calcul. Încărcarea de sus se împarte pe fețe după excentricitate (½ + e/d). {w.face_links ? "Fețele sunt legate cu șipci: vântul se ia pe montanții ambelor fețe împreună." : "Vântul se împarte egal pe fețe, fără conlucrare între ele."}</Hint>
            <label class="check"><input type="checkbox" checked={!!w.face_links} onchange={(e) => (w.face_links = e.currentTarget.checked ? defaultFaceLinks() : null)} /> <span>Șipcile dintre fețe intră în calcul (montanții de la îmbinare lucrează împreună, grindă Vierendeel pe grosime)</span></label>
            {#if w.face_links}
              {@const fl = w.face_links}
              <div class="grid">
                <label><span>Distanța dintre șipci pe înălțime [m] (gol = ca riglele)</span><input type="number" step="0.05" min="0.1" value={fl.spacing ?? ""} oninput={(e) => (fl.spacing = num(e.currentTarget.value))} /></label>
                <label><span>Tije la fiecare capăt de șipcă</span><input type="number" step="1" min="1" max="6" bind:value={fl.count} /></label>
                <label><span>Distanța dintre tije a1 [mm]</span><input type="number" step="5" min="10" bind:value={fl.a1} /></label>
                <label><span>De la ultima tijă la capătul șipcii a3 [mm]</span><input type="number" step="5" min="10" bind:value={fl.a3} /></label>
                <label><span>Rigiditatea nodului k_r [kNm/rad] (gol = din tije)</span><input type="number" step="0.5" min="0" value={fl.k_r ?? ""} oninput={(e) => (fl.k_r = num(e.currentTarget.value))} /></label>
              </div>
              <label class="check"><input type="checkbox" bind:checked={fl.braced} /> <span>Fețele sunt ținute lateral la fiecare șipcă (flambaj ⊥ perete între șipci). Bifează doar dacă ceva fix oprește ambele fețe să flambeze împreună.</span></label>
              <label class="check"><input type="checkbox" bind:checked={fl.skip_spacing} /> <span>Distanțele dintre tije sunt din agrementul șurubului (nu se compară cu EC5 Tabel 8.2)</span></label>
              <MemberForm bind:member={fl.member} {materials} legend="Șipca (b = în lungul montantului, h = grosimea prin care trec tijele)" stability={false} bearing={false} />
              <FastenerForm bind:fastener={fl.fastener} kinds={["screw", "nail_ring", "nail_smooth"]} />
            {/if}
          {/if}
          <h4>Goluri (x de la capătul din stânga)</h4>
          <table class="input small">
            <thead><tr><th>x [m]</th><th>lățime [m]</th><th>sus (buiandrug) [m]</th><th>parapet [m]</th><th>montanți întregi</th><th>montanți scurți</th>{#if dbl}<th>buiandrug</th>{/if}<th></th></tr></thead>
            <tbody>
              {#each w.openings as o, i}
                <tr>
                  <td><input type="number" step="0.05" min="0" bind:value={o.x} /></td>
                  <td><input type="number" step="0.05" min="0.1" bind:value={o.width} /></td>
                  <td><input type="number" step="0.05" min="0.1" bind:value={o.height} /></td>
                  <td><input type="number" step="0.05" min="0" value={o.sill ?? 0} oninput={(ev) => (o.sill = Math.max(0, Number(ev.currentTarget.value) || 0))} title="0 = ușă" /></td>
                  <td><input type="number" step="1" min="1" max="3" bind:value={o.king_studs} /></td>
                  <td><input type="number" step="1" min="1" max="3" bind:value={o.jack_studs} /></td>
                  {#if dbl}<td><select value={o.vierendeel ? "v" : "b"} onchange={(ev) => (o.vierendeel = ev.currentTarget.value === "v" ? defaultVierendeel(w.height - o.height - 0.1) : null)}><option value="b">grindă simplă</option><option value="v">Vierendeel (module)</option></select></td>{/if}
                  <td><button class="small ghost" aria-label="Șterge golul" onclick={() => w.openings.splice(i, 1)}>✕</button></td>
                </tr>
              {/each}
            </tbody>
          </table>
          <button class="dashed" onclick={() => w.openings.push({ x: 0.5, width: 0.9, height: 2.1, king_studs: 1, jack_studs: 1, vierendeel: dbl ? defaultVierendeel(w.height - 2.1 - 0.1) : null })}>+ Gol</button>
          {#each w.openings as o, i}
            {#if o.vierendeel}
              {@const vs = o.vierendeel}
              <h4>Buiandrugul golului {i + 1}: grindă Vierendeel (tălpi continue + montanți, pe o față)</h4>
              <div class="grid">
                <label><span>Rânduri de module suprapuse</span>
                  <input type="number" step="1" min="1" max="4" value={1 + (vs.upper_rows?.length ?? 0)} onchange={(ev) => { const k = Math.min(Math.max(Math.round(+ev.currentTarget.value) || 1, 1), 4) - 1; const ur = [...(vs.upper_rows ?? [])]; while (ur.length < k) ur.push({ ...(ur[ur.length - 1] ?? { depth: vs.depth, panels: null }) }); vs.upper_rows = ur.slice(0, k); }} />
                </label>
                <label><span>{vs.upper_rows?.length ? "Rândul 1 (jos): distanța dintre axele tălpilor [m]" : "Distanța dintre axele tălpilor [m]"}</span><input type="number" step="0.05" min="0.2" bind:value={vs.depth} /></label>
                <label><span>{vs.upper_rows?.length ? "Rândul 1: câmpuri între montanți" : "Câmpuri între montanți"}</span><input type="number" step="1" min="1" max="12" bind:value={vs.panels} /></label>
                {#each vs.upper_rows ?? [] as row, r}
                  <label><span>Rândul {r + 2}: distanța dintre axele tălpilor [m]</span><input type="number" step="0.05" min="0.2" bind:value={row.depth} /></label>
                  <label><span>Rândul {r + 2}: câmpuri între montanți</span><input type="number" step="1" min="1" max="12" value={row.panels ?? vs.panels} onchange={(ev) => (row.panels = Math.max(1, Math.round(+ev.currentTarget.value) || 1))} /></label>
                {/each}
                <label><span>Straturi pe talpa de sus (neîncleiate)</span><input type="number" step="1" min="1" max="4" bind:value={vs.chord_layers} /></label>
                <label><span>Straturi pe talpa de jos (neîncleiate)</span><input type="number" step="1" min="1" max="4" value={vs.bottom_chord_layers ?? vs.chord_layers} onchange={(ev) => (vs.bottom_chord_layers = Math.max(1, Math.round(+ev.currentTarget.value) || 1))} /></label>
                {#if vs.upper_rows?.length}
                  <label><span>Straturi pe talpa dintre rânduri (talpa modulului de jos + a celui de sus)</span><input type="number" step="1" min="1" max="6" value={vs.mid_chord_layers ?? vs.chord_layers + (vs.bottom_chord_layers ?? vs.chord_layers)} onchange={(ev) => (vs.mid_chord_layers = Math.max(1, Math.round(+ev.currentTarget.value) || 1))} /></label>
                {/if}
                <label><span>Reazemă pe modulele vecine</span>
                  <select value={vs.over_modules ? "da" : ""} onchange={(ev) => (vs.over_modules = ev.currentTarget.value ? { left: 0.75, right: 0.75 } : null)}>
                    <option value="">nu, doar între montanții golului</option>
                    <option value="da">da, tălpile trec peste module</option>
                  </select>
                </label>
                {#if vs.over_modules}
                  <label><span>Peste modulul din stânga [m]</span><input type="number" step="0.05" min="0" bind:value={vs.over_modules.left} /></label>
                  <label><span>Peste modulul din dreapta [m]</span><input type="number" step="0.05" min="0" bind:value={vs.over_modules.right} /></label>
                {/if}
                <label><span>Nodurile montant–talpă</span>
                  <select value={vs.joint.kind} onchange={(ev) => { const k = ev.currentTarget.value; vs.joint = k === "spring" ? { kind: "spring", k_r: 50 } : ({ kind: k } as typeof vs.joint); }}>
                    <option value="screwed">semi-rigide, din șuruburi</option>
                    <option value="spring">semi-rigide, k_r dat</option>
                    <option value="rigid">rigide</option>
                    <option value="pinned">articulate (tălpile lucrează separat)</option>
                  </select>
                </label>
                {#if vs.joint.kind === "spring"}<label><span>k<sub>r</sub> [kNm/rad]</span><input type="number" step="5" min="1" bind:value={vs.joint.k_r} /></label>{/if}
                <label><span>Diagonale în câmpuri</span>
                  <select value={vs.diagonals?.pattern ?? ""} onchange={(ev) => { const v = ev.currentTarget.value; if (!v) vs.diagonals = null; else if (vs.diagonals) vs.diagonals.pattern = v as "pratt" | "howe"; else vs.diagonals = { ...defaultVierendeelDiagonals(), pattern: v as "pratt" | "howe" }; }}>
                    <option value="">fără (Vierendeel pur)</option>
                    <option value="pratt">da, coboară spre mijloc (întinse)</option>
                    <option value="howe">da, urcă spre mijloc (comprimate)</option>
                  </select>
                </label>
                {#if vs.diagonals}<label><span>Șuruburi la fiecare capăt de diagonală</span><input type="number" step="1" min="1" bind:value={vs.diagonals.count} /></label>{/if}
                {#if vs.screws && vs.joint.kind !== "pinned"}
                  <label><span>Șuruburi pe rând (2 rânduri)</span><input type="number" step="1" min="1" bind:value={vs.screws.per_row} /></label>
                  <label><span>Distanța dintre rânduri z [mm]</span><input type="number" step="5" min="10" bind:value={vs.screws.lever} /></label>
                {/if}
              </div>
              <MemberForm bind:member={vs.chord} {materials} legend="Un strat al tălpii (b = lățimea pe grosimea peretelui, h = înălțimea)" stability={false} bearing={false} />
              <MemberForm bind:member={vs.post} {materials} legend="Montantul (grupul de pe o față; b în planul peretelui)" stability={false} bearing={false} />
              {#if vs.screws && vs.joint.kind !== "pinned"}
                <h4>Șuruburile axiale ale nodului (prin talpă, în capul montantului)</h4>
                <FastenerForm bind:fastener={vs.screws.fastener} kinds={["screw"]} />
              {/if}
              {#if vs.diagonals}
                <MemberForm bind:member={vs.diagonals.member} {materials} legend="Diagonala (articulată la capete, flambaj pe toată lungimea)" stability={false} bearing={false} />
                <h4>Șuruburile diagonalei (în montant, la fiecare capăt)</h4>
                <FastenerForm bind:fastener={vs.diagonals.fastener} kinds={["screw"]} />
              {/if}
              <Hint>Peste module: tălpile buiandrugului continuă peste modulele de lângă gol (lungimea = de la axa montantului de lângă gol la axa montantului de la capătul modulului), cu montanți și reazeme și acolo; grinda devine continuă pe patru reazeme. Diagonalele rămân doar peste gol. Cu diagonale, buiandrugul devine grindă cu zăbrele cu tălpi continue (la un număr impar de câmpuri, cel din mijloc rămâne fără diagonală). Fără diagonale, buiandrugul lucrează ca grindă Vierendeel doar prin momentele din noduri. Cu nodurile semi-rigide din șuruburi, k<sub>r</sub> = 2·n·K<sub>u,ax</sub>·(z/2)², cu K<sub>ser,ax</sub> = 25·d·ℓ<sub>ef</sub> (valoare uzuală din ETA-urile șuruburilor; EC5 nu dă o relație). Momentul din nod se preia printr-un cuplu de forțe axiale în șuruburi. Ca să vezi cât contează nodurile, compară cu varianta articulată (limita inferioară) și cu cea rigidă (limita superioară).</Hint>
            {/if}
          {/each}
        </fieldset>
        </DataSection>

        <DataSection id="wall-members" n={2} title="Piese">
          <MembersTable rows={memberRows} {materials} />
        </DataSection>

        <DataSection id="wall-loads" n={3} title="Încărcări">
        <fieldset>
          <legend>Încărcări pe talpa superioară</legend>
          <div class="grid">
            <label><span>Ce reazemă pe perete</span>
              <select value={ws.source ? `${ws.source.kind}|${ws.source.id}${ws.source.kind === "posts" ? `|${ws.source.purlin ?? "ridge"}` : ""}` : ""} onchange={(e) => setSource(e.currentTarget.value)}>
                <option value="">— nimic (doar ce introduc mai jos) —</option>
                {#each roofOptions as o}<option value="{o.kind}|{o.id}">{o.label}</option>{/each}
              </select>
            </label>
            <label><span>Planșeul</span>
              <select value={ws.floor?.id ?? ""} onchange={(e) => { const v = e.currentTarget.value; ws.floor = v ? { id: v, side: ws.floor?.side ?? "left", on_face: ws.floor?.on_face ?? true, ledger: ws.floor?.ledger ?? defaultLedger() } : null; }}>
                <option value="">— fără planșeu legat —</option>
                {#each p.floors as fl}<option value={fl.id}>{fl.floor.name}</option>{/each}
              </select>
            </label>
            {#if ws.floor}
              {@const fspans = p.floors.find((x) => x.id === ws.floor?.id)?.floor.spans.length ?? 1}
              <label><span>Reazemul planșeului</span>
                <select value={ws.floor.support ? `s${ws.floor.support}` : ws.floor.side} onchange={(e) => { const v = e.currentTarget.value; if (!ws.floor) return; if (v.startsWith("s")) { ws.floor.support = Number(v.slice(1)); ws.floor.on_face = false; } else { ws.floor.support = null; ws.floor.side = v as "left" | "right"; } }}>
                  <option value="left">stânga (capăt)</option>
                  {#each Array.from({ length: Math.max(fspans - 1, 0) }, (_, i) => i + 1) as k}<option value="s{k}">reazem intermediar {k} (perete interior)</option>{/each}
                  <option value="right">dreapta (capăt)</option>
                </select>
              </label>
              {#if !ws.floor.support}
              <label><span>Prinderea planșeului</span>
                <select bind:value={ws.floor.on_face}><option value={true}>la fața panoului (riglă de bordaj)</option><option value={false}>rezemat pe panou (pe talpa superioară)</option></select>
              </label>
              {#if ws.floor.on_face && ws.floor.ledger}<label><span>Șuruburi în fiecare montant</span><input type="number" step="1" min="1" bind:value={ws.floor.ledger.count} /></label>{/if}
              {/if}
            {/if}
            {#if ws.source && ws.source.kind !== "wall" && ws.source.kind !== "posts"}
              <label><span>Reazemul</span>
                <select bind:value={ws.source.side}><option value="left">stânga</option><option value="right">dreapta</option></select>
              </label>
            {/if}
            <label><span>Distanța dintre căpriori / ferme / grinzi [m] (gol = {ws.source ? "din acoperiș" : "încărcare continuă"})</span><input type="number" step="0.05" min="0.1" value={w.load_spacing ?? ""} oninput={(e) => (w.load_spacing = num(e.currentTarget.value))} /></label>
            <label><span>{dbl ? "Excentricitatea încărcării față de mijlocul panoului [mm]" : "Excentricitatea încărcării [mm] (+ spre interior)"}</span><input type="number" step="5" bind:value={w.eccentricity} /></label>
            <label><span>{dbl ? "Greutatea peretelui (paie, tencuieli, fără montanți) [kN/m²]" : "Greutatea peretelui (plăci, izolație, finisaje) [kN/m²]"}</span><input type="number" step="0.05" min="0" bind:value={w.dead_load} /></label>
            <label><span>Talpa superioară</span>
              <select bind:value={w.top_plate_layers}><option value={1}>simplă</option><option value={2}>dublă (2 straturi neîncleiate)</option></select>
            </label>
            <label class="inline"><input type="checkbox" bind:checked={w.loads_over_studs} /> Căpriorii / fermele cad deasupra montanților</label>
          </div>
          {#if ws.floor?.on_face && ws.floor.ledger}
            <MemberForm bind:member={ws.floor.ledger.member} {materials} legend="Rigla de bordaj a planșeului (b = grosimea, prinsă de montanți)" stability={false} bearing={false} />
            <FastenerForm bind:fastener={ws.floor.ledger.fastener} kinds={["screw", "bolt", "nail_ring"]} />
            <fieldset>
              <legend>Prinderea panourilor de planșeu de riglă</legend>
              <label class="inline"><input type="checkbox" checked={!!ws.floor.ledger.panel_fix} onchange={(e) => (ws.floor!.ledger!.panel_fix = e.currentTarget.checked ? { fastener: { kind: "screw", d: 8, length: 100, f_u: 800, predrilled: false } as Fastener, per_row: 3, end_t: 50 } : null)} /> Verifică șuruburile din capul fiecărui panou</label>
              {#if ws.floor.ledger.panel_fix}
                <div class="grid">
                  <label><span>Șuruburi sus (și tot atâtea jos) la fiecare panou</span><input type="number" step="1" min="1" bind:value={ws.floor.ledger.panel_fix.per_row} /></label>
                  <label><span>Grosimea piesei de capăt a panoului [mm]</span><input type="number" step="5" min="20" bind:value={ws.floor.ledger.panel_fix.end_t} /></label>
                </div>
                <FastenerForm bind:fastener={ws.floor.ledger.panel_fix.fastener} kinds={["screw", "bolt", "nail_ring"]} />
              {/if}
            </fieldset>
          {/if}
          <h4>Încărcări suplimentare [kN/m, în jos] (planșeu, alte acoperișuri)</h4>
          <table class="input small">
            <thead><tr><th>Acțiune</th><th>q [kN/m]</th><th></th></tr></thead>
            <tbody>
              {#each w.top_loads as l, i}
                <tr>
                  <td><select bind:value={l.action}>{#each p.actions as a, k}<option value={k}>{a.name}</option>{/each}</select></td>
                  <td><input type="number" step="0.1" bind:value={l.value} /></td>
                  <td><button class="small ghost" aria-label="Șterge încărcarea" onclick={() => w.top_loads.splice(i, 1)}>✕</button></td>
                </tr>
              {/each}
            </tbody>
          </table>
          <button class="dashed" onclick={() => addValue(w.top_loads)}>+ Încărcare</button>
          <Hint>Din șarpantă se ia reacțiunea căpriorilor pe cosoroabă (pe acțiuni, la distanța dintre căpriori); din fermă reacțiunea pe reazem. Vântul pe acoperiș are alte direcții decât cel pe pereți, așa că montanții primesc la fiecare ipoteză de vânt apăsarea maximă din vântul pe acoperiș, iar ancorarea la răsturnare ridicarea maximă.</Hint>
        </fieldset>

        {#if (w.point_loads ?? []).length}
          <fieldset>
            <legend>Forțe concentrate venite din alte elemente</legend>
            <table class="small">
              <thead><tr><th>De la</th><th>x [m]</th><th>Montanți</th>{#each p.actions as a}<th>{a.name} [kN]</th>{/each}</tr></thead>
              <tbody>
                {#each w.point_loads ?? [] as l}
                  <tr>
                    <td>{l.name}</td>
                    <td class="mono">{fmtNum(l.x)}</td>
                    <td><input class="num" type="number" min="1" step="1" bind:value={l.studs} aria-label="Montanți sub forță" /></td>
                    {#each p.actions as _, ai}<td class="mono">{fmtNum(l.values.find((v) => v.action === ai)?.value ?? 0)}</td>{/each}
                  </tr>
                {/each}
              </tbody>
            </table>
            <Hint>Se actualizează singure din elementul care le dă (grindă din plan, reazem al unei structuri 3D). Pozitiv = apasă peretele. Le preia grupul de montanți de sub forță.</Hint>
          </fieldset>
        {/if}

        <fieldset>
          <legend>Vânt pe perete (CR 1-1-4)</legend>
          <div class="grid">
            <label class="inline"><input type="checkbox" bind:checked={w.auto_wind} /> Vânt din datele proiectului</label>
            {#if w.auto_wind}
              <label><span>Zona</span>
                <select value={w.wind_zone ?? ""} onchange={(e) => (w.wind_zone = (e.currentTarget.value || null) as typeof w.wind_zone)}>
                  <option value="">toate zonele A–E (ipoteze exclusive)</option>
                  {#each WALL_ZONES as z}<option value={z.id}>{z.label}</option>{/each}
                </select>
              </label>
            {/if}
          </div>
          <Hint>h/d din dimensiunile clădirii din „Date proiect” (înălțimea z<sub>e</sub>); fără dimensiuni se ia h/d = 5 (acoperitor). c<sub>pi</sub> = −0,3 la presiune și +0,2 la suctiune.</Hint>
        </fieldset>
        </DataSection>

        <DataSection id="wall-opt" n={4} title={dbl ? "Forțe orizontale în plan și ancoraje" : "Placare, diafragmă și ancoraje"}>

{#if !dbl}
        <fieldset>
          <legend>Placare și diafragmă (EC5 9.2.4.2 / 9.2.4.3)</legend>
          <div class="grid">
            <label><span>Fețe placate cu plăci structurale</span>
              <select bind:value={w.sheathing.sides}><option value={0}>niciuna</option><option value={1}>o față</option><option value={2}>ambele fețe (aceeași placă)</option></select>
            </label>
            <label><span>Placa</span><select bind:value={w.sheathing.panel.kind}>{#each PANEL_KINDS as k}<option value={k.id}>{k.label}</option>{/each}</select></label>
            <label><span>Grosime [mm]</span><input type="number" step="1" min="6" bind:value={w.sheathing.panel.t} /></label>
            {#if w.sheathing.panel.kind === "plywood"}<label><span>ρ<sub>k</sub> placaj [kg/m³]</span><input type="number" step="10" min="300" bind:value={w.sheathing.panel.rho_k} /></label>{/if}
            <label><span>Lățimea plăcii [m]</span><input type="number" step="0.05" min="0.3" bind:value={w.sheathing.panel_width} /></label>
            <label><span>Distanța între tije pe margini [mm]</span><input type="number" step="10" min="20" bind:value={w.sheathing.spacing} /></label>
          </div>
          <FastenerForm bind:fastener={w.sheathing.panel.fastener} kinds={["nail_smooth", "nail_ring", "screw"]} />
          {#if w.sheathing.sides === 2}
            <label class="inline"><input type="checkbox" checked={!!w.sheathing.second} onchange={(e) => (w.sheathing.second = e.currentTarget.checked ? { panel: $state.snapshot(w.sheathing.panel), spacing: w.sheathing.spacing } : null)} /> Pe a doua față altă placă / alte tije</label>
            {#if w.sheathing.second}
              <h4>Fața 2</h4>
              <div class="grid">
                <label><span>Placa</span><select bind:value={w.sheathing.second.panel.kind}>{#each PANEL_KINDS as k}<option value={k.id}>{k.label}</option>{/each}</select></label>
                <label><span>Grosime [mm]</span><input type="number" step="1" min="6" bind:value={w.sheathing.second.panel.t} /></label>
                {#if w.sheathing.second.panel.kind === "plywood"}<label><span>ρ<sub>k</sub> placaj [kg/m³]</span><input type="number" step="10" min="300" bind:value={w.sheathing.second.panel.rho_k} /></label>{/if}
                <label><span>Distanța între tije pe margini [mm]</span><input type="number" step="10" min="20" bind:value={w.sheathing.second.spacing} /></label>
                <label class="inline" title="EC5 9.2.4.2(7): la plăci diferite se adaugă 75% din capacitatea feței mai slabe dacă tijele au module de lunecare apropiate, altfel 50%"><input type="checkbox" bind:checked={w.sheathing.similar_slip} /> Tije cu lunecare apropiată (75%; altfel 50%)</label>
              </div>
              <FastenerForm bind:fastener={w.sheathing.second.panel.fastener} kinds={["nail_smooth", "nail_ring", "screw"]} />
            {/if}
          {/if}
          <label class="inline"><input type="checkbox" bind:checked={w.racking.enabled} /> Verifică diafragma (forțe orizontale în planul peretelui)</label>
          {#if w.racking.enabled}
            <div class="grid">
              <label><span>Metoda</span>
                <select bind:value={w.racking.method}>
                  <option value="A">A (EC5 9.2.4.2): panouri ancorate la capete</option>
                  <option value="B">B (EC5 9.2.4.3): cu kd, ki,q, ks, kn</option>
                </select>
              </label>
            </div>
            {@render rackingCommon()}
            <Hint>Panourile pline dintre goluri lucrează ca diafragme; plăcile cu b<sub>i</sub> &lt; h/2 au c<sub>i</sub> = b<sub>i</sub>/(h/2), cele cu b<sub>i</sub> &lt; h/4 nu contează. Forța se împarte proporțional cu capacitatea. Ancorarea la capătul panoului: F<sub>t</sub> = F<sub>v</sub>·h/b, minus greutatea permanentă pe s/2 (cu γ<sub>G</sub> = 1,0) și cu ridicarea din vântul pe acoperiș.</Hint>
          {/if}
        </fieldset>
        {:else}
        <fieldset>
          <legend>Forțe orizontale în planul peretelui</legend>
          <div class="grid">
            <label><span>Preluarea</span>
              <select value={bracingChoice} onchange={(ev) => setBracing(ev.currentTarget.value as BracingChoice)}>
                <option value="none">fără diafragmă: le preiau alți pereți</option>
                <option value="timber">diagonale de lemn în panourile de capăt</option>
                <option value="strap">benzi metalice diagonale (în X)</option>
              </select>
            </label>
          </div>
          {#if w.racking.enabled && w.racking.bracing}
            {@const br = w.racking.bracing}
            <div class="grid">
              <label><span>Panouri contravântuite în perete</span><input type="number" step="1" min="1" bind:value={br.panels} /></label>
              <label><span>Lățimea panoului contravântuit (între axele montanților) [m]</span><input type="number" step="0.05" min="0.3" bind:value={br.panel_width} /></label>
              <label><span>Diagonale pe înălțime (zig-zag între rigle)</span><input type="number" step="1" min="1" max="8" bind:value={br.bays} /></label>
              <label><span>Fețe contravântuite pe panou</span><select bind:value={br.faces}><option value={1}>o față</option><option value={2}>ambele fețe</option></select></label>
              <label><span>Tije la fiecare capăt al diagonalei</span><input type="number" step="1" min="1" bind:value={br.fastener_count} /></label>
              {#if br.member.kind === "strap"}
                <label><span>Lățimea benzii [mm]</span><input type="number" step="5" min="10" bind:value={br.member.strap.width} /></label>
                <label><span>Grosimea benzii [mm]</span><input type="number" step="0.5" min="0.5" bind:value={br.member.strap.t} /></label>
                <label><span>Diametrul găurilor [mm]</span><input type="number" step="0.5" min="1" bind:value={br.member.strap.hole_d} /></label>
                <label><span>Găuri pe o secțiune</span><input type="number" step="1" min="0" bind:value={br.member.strap.holes_across} /></label>
                <label><span>f<sub>u</sub> oțel [N/mm²]</span><input type="number" step="10" min="200" bind:value={br.member.strap.f_u} /></label>
              {/if}
            </div>
            {#if br.member.kind === "timber"}
              <MemberForm bind:member={br.member.member} {materials} legend="Diagonala (b = grosimea străpunsă de șuruburi, h = lățimea în planul feței)" stability={false} bearing={false} />
            {/if}
            <h4>{br.member.kind === "timber" ? "Șuruburile de la capetele diagonalei" : "Cuiele benzii în montant"}</h4>
            <FastenerForm bind:fastener={br.fastener} kinds={br.member.kind === "timber" ? ["screw", "bolt"] : ["nail_ring", "nail_smooth", "screw"]} />
            <h4>Legătura dintre module</h4>
            <div class="grid">
              <label class="check"><input type="checkbox" bind:checked={br.whole_wall} onchange={() => { if (br.whole_wall && !br.module_joint) br.module_joint = defaultModuleJoint(); }} /> <span>Modulele legate între ele: peretele lucrează ca o singură consolă (răsturnarea pe lungimea peretelui)</span></label>
              {#if br.whole_wall && br.module_joint}
                <label><span>Distanța dintre tije pe înălțime, pe o față [m]</span><input type="number" step="0.05" min="0.1" bind:value={br.module_joint.spacing} /></label>
              {/if}
            </div>
            {#if br.whole_wall && br.module_joint}
              <FastenerForm bind:fastener={br.module_joint.fastener} kinds={["screw", "bolt", "nail_ring"]} />
              <Hint>Montanții de la capetele peretelui primesc ±F<sub>h</sub>·h/L (pe cele două fețe ale cadrului), iar îmbinarea dintre două module vecine preia lunecarea verticală F<sub>h</sub>·h/L, împărțită pe fețe. Frecarea dintre lemnul brut și tencuiala nu se iau în calcul.</Hint>
            {/if}
            {@render rackingCommon()}
            <Hint>Panoul contravântuit lucrează ca o grindă cu zăbrele în consolă: montanții sunt tălpile, diagonalele (una pe fiecare travee dintre rigle, în zig-zag) zăbrelele. Forța orizontală se împarte egal pe panourile și fețele contravântuite: F<sub>d</sub> = F<sub>h</sub> / (n·cos α), cu α unghiul diagonalei dintr-o travee. Diagonala de lemn lucrează întinsă sau comprimată (flambaj pe toată lungimea), banda doar întinsă, de aceea se pune în X. Montanții panoului contravântuit primesc ±F<sub>h</sub>·h/b, preluat la capăt de ancorajul la răsturnare.</Hint>
          {:else}
            <Hint>Peretele preia doar încărcările verticale și vântul perpendicular; forțele orizontale în plan trebuie preluate de alți pereți (cu plăci colaborante sau contravântuiți).</Hint>
          {/if}
        </fieldset>
        {/if}

        <fieldset>
          <legend>Săgeata buiandrugilor</legend>
          <label><span>Categoria (NB Tabel 7.3)</span>
            <select bind:value={w.lintel_sls}>{#each DEFLECTION_CATEGORIES as c}<option value={c.id}>{c.label}</option>{/each}</select>
          </label>
        </fieldset>
        </DataSection>
      </DataLayout>
    {/if}
  </main>

  <ChecksPanel {groups} />
{/if}



<style>
  .wall-rows tr.active td { background: #eef4fb; }
</style>
