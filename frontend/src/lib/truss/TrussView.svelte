<script lang="ts">
  import Hint from "../ui/Hint.svelte";
  import { expandable } from "../ui/expandable";
  // Ferme de acoperiș și grinzi cu zăbrele: date, schemă cu eforturi, verificările fiecărei bare.
  import { analyzeTruss } from "../api";
  import NodeFromModel from "../nodes/NodeFromModel.svelte";
  import ChecksPanel from "../element/ChecksPanel.svelte";
  import DataLayout from "../ui/DataLayout.svelte";
  import DataSection from "../ui/DataSection.svelte";
  import MembersTable, { type MemberRow } from "../element/MembersTable.svelte";
  import Crumb from "../ui/Crumb.svelte";
  import LoadsTable from "../element/LoadsTable.svelte";
  import { defaultTrussJoints, defaultTrussType, store, seismicSite, select as openView } from "../project.svelte";
  import { invoke } from "../invoke";
  import { trussStructure } from "../building/buildingStructure";
  import { setSource } from "../structure/structureLink";
  import TrussJointsPanel from "./TrussJointsPanel.svelte";
  import TrussDrawing from "./TrussDrawing.svelte";
  import TrussEditor from "./TrussEditor.svelte";
  import {
    DEFLECTION_CATEGORIES, PARALLEL_WEBS, ROOF_WEBS, TRUSS_ROLES, fmtNum, pct, utilClass,
    type CheckResult, type CustomTruss, type MaterialEntry, type TrussAnalysis, type TrussLayout, type TrussType,
  } from "../types";

  let { materials }: { materials: MaterialEntry[] } = $props();

  const ts = $derived(store.project.trusses[store.view.index]);
  let analysis = $state<TrussAnalysis | null>(null);
  // fermele la interax, legate între ele, ca structură 3D liberă (copie; ferma de aici rămâne)
  let freeBusy = $state(false);
  let freeError = $state("");
  async function openAsStructure() {
    freeBusy = true;
    freeError = "";
    try {
      const p = store.project;
      const lay = await invoke<TrussLayout>("truss_layout", { truss: $state.snapshot(ts.truss.truss) });
      const { st } = trussStructure(ts, lay, $state.snapshot(p.actions), null);
      setSource(p, st, "truss", ts.id, false);
      (p.structures ??= []).push(st);
      openView("structure", p.structures.length - 1);
    } catch (e) {
      freeError = String(e);
    } finally {
      freeBusy = false;
    }
  }
  let error = $state("");
  let tab: "scheme" | "data" | "joints" = $state("scheme");
  let selGroup = $state<number | null>(null);
  let view: "util" | "n" | "m" = $state("util");
  let combo = $state<number | null>(null);
  let sel = $state<number | null>(null);

  let timer: ReturnType<typeof setTimeout> | undefined;
  let lastKey = "";
  $effect(() => {
    if (!ts) return;
    const key = JSON.stringify([ts.truss, store.project.actions, store.project.snow, store.project.wind, store.project.seismic]);
    if (key === lastKey) return;
    clearTimeout(timer);
    timer = setTimeout(() => recalc(key), 250);
  });
  $effect(() => {
    store.view.index;
    analysis = null;
    lastKey = "";
    sel = null;
    combo = null;
  });

  // numărul cererii: un răspuns mai vechi (mai lent) nu îl suprascrie pe cel nou
  let reqSeq = 0;
  async function recalc(key: string) {
    lastKey = key;
    const my = ++reqSeq;
    const current = ts;
    try {
      const actions = $state.snapshot(store.project.actions).map((a) => ({ ...a, exclusive_group: a.exclusive_group || null }));
      const r = await analyzeTruss($state.snapshot(current.truss), actions, $state.snapshot(store.project.snow), $state.snapshot(store.project.wind), seismicSite(store.project));
      if (my !== reqSeq) return;
      const keep = analysis && combo !== null && combo < r.combos.length && analysis.combos[combo]?.combination.name === r.combos[combo].combination.name;
      analysis = r;
      error = "";
      if (!keep) combo = r.governing;
      if (sel !== null && sel >= r.bars.length) sel = null;
      current.lastUtil = r.max_utilization;
    } catch (e) {
      if (my !== reqSeq) return;
      analysis = null;
      error = String(e);
    }
  }

  const t = $derived(ts?.truss.truss);
  const roof = $derived(t?.kind === "roof" || (t?.kind === "custom" && !!analysis && analysis.wind_cases.length + analysis.actions.filter((a) => a.name.endsWith("(ii)")).length > 0) || (t?.kind === "custom" && t.bars.some((b) => b.role === "top_chord" && Math.abs(t.nodes[b.j][1] - t.nodes[b.i][1]) > 0.05 * Math.abs(t.nodes[b.j][0] - t.nodes[b.i][0]))));
  function setKind(kind: TrussType["kind"]) {
    if (kind === "custom") {
      toCustom();
      return;
    }
    ts.truss.truss = defaultTrussType(kind);
    if (kind === "parallel") ts.truss.auto_wind = false;
  }
  /** Ferma desenată pornește de la geometria calculată a tipului ales (șablon). */
  function toCustom() {
    const l = analysis?.layout;
    const c: CustomTruss = l
      ? {
          nodes: l.nodes.map((n) => [Math.round(n[0] * 1000) / 1000, Math.round(n[1] * 1000) / 1000] as [number, number]),
          bars: l.bars.map((b) => ({ i: b.i, j: b.j, role: b.role, hinge_i: b.hinge_i ?? null, hinge_j: b.hinge_j ?? null })),
          supports: l.supports.map((x) => ({ ...x })),
        }
      : {
          nodes: [[0, 0], [8, 0], [4, 2.3]],
          bars: [{ i: 0, j: 2, role: "top_chord" }, { i: 2, j: 1, role: "top_chord" }, { i: 0, j: 1, role: "bottom_chord" }],
          supports: [{ node: 0, kind: "pinned" }, { node: 1, kind: "roller" }],
        };
    ts.truss.truss = { kind: "custom", ...c };
  }
  const hasCollar = $derived(t?.kind === "roof" ? t.web === "attic" : t?.kind === "custom" ? t.bars.some((b) => b.role === "collar") : false);
  const spanOf = $derived.by(() => {
    if (t?.kind !== "custom") return t?.span ?? 0;
    const xs = t.supports.map((s) => t.nodes[s.node]?.[0] ?? 0);
    return xs.length ? Math.max(...xs) - Math.min(...xs) : 0;
  });
  const roleLabel = (r: string) => TRUSS_ROLES.find((x) => x.id === r)?.label ?? r;
  const panelsNeeded = $derived(t && (t.kind === "parallel" || (t.kind === "roof" && (t.web === "howe" || t.web === "pratt"))));

  const bar = $derived(analysis && sel !== null ? analysis.bars[sel] : null);
  const failing = $derived(analysis ? analysis.bars.map((b, i) => ({ b, i })).filter(({ b }) => b.max_utilization > 1 + 1e-9) : []);
  const failingNodes = $derived(analysis?.joints?.filter((g) => !g.ok || g.utilization > 1 + 1e-9) ?? []);
  const worst = $derived(analysis ? analysis.bars.reduce((w, b, i) => (b.max_utilization > analysis!.bars[w].max_utilization ? i : w), 0) : 0);
  // Pe fiecare rol, bara cea mai solicitată
  const byRole = $derived(
    analysis
      ? TRUSS_ROLES.map((r) => {
          const list = analysis!.bars.map((b, i) => ({ b, i })).filter(({ b }) => b.role === r.id);
          return list.length ? { role: r, ...list.reduce((w, x) => (x.b.max_utilization > w.b.max_utilization ? x : w)) } : null;
        }).filter((x) => x !== null)
      : [],
  );
  // piesele fermei pe roluri, cu utilizarea barei celei mai solicitate din fiecare rol
  const roleUtil = (role: string) => byRole.find((r) => r.role.id === role)?.b.max_utilization ?? null;
  const memberRows = $derived.by((): MemberRow[] => {
    const m = ts.truss.members;
    const rows: MemberRow[] = [
      { key: "top_chord", label: "Talpă superioară", member: m.top_chord, util: roleUtil("top_chord"), stability: false },
      { key: "bottom_chord", label: "Talpă inferioară", member: m.bottom_chord, util: roleUtil("bottom_chord"), stability: false },
      { key: "diagonal", label: "Diagonale", member: m.diagonal, util: roleUtil("diagonal"), stability: false },
      { key: "vertical", label: "Montanți", member: m.vertical, util: roleUtil("vertical"), stability: false },
    ];
    if (hasCollar) rows.push({ key: "collar", label: "Clește / grindă de tavan", member: m.collar, util: roleUtil("collar"), stability: false });
    return rows;
  });

  $effect(() => {
    if (ts && !ts.truss.joints) ts.truss.joints = defaultTrussJoints();
  });
  const groups = $derived.by<{ title: string; checks: CheckResult[] }[]>(() => {
    if (!analysis) return [];
    if (tab === "joints") {
      const jg = analysis.joints ?? [];
      const g = selGroup !== null ? jg[selGroup] : jg.reduce<(typeof jg)[number] | null>((w, x) => (!w || x.utilization > w.utilization ? x : w), null);
      if (!g) return [];
      const gc = g.report.governing !== null ? g.report.cases[g.report.governing] : null;
      return [
        { title: `${g.label} · alcătuire`, checks: g.report.geometry },
        { title: gc ? `${g.label} · SLU · ${gc.name}` : g.label, checks: gc?.checks ?? [] },
        { title: "SLS · săgeata fermei (cu lunecarea în noduri)", checks: analysis.sls.checks.map((c) => ({ ...c, title: c.title.replace(/ \(predominantă: .*\)/, "") })) },
      ];
    }
    const b = bar ?? analysis.bars[worst];
    const out = [
      {
        title: `${b.name} (${roleLabel(b.role).toLowerCase()}) · SLU · ${analysis.combos[b.combo].combination.name} · N = ${fmtNum(b.n)} kN, M = ${fmtNum(b.m)} kNm la x = ${fmtNum(b.x)} m`,
        checks: b.report.checks,
      },
    ];
    out.push({ title: "SLS · săgeata fermei", checks: analysis.sls.checks.map((c) => ({ ...c, title: c.title.replace(/ \(predominantă: .*\)/, "") })) });
    return out;
  });
  // tabelul barelor: pe roluri, apoi după număr
  const order = $derived(
    analysis
      ? analysis.bars
          .map((b, i) => ({ b, i }))
          .sort((a, c) => TRUSS_ROLES.findIndex((r) => r.id === a.b.role) - TRUSS_ROLES.findIndex((r) => r.id === c.b.role) || Number(a.b.name.replace(/\D/g, "")) - Number(c.b.name.replace(/\D/g, "")))
      : [],
  );
  const reactionText = (s: number) => {
    if (!analysis) return "";
    const r = analysis.supports[s];
    const down = r.down > 0 ? `apăsare max ${fmtNum(r.down)} kN (${r.down_combo})` : "fără apăsare";
    return `${down}${r.up < 0 ? ` · ridicare ${fmtNum(-r.up)} kN (${r.up_combo})` : ""}${r.horizontal > 0.01 ? ` · H ${fmtNum(r.horizontal)} kN` : ""}`;
  };
