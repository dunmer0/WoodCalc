<script lang="ts">
  import { wasStopped } from "../invoke";
  import CaseSelect from "../ui/CaseSelect.svelte";
  import Tabs from "../ui/Tabs.svelte";
  import { plainActions } from "../util";
  import { autoRecalc } from "../ui/recalc.svelte";
  import DataLayout from "../ui/DataLayout.svelte";
  import Hint from "../ui/Hint.svelte";
  import { expandable } from "../ui/expandable";
  // Nod cu mai multe piese prinse cu tije: piesele la unghiuri oarecare, placă metalică de formă
  // oarecare, forțele împărțite pe tije după rigiditate (cu redistribuire plastică).
  import Asm3dPanel from "./Asm3dPanel.svelte";
  import { analyzeConverted, asmCheckGroups, SPACING_CHECKS, nodeToAssembly, nodeUtils, singular3d, type AssemblyReport, type AssemblySpec } from "./assembly";
  import ChecksPanel from "../element/ChecksPanel.svelte";
  import Crumb from "../ui/Crumb.svelte";
  import FastenerForm from "../joints/FastenerForm.svelte";
  import NodeDrawing from "./NodeDrawing.svelte";
  import PlateSection from "./PlateSection.svelte";
  import PiecesSection from "./PiecesSection.svelte";
  import PlateSetup from "./PlateSetup.svelte";
  import { applySetup, fixProblem, PLATE_FIXES, plateText, setupOf } from "./plateSetup";
  import { analyzeNode, defaultGroup, flushFit, newMember, proposedStep, seatTarget, PLATE_STEELS, zeroForces, type Link, type NodeMember, type NodeReport, type P2 } from "./nodes";
  import { seismicSite, select, store, type JointState, type Project } from "../project.svelte";
  import { structureNode, type Node3dKind, type StructureState } from "../structure/structure3d";
  import { JointPlanner, nodeList } from "../structure/structureJoints";
  import { DURATIONS, FASTENER_KINDS, fmtNum, pct, utilClass, type CheckResult, type FastenerKind, type MaterialEntry } from "../types";

  let { materials }: { materials: MaterialEntry[] } = $props();
  const js = $derived(store.project.joints[store.view.index]);
  const ns = $derived(js?.node);
  let report = $state<NodeReport | null>(null);
  let error = $state("");
  let caseIdx = $state<number | null>(null);
  // motorul 3D (plăci shell, lemn FE): pentru nodurile cu placă de oțel și fără prinderi lemn pe lemn
  let asmSpec = $state<AssemblySpec | null>(null);
  let asmReport = $state<AssemblyReport | null>(null);
  let asmNote = $state("");
  const want3d = $derived(!!ns && ns.engine3d !== false && !!ns.spec.plate);

  /** Stâlpul pe care apasă grinda, când eforturile vin din structura 3D */
  const contactPost = $derived(ns ? (ns.spec.rest?.post ?? [ns.forces, ...(ns.others ?? []).map((o) => o.forces)].flat().map((row) => row.findIndex((f) => f.p)).find((i) => i >= 0) ?? -1) : -1);

  // acțiunile: ale nodului (preluat din fermă / șarpantă) sau ale proiectului
  const actionList = $derived(ns?.actions ?? store.project.actions);
  // eforturile pe acțiuni urmăresc lista de acțiuni și piesele
  $effect(() => {
    if (!ns) return;
    const nm = ns.spec.members.length;
    while (ns.forces.length < actionList.length) ns.forces.push([]);
    for (const row of ns.forces) { while (row.length < nm) row.push(zeroForces()); if (row.length > nm) row.splice(nm); }
    for (const o of ns.others ?? []) for (const row of o.forces) while (row.length < nm) row.push(zeroForces());
    for (const c of ns.direct) { while (c.forces.length < nm) c.forces.push(zeroForces()); if (c.forces.length > nm) c.forces.splice(nm); }
  });

  /** Calculele cu care se caută plăcuța după eforturi */
  function utils() {
    const n = $state.snapshot(ns!) as NonNullable<typeof ns>;
    const actions = plainActions(ns!.actions ?? store.project.actions);
    return nodeUtils({ actions: js.mode === "actions" ? actions : null, forces: n.forces, direct: n.direct, others: n.others, engine3d: n.engine3d, spacing: n.spacing });
  }


  autoRecalc({
    key: () => (ns ? JSON.stringify([ns.spec, js.mode, ns.forces, ns.others, ns.direct, actionList, ns.engine3d, ns.spacing]) : null),
    delay: 200,
    reset: () => {
      report = null;
      asmReport = null;
      asmSpec = null;
      caseIdx = null;
    },
    run: async (stale, own) => {
      const cur = js;
      if (!cur?.node) return;
      try {
        const actions = plainActions(cur.node.actions ?? store.project.actions);
        const s = $state.snapshot(cur.node.spec);
        // cu motorul 3D, calculul în plan dă doar desenul (fără ipoteze, e rapid)
        const try3d = cur.node.engine3d !== false && !!s.plate && !s.members.some((m) => m.group?.link.kind === "timber");
        const forces = $state.snapshot(cur.node.forces).slice(0, actions.length);
        const direct = $state.snapshot(cur.node.direct);
        const others = $state.snapshot(cur.node.others);
        const full = () => own(() => (cur.mode === "actions" ? analyzeNode(s, actions, forces, [], others) : analyzeNode(s, [], [], direct)));
        let r = try3d ? await analyzeNode(s, [], [], []) : await full();
        report = r;
        error = "";
        if (!try3d) {
          cur.lastUtil = r.max_utilization;
          if (caseIdx !== null && caseIdx >= r.cases.length) caseIdx = null;
        }
        if (stale()) return; // a pornit între timp un calcul mai nou
        if (try3d) {
          try {
            const conv = cur.mode === "actions"
              ? await nodeToAssembly(s, forces, [], others)
              : await nodeToAssembly(s, [], $state.snapshot(cur.node.direct));
            if (stale()) return;
            conv.spec.spacing = cur.node.spacing ?? "all";
            const a = await own(() => analyzeConverted(conv, cur.mode === "actions" ? actions : null));
            if (stale()) return; // a pornit între timp un calcul mai nou
            if (singular3d(a))
              throw s.plate!.position === "outer_one"
                ? "tijele unei piese sunt pe o singură linie, deci piesa se poate răsuci; pune cel puțin două rânduri, pentru că în plan nu intră excentricitatea plăcii de pe o față"
                : "tijele unei piese sunt pe o singură linie, deci în 3D piesa se poate răsuci";
            asmSpec = conv.spec;
            asmReport = a;
            asmNote = "";
            cur.lastUtil = a.max_utilization;
            if (caseIdx !== null && caseIdx >= a.cases.length) caseIdx = null;
          } catch (e) {
            if (stale()) return;
            // un calcul oprit nu e un nod care „nu se poate calcula”
            if (wasStopped(e)) throw e;
            asmSpec = null;
            asmReport = null;
            asmNote = `Nodul nu se poate calcula cu motorul 3D (${String(e)}); s-a folosit calculul în plan.`;
            r = await full();
            if (stale()) return;
            report = r;
            cur.lastUtil = r.max_utilization;
          }
        } else {
          asmSpec = null;
          asmReport = null;
          asmNote = "";
        }
      } catch (e) {
        if (stale()) return;
        report = null;
        error = String(e);
      }
    },
  });

  const shown = $derived(report ? (caseIdx ?? report.governing ?? 0) : 0);
  const result = $derived(report?.cases[shown] ?? null);
  const use3d = $derived(want3d && !!asmReport && !!asmSpec);
  const groups = $derived.by<{ title: string; checks: CheckResult[] }[]>(() => {
    if (use3d) return asmCheckGroups(asmReport, asmReport!.cases[caseIdx ?? asmReport!.governing ?? 0] ?? null);
    if (!report) return [];
    const out = [{ title: "Alcătuire", checks: report.geometry }];
    if (result) {
      for (const m of result.members) if (m.checks.length) out.push({ title: `${m.name} · ${result.name}`, checks: m.checks });
      if (result.plate.length) out.push({ title: `Placa · ${result.name}`, checks: result.plate });
    }
    return out;
  });

  // ---------------- editarea pieselor ----------------
  function addMember() {
    const s = ns!.spec;
    s.members.push(newMember(s.members.length, 90));
  }
  function removeMember(i: number) {
    const s = ns!.spec;
    if (s.members.length <= 1) return;
    s.members.splice(i, 1);
    for (const m of s.members) {
      const l = m.group?.link;
      if (l?.kind === "timber") {
        if (l.target === i) m.group!.link = { kind: "plate" };
        else if (l.target > i) l.target -= 1;
      }
    }
    for (const m of s.members) {
      if (!m.fit) continue;
      if (m.fit.on === i) m.fit = null;
      else if (m.fit.on > i) m.fit.on -= 1;
    }
    if (s.rest) {
      if (s.rest.post === i) s.rest = null;
      else if (s.rest.post > i) s.rest.post -= 1;
    }
    if (s.bearing >= s.members.length) s.bearing = 0;
    else if (s.bearing > i) s.bearing -= 1;
    for (const row of ns!.forces) row.splice(i, 1);
    for (const o of ns!.others ?? []) for (const row of o.forces) row.splice(i, 1);
    for (const c of ns!.direct) c.forces.splice(i, 1);
  }
  function setPieces(m: NodeMember, n: number) {
    m.pieces = Math.min(4, Math.max(1, Math.round(n || 1)));
    m.gap = m.pieces > 1 ? m.gap || m.b : 0;
  }
  // capătul piesei: drept, tăiat la fața altei piese sau chertat în ea
  const endValue = (m: NodeMember) => (!m.fit ? "square" : m.fit.t_v > 0 ? m.fit.step : "flush");
  function setEnd(i: number, v: string) {
    const s = ns!.spec, m = s.members[i];
    if (v === "square") { m.fit = null; return; }
    const on = m.fit?.on ?? seatTarget(s, i);
    if (on < 0) return;
    const f = m.fit ?? flushFit(on);
    m.fit = { ...f, t_v: v === "flush" ? 0 : f.t_v || proposedStep(s.members[on].h), step: v === "heel" ? "heel" : "front" };
  }
  function linkValue(l: Link): string {
    return l.kind === "plate" ? "plate" : `${l.target}:${l.double ? (l.center ? "dc" : "d") : "s"}`;
  }
  function setLink(i: number, v: string) {
    const g = ns!.spec.members[i].group!;
    if (v === "plate") { g.link = { kind: "plate" }; return; }
    const [t, mode] = v.split(":");
    g.link = { kind: "timber", target: Number(t), double: mode !== "s", center: mode === "dc" };
  }
  function toggleGroup(i: number, on: boolean) {
    const m = ns!.spec.members[i];
    m.group = on ? defaultGroup(ns!.spec.plate ? { kind: "plate" } : { kind: "timber", target: ns!.spec.bearing === i ? 0 : ns!.spec.bearing, double: false, center: false }) : null;
  }

  // ---------------- placa ----------------
  function setPlate(on: boolean) {
    if (on) applySetup(ns!.spec, { place: "both", perforated: true, fix: "nail" });
    else ns!.spec.plate = null;
  }
  const perforated = $derived(!!ns?.spec.plate?.perforated);
  /** tijele care merg cu poziția și tipul plăcii */
  const plateKinds = $derived.by((): FastenerKind[] | null => {
    const s = ns && setupOf(ns.spec);
    if (!s) return null;
    // nici amestecate: alcătuirea (o tăietură din fiecare față / prin tot) e aceeași pe tot nodul
    const through = ns!.spec.plate!.position === "outer_both";
    const ok = PLATE_FIXES.map((f) => f.id).filter((f) => !fixProblem(s, f) && (s.place !== "both" || (f === "bolt") === through));
    return ok.flatMap((f): FastenerKind[] => (f === "nail" ? ["nail_ring", "nail_smooth"] : [f]));
  });
  const steelLabel = $derived(PLATE_STEELS.find((s) => s.f_y === ns?.spec.plate?.f_y)?.label ?? "");
  function setSteel(label: string) {
    const s = PLATE_STEELS.find((x) => x.label === label);
    if (s && ns?.spec.plate) { ns.spec.plate.f_y = s.f_y; ns.spec.plate.f_u = s.f_u; }
  }
  let outlineText = $state("");
  $effect(() => {
    const o = ns?.spec.plate?.outline;
    outlineText = o && o.length ? o.map((p) => `${Math.round(p[0])} ${Math.round(p[1])}`).join("\n") : "";
  });
  function applyOutline(text: string) {
    if (!ns?.spec.plate) return;
    const pts: P2[] = text
      .split(/\n|;/)
      .map((l) => l.trim().split(/[\s,]+/).map(Number))
      .filter((a) => a.length >= 2 && a.every((x) => Number.isFinite(x)))
      .map((a) => [a[0], a[1]] as P2);
    ns.spec.plate.outline = pts.length >= 3 ? pts : [];
  }
  function copyAutoOutline() {
    if (ns?.spec.plate && report) ns.spec.plate.outline = report.outline.map((p) => [Math.round(p[0]), Math.round(p[1])] as P2);
  }
  let jtab: "results" | "data" = $state("results");
  // nodul vine dintr-o structură 3D: întoarcere și actualizarea eforturilor
  const src3d = $derived(js?.from3d ? (store.project.structures ?? []).findIndex((x) => x.id === js.from3d!.structure) : -1);
  let syncMsg = $state("");
  /** Îmbinarea unui grup de noduri: eforturile tuturor nodurilor, cu tijele păstrate */
  async function refreshCover() {
    const st = (store.project.structures ?? [])[src3d];
    const pl = new JointPlanner($state.snapshot(st) as StructureState, $state.snapshot(store.project) as Project);
    const key = js!.from3d!.cover!.key;
    const k = (await pl.groups()).findIndex((g) => g.key === key);
    const loads = k < 0 ? [] : pl.open((await pl.groups())[k]);
    if (!loads.length) {
      syncMsg = "Nodurile îmbinării s-au schimbat în structură. Deschide structura și apasă „Actualizează îmbinările”.";
      return;
    }
    const c = $state.snapshot(js!) as JointState;
    await pl.write(k, loads, c, { utilization: c.lastUtil ?? 0, option: c.from3d!.cover!.option, auto: c.from3d!.cover!.auto });
    Object.assign(js!, { node: c.node, from3d: c.from3d });
    syncMsg = "Eforturile tuturor nodurilor au fost luate din nou din structura 3D; tijele au rămas cum le-ai pus.";
  }
  async function refreshFrom3d() {
    const f = js?.from3d, st = (store.project.structures ?? [])[src3d];
    if (!f || !st || !ns) return;
    const p = store.project;
    try {
      if (f.cover) {
        await refreshCover();
        return;
      }
      const r = await structureNode($state.snapshot(st.spec), $state.snapshot(p.actions), $state.snapshot(p.snow), $state.snapshot(p.wind), seismicSite(p), f.node, f.normal, f.kind as Node3dKind);
      if (r.input.spec.members.length !== ns.spec.members.length) {
        syncMsg = `Nodul din structură are acum ${r.input.spec.members.length} piese (aici ${ns.spec.members.length}): creează-l din nou din structura 3D.`;
        return;
      }
      ns.forces = r.input.forces;
      ns.actions = r.input.actions;
      ns.spec.members.forEach((m, i) => { m.angle_deg = r.input.spec.members[i].angle_deg; });
      syncMsg = "Eforturile și unghiurile au fost luate din nou din structura 3D; tijele au rămas cum le-ai pus.";
    } catch (e) {
      syncMsg = String(e);
    }
  }