</script>

{#if ts && t}
  <main class="center">
    <Crumb />
    <div class="title-row">
      <h1>{ts.truss.name}</h1>
      <span class="muted">
        {t.kind === "custom" ? "fermă desenată" : roof ? "fermă de acoperiș" : "grindă cu zăbrele"} · L = {fmtNum(spanOf)} m ·
        {t.kind === "roof" ? `α = ${t.slope_deg}° · ` : t.kind === "parallel" ? `h = ${fmtNum(t.height)} m · ` : ""}la {fmtNum(ts.truss.spacing)} m
      </span>
      <button class="outline small" disabled={freeBusy} title="Cinci ferme la interaxul lor, legate cu pane / șipci și contravântuiri în traveile de capăt, ca structură 3D liberă calculată cu element finit. Rămâne legată de fermă: se reface singură când o modifici, iar dacă ai editat-o în 3D te întreabă." onclick={openAsStructure}>Deschide ca structură 3D</button>
      {#if freeError}<span class="bad small">{freeError}</span>{/if}
    </div>
    <div role="tablist" class="tabs">
      <button role="tab" aria-selected={tab === "scheme"} class:active={tab === "scheme"} onclick={() => (tab = "scheme")}>Rezultate</button>
      <button role="tab" aria-selected={tab === "data"} class:active={tab === "data"} onclick={() => (tab = "data")}>Date</button>
      <button role="tab" aria-selected={tab === "joints"} class:active={tab === "joints"} onclick={() => (tab = "joints")}>Noduri ({analysis?.joints?.length ?? 0})</button>
    </div>
    {#if error}<p class="bad">{error}</p>{/if}

    {#if tab === "joints"}
      {#if ts.truss.joints}
        <TrussJointsPanel bind:joints={ts.truss.joints} groups={analysis?.joints ?? []} bind:selected={selGroup} />
      {/if}
      <NodeFromModel source={() => ({ kind: "truss", input: { ...$state.snapshot(ts.truss), actions: $state.snapshot(store.project.actions).map((a) => ({ ...a, exclusive_group: a.exclusive_group || null })), snow: $state.snapshot(store.project.snow), wind: $state.snapshot(store.project.wind), seismic: seismicSite(store.project) } })} />
    {:else if tab === "scheme"}
      {#if !analysis}
        <p class="muted">Se calculează…</p>
      {:else}
        <div class="combo-pick">
          <div role="group" aria-label="Ce se afișează" class="segmented">
            <button class:active={view === "util"} aria-pressed={view === "util"} onclick={() => (view = "util")}>Utilizare</button>
            <button class:active={view === "n"} aria-pressed={view === "n"} onclick={() => (view = "n")}>N [kN]</button>
            <button class:active={view === "m"} aria-pressed={view === "m"} onclick={() => (view = "m")}>M [kNm]</button>
          </div>
          <label><span>Combinația</span>
            <select value={combo ?? -1} onchange={(e) => { const v = Number(e.currentTarget.value); combo = v < 0 ? null : v; }}>
              {#if view === "util"}<option value={-1}>înfășurătoarea tuturor combinațiilor</option>{/if}
              {#each analysis.combos as c, i}<option value={i}>{c.combination.name}{i === analysis.governing ? " ★ determinantă" : ""}</option>{/each}
            </select>
          </label>
        </div>
        <figure class="panel" use:expandable>
          <figcaption class="muted small">
            {#if view === "n"}Albastru = întindere, roșu = compresiune (grosimea ∝ |N|).{:else if view === "m"}Momentul pe tălpi, pe fibra întinsă.{:else}Culoarea = utilizarea maximă (verde &lt; 90%, galben 90–100%, roșu &gt; 100%).{/if}
            Click pe o bară pentru verificări. Greutate proprie fermă {fmtNum(analysis.self_weight)} kN.
            {#if analysis.seismic}Seism: c = {fmtNum(analysis.seismic.coefficient, 3)}, forță orizontală pe talpa superioară ±{fmtNum(analysis.seismic.q, 3)} kN/m (AE+ / AE−).{/if}
          </figcaption>
          <TrussDrawing layout={analysis.layout} {analysis} combo={view === "util" ? combo : (combo ?? analysis.governing)} {view} selected={sel} onselect={(b) => (sel = b)} />
        </figure>
        <div class="reactions mono small">
          {#each analysis.supports as _, k}
            <span>{analysis.supports.length === 2 ? (k === 0 ? "Reazem stânga" : "Reazem dreapta") : `R${k + 1} (x = ${fmtNum(analysis.layout.nodes[analysis.layout.supports[k].node][0])} m, ${analysis.layout.supports[k].kind === "pinned" ? "fix" : "simplu"})`}: {reactionText(k)}</span>
          {/each}
        </div>
        {#if failing.length}
          <p class="bad">Nu trec: {#each failing as f, k}{k ? ", " : ""}<button class="link" onclick={() => (sel = f.i)}>{f.b.name} ({pct(f.b.max_utilization)})</button>{/each}</p>
        {:else if failingNodes.length}
          <p class="bad">Barele trec, dar {failingNodes.length} {failingNodes.length === 1 ? "grup de tije din noduri nu trece" : "grupuri de tije din noduri nu trec"}: <button class="link" onclick={() => (tab = "joints")}>vezi „Noduri”</button>.</p>
        {:else if analysis.sls.max_utilization > 1}
          <p class="bad">Barele trec, dar săgeata depășește limita ({pct(analysis.sls.max_utilization)}).</p>
        {:else}
          <p class="ok small">Toate barele și săgeata trec.</p>
        {/if}
        <p class="small">
          {#each byRole as r, k}{k ? " · " : ""}<button class="link" onclick={() => (sel = r.i)}>{r.role.label}: {r.b.name}</button> <span class="mono {utilClass(r.b.max_utilization)}">{pct(r.b.max_utilization)}</span>{/each}
          · <span>săgeată <span class="mono {utilClass(analysis.sls.max_utilization)}">{pct(analysis.sls.max_utilization)}</span></span>
        </p>

        <table class="input truss-bars mono small">
          <thead><tr><th>Bară</th><th>Rol</th><th>L [m]</th><th>N<sub>t,d</sub> max [kN]</th><th>N<sub>c,d</sub> max [kN]</th><th>|M<sub>d</sub>| max [kNm]</th><th>L<sub>f,y</sub> / L<sub>f,z</sub> [m]</th><th>Utilizare</th><th>Combinația</th></tr></thead>
          <tbody>
            {#each order as { b, i }}
              <tr class:active={sel === i}>
                <td><button class="link" onclick={() => (sel = i)}>{b.name}</button></td>
                <td class="muted">{roleLabel(b.role)}</td>
                <td>{fmtNum(b.length)}</td>
                <td>{b.n_max > 0.005 ? fmtNum(b.n_max) : "–"}</td>
                <td>{b.n_min < -0.005 ? fmtNum(-b.n_min) : "–"}</td>
                <td>{b.m_max > 0.005 ? fmtNum(b.m_max) : "–"}</td>
                <td>{fmtNum(b.stability.l_ef_y ?? 0)} / {fmtNum(b.stability.l_ef_z ?? 0)}</td>
                <td class={utilClass(b.max_utilization)}>{pct(b.max_utilization)}</td>
                <td class="muted">{analysis.combos[b.combo]?.combination.name}</td>
              </tr>
            {/each}
          </tbody>
        </table>
        {#if bar}
          <Hint>{bar.name}, eforturi axiale caracteristice pe acțiuni (la mijlocul barei, + întindere):
            {#each bar.n_per_action as n, a}{a ? " · " : ""}{analysis.actions[a]?.name}: {fmtNum(n)} kN{/each}
          </Hint>
        {/if}
        {#if analysis.wind_cases.length}
          <Hint>Vânt: {analysis.wind_cases.length} poziții pe acoperiș (θ = 0° / 90°, presiune, suctiune și presiune + suctiune pe apele opuse), ca ipoteze exclusive; vântul bate din stânga.{analysis.wind_cases.some((c) => c.eave || c.eave_right) ? " Pe sub streșini intră presiunea peretelui de lângă ele (CR 1-1-4, 4.2.1(4))." : ""} Zăpada: cazul (i) pe ambele ape și cazul (ii) cu 0,5·μ pe apa din stânga.</Hint>
        {/if}
        <Hint>Model: {ts.truss.continuous_chords ? "tălpi continue în noduri, zăbrele articulate" : "toate nodurile articulate"}{roof ? ", talpa inferioară articulată la reazeme, articulație la coamă" : ""}. {ts.truss.joints?.enabled && ts.truss.joints.slip ? "Săgeata include lunecarea în noduri (Kser, vezi „Noduri”)." : "Săgeata nu include lunecarea în noduri."}</Hint>
      {/if}
    {:else}
      <DataLayout sections={[{ id: "truss-geo", label: "Tip și geometrie" }, { id: "truss-members", label: "Piese", count: memberRows.length }, { id: "truss-loads", label: "Încărcări" }, { id: "truss-opt", label: "Stabilitate și săgeată" }]}>
        <DataSection id="truss-geo" n={1} title="Tip și geometrie">
        <fieldset>
          <legend>Tip și geometrie</legend>
          <div class="grid">
            <label><span>Nume</span><input bind:value={ts.truss.name} /></label>
            <label><span>Tip</span>
              <select value={t.kind} onchange={(e) => setKind(e.currentTarget.value as TrussType["kind"])}>
                <option value="roof">Fermă de acoperiș (în două ape)</option>
                <option value="parallel">Grindă cu zăbrele cu tălpi paralele</option>
                <option value="custom">Desenată de mine (noduri și bare)</option>
              </select>
            </label>
            {#if t.kind === "roof"}
              <label><span>Zăbrele</span><select bind:value={t.web}>{#each ROOF_WEBS as w}<option value={w.id}>{w.label}</option>{/each}</select></label>
            {:else if t.kind === "parallel"}
              <label><span>Zăbrele</span><select bind:value={t.web}>{#each PARALLEL_WEBS as w}<option value={w.id}>{w.label}</option>{/each}</select></label>
            {/if}
            {#if t.kind !== "custom"}<label><span>Deschidere între reazeme [m]</span><input type="number" step="0.1" min="1" bind:value={t.span} /></label>{/if}
            {#if t.kind === "roof"}
              <label><span>Pantă [°]</span><input type="number" step="1" min="5" max="75" bind:value={t.slope_deg} /></label>
              <label><span>Streașină (pe orizontală) [m]</span><input type="number" step="0.1" min="0" bind:value={t.overhang} /></label>
              {#if t.web === "scissor"}
                <label><span>Panta tălpilor inferioare [°] (gol = tavan la jumătatea coamei)</span><input type="number" step="1" min="2" bind:value={t.bottom_slope_deg} /></label>
              {/if}
              {#if t.web === "attic"}
                <label><span>Lățimea camerei între montanți [m] (gol = 0,45·L)</span><input type="number" step="0.1" min="0.5" bind:value={t.room_width} /></label>
                <label><span>Cota grinzii de tavan [m] (gol = 2,4 m)</span><input type="number" step="0.05" min="0.5" bind:value={t.room_height} /></label>
              {/if}
            {:else if t.kind === "parallel"}
              <label><span>Înălțime între axele tălpilor [m]</span><input type="number" step="0.05" min="0.2" bind:value={t.height} /></label>
            {/if}
            {#if panelsNeeded && t.kind !== "custom"}
              <label><span>Număr de panouri{t.kind === "parallel" && t.web.startsWith("warren") ? "" : " (par)"}</span><input type="number" step={t.kind === "parallel" && t.web.startsWith("warren") ? 1 : 2} min={t.kind === "roof" ? 4 : 2} max="40" bind:value={t.panels} /></label>
            {/if}
            <label><span>Distanța dintre ferme [m]</span><input type="number" step="0.1" min="0.3" bind:value={ts.truss.spacing} /></label>
          </div>
          {#if t.kind === "roof" && t.web === "scissor"}
            <Hint>La ferma foarfecă reazemul din dreapta se deplasează și pe orizontală când ferma se încarcă. Lasă-l liber în detaliu (aripioare cu găuri ovale) sau verifică peretele la împingere. Tavanul stă pe jumătățile de jos ale tălpilor inferioare.</Hint>
          {/if}
          {#if t.kind !== "custom"}
            <button class="secondary" onclick={toCustom} disabled={!analysis}>Desenează / modifică pornind de la acest tip</button>
          {/if}
          <label class="inline" title="Tălpile trec continuu peste noduri (cazul obișnuit: tălpi dintr-o bucată, plăci multi-cui sau eclise); zăbrelele sunt articulate. Nebifat: toate nodurile articulate, tălpile lucrează ca grinzi simple între noduri (acoperitor pentru moment).">
            <input type="checkbox" bind:checked={ts.truss.continuous_chords} /> Tălpi continue în noduri (zăbrelele articulate)
          </label>
          {#if t.kind === "custom"}
            {#if error}<p class="bad">{error}</p>{/if}
            <TrussEditor bind:truss={ts.truss.truss} />
          {/if}
        </fieldset>
        </DataSection>

        <DataSection id="truss-members" n={2} title="Piese">
          <MembersTable rows={memberRows} {materials} />
          <Hint>Fiecare rol (tălpi, diagonale, montanți) are aceeași secțiune pe toată ferma; utilizarea e a barei celei mai solicitate. Lungimile de flambaj vin din noduri și din legăturile laterale (secțiunea 4).</Hint>
        </DataSection>

        <DataSection id="truss-loads" n={3} title="Încărcări">
        <fieldset>
          <legend>Încărcări</legend>
          <div class="grid">
            <label><span>{roof ? "Învelitoare + astereală / șipci [kN/m², pe pantă]" : "Încărcare permanentă pe talpa superioară [kN/m²]"}</span><input type="number" step="0.05" min="0" bind:value={ts.truss.roof_dead_load} /></label>
            <label><span>{hasCollar ? "Tavan / izolație pe clește (grinda de tavan) [kN/m²]" : "Tavan / izolație pe talpa inferioară [kN/m²]"}</span><input type="number" step="0.05" min="0" bind:value={ts.truss.ceiling_dead_load} /></label>
            <label class="inline"><input type="checkbox" bind:checked={ts.truss.auto_snow} /> Zăpadă din proiect (CR 1-1-3)</label>
            {#if roof}<label class="inline"><input type="checkbox" bind:checked={ts.truss.auto_wind} /> Vânt din proiect (CR 1-1-4), toate pozițiile</label>{/if}
          </div>
          <Hint>
            Greutatea proprie a barelor se adaugă automat. {roof ? "Zăpada: cazul (i) μ1 pe ambele ape și cazul (ii) 0,5·μ1 pe apa din stânga; vântul pe zone și fâșii (dimensiunile clădirii din „Date proiect”), θ = 0° și 90°." : "Zăpada: μ1 pentru acoperiș plan (α = 0°). Vântul pe acoperiș plan nu e încă automat: adaugă-l mai jos pe acțiunea de vânt (suctiune = valoare negativă, perpendicular)."}
          </Hint>
          <h4>Încărcări suplimentare pe talpa superioară (x pe orizontală de la reazemul din stânga; streașina din stânga are x negativ)</h4>
          <LoadsTable bind:loads={ts.truss.top_loads} actions={store.project.actions} length={spanOf} />
          <h4>Încărcări suplimentare pe talpa inferioară (x de la reazemul din stânga){hasCollar ? ", de exemplu planșeul mansardei" : ""}</h4>
          <LoadsTable bind:loads={ts.truss.bottom_loads} actions={store.project.actions} length={spanOf} />
        </fieldset>
        </DataSection>

        <DataSection id="truss-opt" n={4} title="Stabilitate și săgeată">
        <fieldset>
          <legend>Stabilitate și săgeată</legend>
          <div class="grid">
            <label><span>Legături laterale talpa superioară [m] (gol = în noduri)</span><input type="number" step="0.05" min="0.1" bind:value={ts.truss.top_lateral} /></label>
            <label><span>Legături laterale talpa inferioară [m] (gol = în noduri)</span><input type="number" step="0.05" min="0.1" bind:value={ts.truss.bottom_lateral} /></label>
            <label><span>Săgeata (NB Tabel 7.3)</span>
              <select bind:value={ts.truss.sls_category}>{#each DEFLECTION_CATEGORIES as c}<option value={c.id}>{c.label}</option>{/each}</select>
            </label>
          </div>
          <Hint>Flambaj în planul fermei: lungimea barei (între noduri). Din plan: distanța dintre legăturile laterale (pane, șipci prinse de contravântuiri, tavan); aceeași distanță se ia și pentru deversarea tălpilor. Zăbrelele: lungimea barei pe ambele direcții.</Hint>
        </fieldset>

        </DataSection>
      </DataLayout>
    {/if}
  </main>

  <ChecksPanel {groups} />
{/if}

<style>
  .truss-bars tr.active td { background: #eef4fb; }
  .reactions { display: flex; gap: 18px; flex-wrap: wrap; margin: 6px 0; }
</style>