</script>

{#if js && ns}
  <main class="center">
    <Crumb />
    <div class="title-row">
      <h1>{js.name}</h1>
      <span class="muted">{ns.spec.members.length} piese · {report?.bolts.length ?? 0} tije{ns.spec.plate ? ` · ${plateText(ns.spec.plate)}` : ""}</span>
    </div>
    {#if js.from3d}
      <div class="from3d small">
        {#if src3d >= 0}
          Din structura 3D „{store.project.structures?.[src3d]?.spec.name ?? ""}”, {#if js.from3d.cover}{js.from3d.cover.places.length === 1 ? "nodul" : `${new Set(js.from3d.cover.places.map((x) => x.node)).size} noduri identice:`} {nodeList(js.from3d.cover.places)}.{:else}nodul {js.from3d.node + 1}.{/if}
          <button class="small outline" onclick={() => select("structure", src3d)}>↩ Deschide structura</button>
          <button class="small outline" onclick={refreshFrom3d}>Actualizează eforturile din 3D</button>
        {:else}<span class="muted">Structura 3D din care vine nodul a fost ștearsă.</span>{/if}
        {#if syncMsg}<span class="muted">{syncMsg}</span>{/if}
      </div>
    {/if}
    <Tabs bind:value={jtab} tabs={[{ id: "results", label: "Rezultate" }, { id: "data", label: "Date" }]} />
    {#if error}<p class="bad">{error}</p>{/if}
    {#if want3d && asmNote}<Hint>{asmNote}</Hint>{/if}

    {#if use3d}
      <Asm3dPanel spec={asmSpec!} report={asmReport!} bind:caseIdx notes={ns.notes ?? []} />
    {/if}

    <figure class="panel" use:expandable>
      <figcaption class="muted small">{use3d ? "Schema nodului în plan (datele de intrare). " : ""}Nodul în plan: originea (cercul roșu) e intersecția axelor; fiecare piesă pornește din nod pe direcția unghiului ei. Tijele sunt colorate după utilizare în ipoteza afișată; piesa hașurată este reazemul.</figcaption>
      <NodeDrawing spec={ns.spec} {report} {result} />
      <PlateSection spec={ns.spec} />
      <PiecesSection spec={ns.spec} />
      {#if report && report.cases.length && !use3d}
        <CaseSelect cases={report.cases} governing={report.governing} bind:value={caseIdx} />
      {/if}
    </figure>

    {#if jtab === "results"}
    {#if report && result && !use3d}
      <section class="panel">
        <h3>Forțele pe tije · {result.name}</h3>
        <p class="small muted">
          Reazem ({ns.spec.members[ns.spec.bearing]?.name}): N = {fmtNum(result.reaction.n)} kN, V = {fmtNum(result.reaction.v)} kN, M = {fmtNum(result.reaction.m)} kNm
          {#if result.plastic_bolts} · {result.plastic_bolts} tije plasticizate{/if}
          {#if result.mechanism}<span class="bad"> · nodul e mecanism / colaps</span>{/if}
        </p>
        <table class="data">
          <thead><tr><th>Piesa</th><th>Tija</th><th>F [kN]</th><th>α [°]</th><th>α țintă [°]</th><th>F<sub>v,Rd</sub> [kN]</th><th>Mod</th><th>Lunecare [mm]</th><th>Utilizare</th></tr></thead>
          <tbody>
            {#each result.bolts as b, i}
              {@const info = report.bolts[i]}
              <tr>
                <td>{ns.spec.members[info.member]?.name}</td>
                <td class="mono">{report.bolts.slice(0, i + 1).filter((x) => x.member === info.member).length}</td>
                <td class="mono">{fmtNum(b.f_abs)}</td>
                <td class="mono">{fmtNum(b.alpha1, 0)}</td>
                <td class="mono">{ns.spec.members[info.member]?.group?.link.kind === "timber" ? fmtNum(b.alpha2, 0) : "—"}</td>
                <td class="mono">{fmtNum(b.rd)}</td>
                <td class="mono small">{b.mode}{b.ductile ? "" : " (fragil)"}</td>
                <td class="mono">{fmtNum(b.slip, 2)}</td>
                <td class="mono {utilClass(b.utilization)}">{pct(b.utilization)}{b.plastic ? " ◆" : ""}</td>
              </tr>
            {/each}
          </tbody>
        </table>
        <Hint>◆ = tijă ajunsă la F<sub>v,Rd</sub> (plasticizată); restul forței s-a redistribuit pe celelalte tije.</Hint>
        {#each report.groups as g}<p class="small muted">{g.title} · K<sub>ser</sub> = {fmtNum(g.k_ser, 0)} N/mm pe tijă · K<sub>u</sub> = {fmtNum(g.k_u, 0)} N/mm</p>{/each}
        {#each [...(ns.notes ?? []), ...report.notes] as n}<Hint>{n}</Hint>{/each}
      </section>
    {/if}

    {/if}
    {#if jtab === "data"}
    <DataLayout sections={[{ id: "nd-s1", label: "Nod" }, { id: "nd-s2", label: "Placa metalică" }, { id: "nd-s3", label: "Eforturi pe piese, în nod" }]}>
      <fieldset id="nd-s1" class="sec">
        <legend>Nod</legend>
        <div class="grid">
          <label><span>Nume</span><input bind:value={js.name} /></label>
          <label><span>Clasa de exploatare</span>
            <select bind:value={ns.spec.service_class}><option value="SC1">1</option><option value="SC2">2</option><option value="SC3">3</option></select>
          </label>
          <label><span>Piesa-reazem</span>
            <select bind:value={ns.spec.bearing}>{#each ns.spec.members as m, i}<option value={i}>{m.name}</option>{/each}</select>
          </label>
          {#if ns.spec.plate}
            <label class="inline" title="Plăcile de oțel în element finit shell (încovoiere + membrană), lemnul din zona tijelor în element finit ortotrop, nodul văzut în 3D. Debifat = calculul în plan (placă membrană, lemn rigid)."><input type="checkbox" checked={ns.engine3d !== false} onchange={(e) => (ns!.engine3d = e.currentTarget.checked)} /> Calcul 3D (plăci shell, lemn FE)</label>
            {#if ns.engine3d !== false}
              <label title="Distanțele minime EC5 depind de unghiul forței, deci se verifică pe fiecare ipoteză."><span>Distanțele minime ale tijelor</span>
                <select value={ns.spacing ?? "all"} onchange={(e) => (ns!.spacing = e.currentTarget.value as typeof ns.spacing)}>{#each SPACING_CHECKS as o}<option value={o.id}>{o.label}</option>{/each}</select>
              </label>
            {/if}
          {/if}
          {#if contactPost >= 0}
            <label class="inline" title="Apăsarea grinzii trece direct în stâlp, prin contact (EC5 6.1.5); tijele duc doar forța orizontală, momentul și ridicarea din vânt. Debifat = tijele duc tot."><input type="checkbox" checked={!!ns.spec.rest} onchange={(e) => (ns!.spec.rest = e.currentTarget.checked ? { post: contactPost, k_c90: 1 } : null)} /> Grinda stă pe stâlp</label>
          {/if}
          <label class="inline" title="Tijele cu mod de cedare ductil rămân la Fv,Rd și restul forței trece pe celelalte tije"><input type="checkbox" bind:checked={ns.spec.plastic} /> Redistribuire plastică între tije</label>
          {#if ns.spec.plastic}
            <label><span>Lunecarea ultimă δ<sub>u</sub> [mm]</span><input type="number" min="1" step="1" bind:value={ns.spec.slip_limit} /></label>
          {/if}
        </div>
      </fieldset>

      <fieldset id="nd-s2" class="sec">
        <legend>Placa metalică</legend>
        <label class="inline"><input type="checkbox" checked={!!ns.spec.plate} onchange={(e) => setPlate(e.currentTarget.checked)} /> Nodul are placă de oțel</label>
        {#if ns.spec.plate}
          <PlateSetup spec={ns.spec} {report} {utils} />
          <div class="grid">
            {#if !perforated}
            <label><span>Grosimea unei plăci [mm]</span><input type="number" min="1" step="1" bind:value={ns.spec.plate.t} /></label>
            <label><span>Oțel</span>
              <select value={steelLabel} onchange={(e) => setSteel(e.currentTarget.value)}>
                {#each PLATE_STEELS as s}<option value={s.label}>{s.label}</option>{/each}
                {#if !steelLabel}<option value="">fy {ns.spec.plate.f_y} / fu {ns.spec.plate.f_u}</option>{/if}
              </select>
            </label>
            {#if !ns.spec.plate.outline.length}
              <label><span>Margine contur automat [mm] (0 = 2·d<sub>0</sub>)</span><input type="number" min="0" step="5" bind:value={ns.spec.plate.margin} /></label>
            {/if}
            {/if}
            <label class="inline" title="Placa se împarte în triunghiuri (stare plană de tensiune); forțele pe tije țin cont de deformarea plăcii și se verifică tensiunea von Mises. Debifat = placă rigidă."><input type="checkbox" checked={!!ns.spec.plate.fe} onchange={(e) => (ns!.spec.plate!.fe = e.currentTarget.checked)} /> Placa în elemente finite</label>
            {#if ns.spec.plate.fe}
              <label><span>Latura ochiului rețelei [mm] (0 = automat)</span><input type="number" min="0" step="1" value={ns.spec.plate.mesh ?? 0} onchange={(e) => (ns!.spec.plate!.mesh = Math.max(0, +e.currentTarget.value || 0))} /></label>
            {/if}
          </div>
          {#if !perforated}
          <label><span>Conturul plăcii: colțurile x y [mm], câte unul pe rând (gol = contur automat în jurul găurilor)</span>
            <textarea rows="5" class="mono" value={outlineText} onchange={(e) => applyOutline(e.currentTarget.value)}></textarea>
          </label>
          <div class="side-actions">
            <button class="small" onclick={copyAutoOutline} disabled={!report?.outline.length}>Pornește de la conturul automat</button>
            {#if ns.spec.plate.outline.length}<button class="small ghost" onclick={() => (ns!.spec.plate!.outline = [])}>Revino la contur automat</button>{/if}
          </div>
          {/if}
        {/if}
      </fieldset>

      {#each ns.spec.members as m, i}
        <fieldset>
          <legend>{m.name}{i === ns.spec.bearing ? " · reazem" : ""}</legend>
          <div class="grid">
            <label><span>Nume</span><input bind:value={m.name} /></label>
            <label><span>Material</span><select bind:value={m.material}>{#each materials as mt}<option value={mt.id}>{mt.name}</option>{/each}</select></label>
            <label><span>Grosime b{(m.pieces ?? 1) > 1 ? ", o piesă" : ""} [mm]</span><input type="number" min="1" bind:value={m.b} /></label>
            <label title="Piese distanțate, cu gol între ele"><span>Piese</span><input type="number" min="1" max="4" step="1" value={m.pieces ?? 1} onchange={(e) => setPieces(m, Number(e.currentTarget.value))} /></label>
            {#if (m.pieces ?? 1) > 1}
              <label><span>Golul dintre piese [mm]</span><input type="number" min="1" step="5" bind:value={m.gap} /></label>
            {/if}
            <label><span>Înălțime h [mm]</span><input type="number" min="1" bind:value={m.h} /></label>
            <label><span>Unghiul axei [°]</span><input type="number" step="1" bind:value={m.angle_deg} /></label>
            <label class="inline" title="Piesa trece prin nod (talpă continuă)"><input type="checkbox" bind:checked={m.continuous} /> Continuă prin nod</label>
            {#if !m.continuous}
              <label title="Tăiat la față = piesa stă pe fața celeilalte, fără spațiu între ele. Chertat = intră în ea cu un prag, care duce compresiunea."><span>Capătul piesei</span>
                <select value={endValue(m)} onchange={(e) => setEnd(i, e.currentTarget.value)}>
                  <option value="square">tăiat drept, la distanța dată</option>
                  <option value="flush" disabled={!m.fit && seatTarget(ns.spec, i) < 0}>tăiat la fața altei piese</option>
                  <option value="front" disabled={!m.fit && seatTarget(ns.spec, i) < 0}>chertat, prag frontal</option>
                  <option value="heel" disabled={!m.fit && seatTarget(ns.spec, i) < 0}>chertat, prag la călcâi</option>
                </select>
              </label>
              {#if m.fit}
                <label><span>Stă pe</span>
                  <select bind:value={m.fit.on}>{#each ns.spec.members as o, k}{#if k !== i}<option value={k}>{o.name}</option>{/if}{/each}</select>
                </label>
                {#if m.fit.t_v > 0}
                  <label title="Cel mult h/4 din piesa care primește până la 50°, h/6 de la 60°"><span>Adâncimea pragului t<sub>v</sub> [mm]</span><input type="number" min="5" step="5" bind:value={m.fit.t_v} /></label>
                  <label title="De la prag până la capătul piesei care primește. 0 = din geometrie; în calcul intră cel mult 8·tv."><span>Lemnul din fața pragului l<sub>v</sub> [mm] (0 = automat)</span><input type="number" min="0" step="10" bind:value={m.fit.l_v} /></label>
                {/if}
                <label class="inline" title={m.fit.t_v > 0 ? "Compresiunea din piesă trece prin prag; tijele duc forța tăietoare, momentul și întinderea. Debifat = tijele duc tot." : "Apăsarea perpendiculară pe față trece prin contact; tijele duc forța din lungul feței, momentul și întinderea. Debifat = tijele duc tot."}><input type="checkbox" bind:checked={m.fit.contact} /> Apăsarea trece prin contact</label>
              {:else}
                <label><span>Capătul piesei, de la nod [mm]</span><input type="number" step="5" bind:value={m.end} /></label>
              {/if}
            {/if}
            <label class="inline"><input type="checkbox" checked={!!m.group} onchange={(e) => toggleGroup(i, e.currentTarget.checked)} /> Are tije</label>
          </div>
          {#if m.group}
            <div class="grid">
              <label><span>Tijele se prind de</span>
                <select value={linkValue(m.group.link)} onchange={(e) => setLink(i, e.currentTarget.value)}>
                  {#if ns.spec.plate}<option value="plate">placa de oțel</option>{/if}
                  {#each ns.spec.members as o, k}
                    {#if k !== i}
                      <option value="{k}:s">{o.name} · o tăietură</option>
                      <option value="{k}:d">{o.name} · două tăieri (piesa aceasta dublă, pe laterale)</option>
                      <option value="{k}:dc">{o.name} · două tăieri (piesa aceasta la mijloc)</option>
                    {/if}
                  {/each}
                </select>
              </label>
              {#if !(perforated && m.group.link.kind === "plate")}
              <label><span>Rânduri (⊥ fibre)</span><input type="number" min="1" max="20" bind:value={m.group.rows} /></label>
              <label><span>Tije pe rând</span><input type="number" min="1" max="40" bind:value={m.group.per_row} /></label>
              <label><span>a<sub>1</sub> [mm]</span><input type="number" min="0" bind:value={m.group.a1} /></label>
              <label><span>a<sub>2</sub> [mm]</span><input type="number" min="0" bind:value={m.group.a2} /></label>
              <label><span>{m.continuous ? "Centrul grupului pe axă, de la nod [mm]" : "a3: capăt → prima tijă [mm]"}</span><input type="number" step="5" bind:value={m.group.a3} /></label>
              <label><span>Excentricitate ⊥ axă [mm]</span><input type="number" step="5" bind:value={m.group.offset} /></label>
              {/if}
            </div>
            <details>
              <summary class="small">Tija: {FASTENER_KINDS.find((k) => k.id === m.group!.fastener.kind)?.label ?? m.group.fastener.kind} Ø{m.group.fastener.d}</summary>
              <FastenerForm bind:fastener={m.group.fastener} kinds={m.group.link.kind === "plate" ? plateKinds : null} />
            </details>
          {/if}
          {#if ns.spec.members.length > 1}<button class="small ghost" onclick={() => removeMember(i)}>Șterge piesa</button>{/if}
        </fieldset>
      {/each}
      <button class="dashed" onclick={addMember}>+ Piesă</button>

      <fieldset id="nd-s3" class="sec">
        <legend>Eforturi pe piese, în nod</legend>
        <div role="group" aria-label="Mod eforturi" class="segmented">
          <button class:active={js.mode === "actions"} aria-pressed={js.mode === "actions"} onclick={() => (js.mode = "actions")}>Caracteristice pe acțiuni (CR 0)</button>
          <button class:active={js.mode === "direct"} aria-pressed={js.mode === "direct"} onclick={() => (js.mode = "direct")}>Valori de calcul directe</button>
        </div>
        {#if js.mode === "actions"}
          {#if ns.actions}<Hint>Acțiunile și eforturile vin din modelul din care a fost creat nodul (cu zăpada și vântul generate acolo). <button class="small ghost" onclick={() => { ns!.actions = undefined; ns!.forces = []; }}>Folosește acțiunile proiectului</button></Hint>{/if}
          {#each actionList as a, ai}
            {#if ns.forces[ai]}
              <h4>{a.name}</h4>
              <table class="input">
                <thead><tr><th>Piesa</th><th>N [kN]</th><th>V [kN]</th><th>M [kNm]</th></tr></thead>
                <tbody>
                  {#each ns.spec.members as m, i}
                    {#if ns.forces[ai][i]}
                      <tr>
                        <td>{m.name}{i === ns.spec.bearing ? " (reazem, rezultă)" : ""}</td>
                        <td><input type="number" step="0.1" disabled={i === ns.spec.bearing} aria-label="N {m.name}" bind:value={ns.forces[ai][i].n} /></td>
                        <td><input type="number" step="0.1" disabled={i === ns.spec.bearing} aria-label="V {m.name}" bind:value={ns.forces[ai][i].v} /></td>
                        <td><input type="number" step="0.01" disabled={i === ns.spec.bearing} aria-label="M {m.name}" bind:value={ns.forces[ai][i].m} /></td>
                      </tr>
                    {/if}
                  {/each}
                </tbody>
              </table>
            {/if}
          {/each}
        {:else}
          {#each ns.direct as c, ci}
            <div class="grid">
              <label><span>Ipoteza</span><input bind:value={c.name} /></label>
              <label><span>Durata</span><select bind:value={c.duration}>{#each DURATIONS as d}<option value={d.id}>{d.label}</option>{/each}</select></label>
              <button class="small ghost" aria-label="Șterge ipoteza" onclick={() => ns!.direct.splice(ci, 1)}>✕</button>
            </div>
            <table class="input">
              <thead><tr><th>Piesa</th><th>N<sub>d</sub> [kN]</th><th>V<sub>d</sub> [kN]</th><th>M<sub>d</sub> [kNm]</th></tr></thead>
              <tbody>
                {#each ns.spec.members as m, i}
                  {#if c.forces[i]}
                    <tr>
                      <td>{m.name}{i === ns.spec.bearing ? " (reazem, rezultă)" : ""}</td>
                      <td><input type="number" step="0.1" disabled={i === ns.spec.bearing} aria-label="N {m.name}" bind:value={c.forces[i].n} /></td>
                      <td><input type="number" step="0.1" disabled={i === ns.spec.bearing} aria-label="V {m.name}" bind:value={c.forces[i].v} /></td>
                      <td><input type="number" step="0.01" disabled={i === ns.spec.bearing} aria-label="M {m.name}" bind:value={c.forces[i].m} /></td>
                    </tr>
                  {/if}
                {/each}
              </tbody>
            </table>
          {/each}
          <button class="dashed" onclick={() => ns!.direct.push({ name: `Ipoteza ${ns!.direct.length + 1}`, duration: "short_term", forces: ns!.spec.members.map(() => zeroForces()) })}>+ Ipoteză</button>
        {/if}
        <Hint>Eforturile sunt forțele cu care restul structurii acționează asupra piesei, raportate la originea nodului: N &gt; 0 întindere (trage piesa dinspre nod), V perpendicular pe axă (spre stânga direcției piesei), M trigonometric. Piesa-reazem preia ce rămâne neechilibrat.</Hint>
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
  .from3d { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; margin: -4px 0 8px; }
</style>
