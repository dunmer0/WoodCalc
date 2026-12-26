<script lang="ts">
  // Fila „Rezultate” a unei structuri 3D: modelul colorat după utilizare sau cu diagrame / deformată,
  // diagramele barei alese, îmbinările, barele după utilizare, reacțiunile cu legătura lor la pereți,
  // plăcile care contravântuiesc și suprafețele de încărcare.
  import type { Snippet } from "svelte";
  import Diagram from "../element/Diagram.svelte";
  import NodeJoint3D from "../nodes/NodeJoint3D.svelte";
  import { store } from "../project.svelte";
  import { fmtNum, pct, utilClass } from "../types";
  import { downloadCsv } from "../wall/wallBase";
  import WallPieces from "../wall/WallPieces.svelte";
  import Frame3D from "./Frame3D.svelte";
  import type { Display, Pick } from "./frame3d/types";
  import type { ShellItem, ShellMode } from "./shellMesh";
  import StructureJoints from "./StructureJoints.svelte";
  import { DECK_KINDS, deckState, hasShell, wallAnalysisOf, wallLen, wallState, WALL_KINDS, type ShellCalc } from "./structureShell";
  import { applyWallLinks, barName, reactionsCsv, RESULT_SETS, resultNames, resultsCsv, round, shownDisplacement, shownReaction, shownStations, type BarCheck, type ResultSet, type Shown, type Structure3dAnalysis, type StructureSpec, type StructureState } from "./structure3d";

  let {
    st, spec, analysis, factors, shown, shell, shellMode, shellCalc, shownBar, openWall, openPiece, selNodes, selWalls, selDecks, barsAt,
    selection = $bindable(), display = $bindable(), combo = $bindable(), resultSet = $bindable(), showValues = $bindable(),
    wallMode, pick, openPick, openShell, pickPiece, openSaf,
  }: {
    st: StructureState;
    spec: StructureSpec;
    analysis: Structure3dAnalysis | null;
    /** Factorii combinației afișate, pe acțiuni */
    factors: number[] | null;
    shell: ShellItem[];
    shellMode: ShellMode;
    /** Calculul pereților și al panourilor din model (erorile lor) */
    shellCalc: ShellCalc | null;
    /** Bara ale cărei diagrame se arată: cea selectată sau cea mai solicitată */
    shownBar: number | null;
    /** Peretele deschis (dublu click) și piesa aleasă din el */
    openWall: ShellItem | null;
    openPiece: ShellItem["pieces"][number] | null;
    selNodes: number[];
    selWalls: number[];
    selDecks: number[];
    /** Barele care ajung în nodul n */
    barsAt: (n: number) => number[];
    selection: Pick[];
    display: Display;
    /** Ce se arată: combinația SLU, ipoteza sau combinația SLS aleasă */
    shown: Shown | null;
    /** Combinația sau ipoteza aleasă din set; null = cea determinantă a barei (la SLU) sau prima */
    combo: number | null;
    resultSet: ResultSet;
    /** Valorile pe diagrame / deformată (etichete) */
    showValues: boolean;
    /** Alegerea felului în care se văd pereții */
    wallMode: Snippet;
    pick: (x: Pick | null, additive: boolean) => void;
    openPick: (x: Pick) => void;
    /** Pagina de calcul a peretelui sau a panoului */
    openShell: (x: Pick) => void;
    pickPiece: (id: string | null) => void;
    /** Deschide exportul SAF al structurii */
    openSaf: () => void;
  } = $props();

  const p = $derived(store.project);
  const DISPLAYS: { id: Display; label: string }[] = [
    { id: "util", label: "Utilizare" }, { id: "n", label: "N" }, { id: "my", label: "My" }, { id: "mz", label: "Mz" }, { id: "vz", label: "Vz" }, { id: "deformed", label: "Deformata" },
  ];
  // utilizarea barei cuprinde și focul; în coloana SLU rămâne doar verificarea la rece
  const slu = (b: BarCheck) => (b.fire ? b.report.max_utilization : b.max_utilization);
  const anyFire = $derived(!!analysis?.bars.some((b) => b.fire));
  const failing = $derived(analysis ? analysis.bars.map((b, i) => ({ b, i })).filter(({ b }) => Math.max(b.max_utilization, b.sls_utilization) > 1 + 1e-9) : []);
  const order = $derived(analysis ? analysis.bars.map((b, i) => ({ b, i })).sort((a, c) => Math.max(c.b.max_utilization, c.b.sls_utilization) - Math.max(a.b.max_utilization, a.b.sls_utilization)) : []);
  /** Diagramele barei arătate, pe combinația ei determinantă (sau pe cea aleasă) */
  const barDiag = $derived.by(() => {
    if (!analysis || !spec || shownBar === null || !analysis.bars[shownBar]) return null;
    const b = analysis.bars[shownBar];
    // la SLU, fără o combinație aleasă, fiecare bară cu combinația ei determinantă
    const sh: Shown | null = resultSet === "uls" && combo === null && analysis.combos[b.combo] ? { set: "uls", index: b.combo, name: analysis.combos[b.combo].name, factors: analysis.combos[b.combo].factors, cases: analysis.cases } : shown;
    if (!sh) return null;
    const st = shownStations(analysis, sh, shownBar);
    const ser = (g: (s: (typeof st)[number]) => number) => [st.map((s) => ({ x: s.x, y: g(s) }))];
    return { combo: sh.name, L: b.length, n: ser((s) => s.n), vz: ser((s) => s.vz), vy: ser((s) => s.vy), my: ser((s) => s.my), mz: ser((s) => s.mz), t: ser((s) => s.t), w: ser((s) => Math.hypot(s.w[0], s.w[1])) };
  });

  const barDiags = $derived(
    barDiag
      ? [
          { t: "N", u: "kN", v: barDiag.n, c: "#b03a2e", f: "#f6dcd8", inv: false },
          { t: "My", u: "kNm", v: barDiag.my, c: "#1d5fa8", f: "#dde9f7", inv: true },
          { t: "Vz", u: "kN", v: barDiag.vz, c: "#b85c1a", f: "#fde7d6", inv: false },
          { t: "Mz", u: "kNm", v: barDiag.mz, c: "#1d5fa8", f: "#dde9f7", inv: true },
          { t: "Vy", u: "kN", v: barDiag.vy, c: "#b85c1a", f: "#fde7d6", inv: false },
          { t: "T", u: "kNm", v: barDiag.t, c: "#6b4fa0", f: "#e8e1f4", inv: false },
        ].map((d) => ({ ...d, nz: d.v[0].some((p) => Math.abs(p.y) > 0.005) }))
      : [],
  );

  /** Modelul cu rezultatele de bază ale setului arătat (la ipoteze și SLS, cu rigiditățile de serviciu) */
  const drawn = $derived(analysis && shown && shown.cases !== analysis.cases ? { ...analysis, cases: shown.cases } : analysis);
  const names = $derived(analysis ? resultNames(analysis, resultSet) : []);
  /** Deplasarea cea mai mare a unui nod în ce se arată [mm] */
  const maxMove = $derived.by(() => {
    if (!shown || !spec) return null;
    let best = { node: -1, u: [0, 0, 0], d: 0 };
    spec.nodes.forEach((_, n) => { const u = shownDisplacement(shown, n); const d = Math.hypot(u[0], u[1], u[2]); if (d > best.d) best = { node: n, u, d }; });
    return best.node < 0 ? null : best;
  });
  function setSet(s: ResultSet) { if (s !== resultSet) { resultSet = s; combo = null; } }

  function setWallLink(node: number, wall: string) {
    if (!spec) return;
    const links = (spec.wall_links ?? []).filter((l) => l.node !== node);
    if (wall) {
      const w = p.walls.find((x) => x.id === wall);
      links.push({ node, wall, x: round(Math.min(w?.wall.length ?? 0, 0.5 * (w?.wall.length ?? 0)), 2), studs: 2 });
    }
    spec.wall_links = links;
    if (analysis && st) applyWallLinks(p.walls, st.id, spec, analysis);
  }
</script>

{#if analysis?.stability}
  {@const s = analysis.stability}
  <p class="small {s.unstable.length || (s.alpha_cr ?? 99) < 1 ? 'bad' : 'muted'}">Stabilitate: α_cr = {s.alpha_cr === null ? "peste 50" : fmtNum(s.alpha_cr, 1)}{s.combo !== null && s.alpha_cr !== null ? ` în ${analysis.combos[s.combo]?.name}` : ""}. Încărcarea ar putea crește de atâtea ori până la pierderea stabilității.</p>
{/if}
<div class="combo-pick">
  <div role="group" aria-label="Ce se afișează" class="segmented">
    {#each DISPLAYS as d}<button class:active={display === d.id} aria-pressed={display === d.id} onclick={() => (display = d.id)}>{d.label}</button>{/each}
  </div>
  {#if analysis && display !== "util" && display !== "section"}<label class="inline small"><input type="checkbox" bind:checked={showValues} /> valori</label>{/if}
  {@render wallMode()}
  {#if analysis && display !== "util"}
    <div role="group" aria-label="Rezultatele arătate" class="segmented">
      {#each RESULT_SETS as r}<button class:active={resultSet === r.id} aria-pressed={resultSet === r.id} title={r.hint} disabled={r.id === "sls" && !analysis.sls_combos?.length} onclick={() => setSet(r.id)}>{r.label}</button>{/each}
    </div>
    <label><span>{resultSet === "case" ? "Ipoteza" : "Combinația"}</span>
      <select aria-label={resultSet === "case" ? "Ipoteza arătată" : "Combinația arătată"} value={combo ?? (resultSet === "uls" ? -1 : 0)} onchange={(e) => { const v = Number(e.currentTarget.value); combo = v < 0 ? null : v; }}>
        {#if resultSet === "uls"}<option value={-1}>a barei celei mai solicitate</option>{/if}
        {#each names as c, i}<option value={i}>{c}</option>{/each}
      </select>
    </label>
  {/if}
</div>
<Frame3D {spec} analysis={drawn} {display} {factors} {selection} showSurfaces={false} showNodes={true} {shell} {shellMode} {showValues} onpick={pick} ondblpick={openPick} />
{#if openWall}
  <div class="panel small nodebox">
    <div class="row"><strong>{openWall.name}</strong><span class="spacer"></span><button class="outline small" onclick={() => openShell(selection[0])}>Deschide calculul complet</button><button class="ghost small" onclick={() => (selection = [])}>Închide piesele</button></div>
    <WallPieces pieces={openWall.pieces} piece={openPiece} analysis={wallAnalysisOf(spec.walls?.[openWall.index]?.id ?? "")} onselect={pickPiece} />
  </div>
{/if}
{#if hasShell(spec)}
  <details open>
    <summary>Pereții și panourile</summary>
    <table class="small">
      <thead><tr><th>Element</th><th>Tip</th><th>Dimensiuni [m]</th><th>Util.</th></tr></thead>
      <tbody>
        {#each spec.walls ?? [] as w, k (w.id)}
          {@const u = wallState(p, w)?.lastUtil}
          <tr class:sel={selWalls.includes(k)}><td><button class="link" onclick={() => openShell({ kind: "wall", index: k })}>{w.name}</button></td><td>{WALL_KINDS.find((q) => q.id === w.kind)?.label}</td><td class="mono">{fmtNum(wallLen(w))} × {fmtNum(w.height)}</td><td class="mono {u == null ? 'bad' : utilClass(u)}">{u == null ? shellCalc?.errors[w.id] ?? "—" : pct(u)}</td></tr>
        {/each}
        {#each spec.decks ?? [] as d, k (d.id)}
          {@const u = deckState(p, d)?.lastUtil}
          <tr class:sel={selDecks.includes(k)}><td><button class="link" onclick={() => openShell({ kind: "deck", index: k })}>{d.name}</button></td><td>{DECK_KINDS.find((q) => q.id === d.kind)?.label}</td><td class="mono">{fmtNum(d.b[0] - d.a[0])} × {fmtNum(d.b[1] - d.a[1])}</td><td class="mono {u == null ? 'bad' : utilClass(u)}">{u == null ? shellCalc?.errors[d.id] ?? "—" : pct(u)}</td></tr>
        {/each}
      </tbody>
    </table>
  </details>
{/if}
{#if selNodes.length === 1 && selection.length === 1}
  <div class="panel small nodebox" id="node-detail"><strong>Nodul {selNodes[0] + 1}</strong> · bare: {barsAt(selNodes[0]).map((k) => barName(spec, k)).join(", ") || "niciuna"}<NodeJoint3D {spec} node={selNodes[0]} structureId={st?.id ?? ""} /></div>
{/if}
{#if barDiag && shownBar !== null}
  <section class="panel bar-detail" id="bar-detail">
    <h3>{barName(spec, shownBar)} · {spec.sections[spec.bars[shownBar].section]?.name} · L = {fmtNum(barDiag.L)} m · {barDiag.combo}</h3>
    <div class="diags">
      {#each barDiags.filter((d) => d.nz) as d}<Diagram title={d.t} unit={d.u} color={d.c} fill={d.f} invert={d.inv} total={barDiag.L} supports={[]} series={d.v} />{/each}
    </div>
    {#if barDiags.some((d) => !d.nz)}<p class="muted small">≈ 0 pe bară: {barDiags.filter((d) => !d.nz).map((d) => d.t).join(", ")}.</p>{/if}
    <p class="muted small">{resultSet === "case" ? "Pe ipoteza aleasă sus, cu valorile caracteristice" : resultSet === "sls" ? "Pe combinația SLS aleasă sus" : `Pe combinația ${combo === null ? "determinantă a barei" : "aleasă sus"}`}; verificările EC5 ale barei sunt în dreapta. Dublu click pe altă bară o aduce aici.</p>
  </section>
{/if}
{#if analysis?.assumptions?.length}
  <details id="assumptions">
    <summary>Ipoteze de calcul ({analysis.assumptions.length})</summary>
    <table class="small assume">
      <tbody>
        {#each analysis.assumptions as x}
          <tr><th scope="row">{x.topic}</th><td>{x.text}{#if x.reference}{" "}<span class="muted">({x.reference})</span>{/if}</td></tr>
        {/each}
      </tbody>
    </table>
    <p class="muted small">Lista e scrisă din modelul de acum și se schimbă odată cu el. Apare și în breviar, la capitolul structurii. Ce se poate schimba: articulațiile și legăturile semi-rigide (la bară), β și legăturile laterale (la bară), barele purtătoare (la suprafață), zonele de vânt, zăpada aglomerată și ordinul 2 (în „Date”).</p>
  </details>
{/if}
{#if st}<StructureJoints {st} />{/if}
<p class="muted small">
  {#if display === "util"}Culoarea = utilizarea maximă SLU sau SLS a barei (verde &lt; 90%, galben 90–100%, roșu &gt; 100%).
  {:else if display === "deformed"}Deformata exagerată, {resultSet === "uls" ? "pe combinația aleasă (SLU, deci cu factorii parțiali)" : resultSet === "case" ? "pe ipoteza aleasă (valori caracteristice, deplasări instantanee)" : "pe combinația SLS aleasă (deplasări instantanee, fără fluaj)"}.{#if maxMove && maxMove.d > 0.005}{" "}Deplasarea cea mai mare: {fmtNum(maxMove.d, 1)} mm în nodul {maxMove.node + 1}.{/if}
  {:else if display === "n"}Albastru = întindere, roșu = compresiune.
  {:else}Diagrama pe fibra întinsă, în planul {display === "my" || display === "vz" ? "lui h (z local)" : "lui b (y local)"}.{/if}
  {#if analysis?.stability && display !== "util"}Pe model, eforturile sunt de ordinul 1; diagramele barei selectate au și ordinul 2.{/if}
  Click pe o bară arată verificările ei în dreapta.
</p>
{#if analysis}
  {#if failing.length}
    <p class="bad">Nu trec: {#each failing.slice(0, 12) as f, k}{k ? ", " : ""}<button class="link" onclick={() => (selection = [{ kind: "bar", index: f.i }])}>{barName(spec, f.i)} ({pct(Math.max(f.b.max_utilization, f.b.sls_utilization))})</button>{/each}{failing.length > 12 ? ` și încă ${failing.length - 12}` : ""}</p>
  {:else}
    <p class="ok small">Toate barele trec (maxim {pct(analysis.max_utilization)}{analysis.governing_bar !== null ? `, ${barName(spec, analysis.governing_bar)}` : ""}).</p>
  {/if}
  <details>
    <summary>Barele, după utilizare</summary>
    <table class="small">
      <thead><tr><th>Bara</th><th>Secțiune</th><th>L [m]</th><th>SLU</th><th>SLS</th>{#if anyFire}<th>Foc</th>{/if}<th>Combinația</th></tr></thead>
      <tbody>
        {#each order as { b, i }}
          <tr class:sel={shownBar === i}>
            <td><button class="link" onclick={() => (selection = [{ kind: "bar", index: i }])}>{barName(spec, i)}</button></td>
            <td>{spec.sections[spec.bars[i].section]?.name}</td>
            <td class="mono">{fmtNum(b.length)}</td>
            <td class="mono {utilClass(slu(b))}">{pct(slu(b))}</td>
            <td class="mono {b.sls.length ? utilClass(b.sls_utilization) : ''}">{b.sls.length ? pct(b.sls_utilization) : "—"}</td>
            {#if anyFire}<td class="mono {b.fire ? utilClass(b.fire.max_utilization) : ''}">{b.fire ? pct(b.fire.max_utilization) : "—"}</td>{/if}
            <td class="small">{analysis.combos[b.combo]?.name}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </details>
  {#if shown}
    <details>
      <summary>Reacțiuni și deplasări pe {shown.set === "case" ? "ipoteza" : "combinația"} „{shown.name}”</summary>
      <table class="small mono">
        <thead><tr><th>Nod</th><th>Fx</th><th>Fy</th><th>Fz</th><th>Mx</th><th>My</th><th>Mz</th></tr></thead>
        <tbody>
          {#each analysis.reactions as r, si}
            {@const f = shownReaction(shown, si)}
            <tr><td>{r.node + 1}</td>{#each f as v}<td>{Math.abs(v) < 0.005 ? "—" : fmtNum(v)}</td>{/each}</tr>
          {/each}
          <tr><td>Suma</td>{#each [0, 1, 2] as q}<td>{fmtNum(analysis.reactions.reduce((t, _, si) => t + shownReaction(shown, si)[q], 0))}</td>{/each}<td></td><td></td><td></td></tr>
        </tbody>
      </table>
      <p class="muted">kN și kNm, în axele globale; Fz pozitiv = reazemul împinge în sus. {#if shown.set === "uls"}Valori de calcul, cu factorii parțiali{#if analysis.stability || analysis.combo_slack?.length}, de ordinul 1 prin suprapunerea ipotezelor (verificările folosesc calculul complet){/if}.{:else}Valori caracteristice{#if analysis.cases_sls}, cu rigiditățile de serviciu ale îmbinărilor (Kser){/if}.{/if}{#if maxMove && maxMove.d > 0.005}{" "}Deplasarea cea mai mare: {fmtNum(maxMove.d, 1)} mm în nodul {maxMove.node + 1} (ux {fmtNum(maxMove.u[0], 1)}, uy {fmtNum(maxMove.u[1], 1)}, uz {fmtNum(maxMove.u[2], 1)}).{/if}</p>
      <button class="small outline" onclick={() => downloadCsv(`Rezultate pe ipoteze ${spec.name}.csv`, resultsCsv(spec, analysis!))}>Export toate ipotezele și combinațiile (CSV)</button>
      <span class="muted small">Reacțiunile, eforturile extreme și deplasările fiecărei bare, pe fiecare ipoteză și combinație: pentru comparația cu alt program.</span>
    </details>
  {/if}
  <details>
    <summary>Reacțiuni (înfășurătoarea SLU, kN / kNm) și legătura cu pereții</summary>
    <table class="small mono">
      <thead><tr><th>Nod</th><th>Fx</th><th>Fy</th><th>Fz (apăsare / ridicare)</th><th>Mx</th><th>My</th><th>Mz</th><th>Stă pe peretele</th></tr></thead>
      <tbody>
        {#each analysis.reactions as r}
          {@const link = (spec.wall_links ?? []).find((l) => l.node === r.node)}
          <tr>
            <td>{r.node + 1}</td>
            {#each [0, 1, 2, 3, 4, 5] as q}<td>{Math.abs(r.max[q]) < 0.005 && Math.abs(r.min[q]) < 0.005 ? "—" : `${fmtNum(r.min[q])} … ${fmtNum(r.max[q])}`}</td>{/each}
            <td class="wl">
              <select aria-label="Peretele de sub reazem" value={link?.wall ?? ""} onchange={(e) => setWallLink(r.node, e.currentTarget.value)}>
                <option value="">—</option>
                {#each p.walls as w}<option value={w.id}>{w.wall.name}</option>{/each}
              </select>
              {#if link}<label class="inline">x <input class="num" type="number" step="0.05" min="0" bind:value={link.x} aria-label="Poziția pe perete [m]" /> m</label>{/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
    <p class="muted">Un reazem pus pe un perete trimite reacțiunea verticală (pe acțiuni) ca forță concentrată pe talpa de sus a peretelui, la x de la capătul lui din stânga; se actualizează la fiecare calcul. Forțele orizontale nu se transmit (doar le vezi aici și în CSV).</p>
    <button class="small outline" onclick={() => downloadCsv(`Reacțiuni ${spec.name}.csv`, reactionsCsv(spec, analysis!, p.actions.map((a) => a.name)))}>Export CSV pentru fundații</button>
    <button class="small outline" onclick={openSaf} title="Modelul de calcul ca fișier pentru FEM-Design, SCIA Engineer sau AxisVM">Export SAF pentru alt program de calcul</button>
  </details>
  {#if analysis.panels?.length}
    <details open>
      <summary>Plăcile care contravântuiesc</summary>
      <table class="small">
        <thead><tr><th>Suprafața</th><th>v [kN/m]</th><th>v<sub>Rd</sub> [kN/m]</th><th>Combinația</th><th>Util.</th></tr></thead>
        <tbody>
          {#each analysis.panels as x}
            <tr><td>{spec.surfaces[x.surface]?.name}</td>{#if x.idle}<td colspan="4" class="warn">{x.idle}</td>{:else}<td>{fmtNum(x.v_ed)}</td><td>{fmtNum(x.v_rd)}</td><td>{analysis.combos[x.combo]?.name ?? ""}</td><td class={utilClass(x.utilization)}>{pct(x.utilization)}</td>{/if}</tr>
          {/each}
        </tbody>
      </table>
    </details>
  {/if}
  <details>
    <summary>Suprafețele de încărcare</summary>
    <ul class="small">
      {#each analysis.surfaces as s, k}
        <li>{spec.surfaces[k]?.name}: A = {fmtNum(s.area)} m², pantă {fmtNum(s.slope_deg, 1)}°{s.snow !== null ? `, zăpadă ${fmtNum(s.snow)} kN/m² pe proiecție` : ""}{s.qp !== null ? `, q_p = ${fmtNum(s.qp)} kN/m²` : ""} · purtătoare: {s.carriers.map((c) => barName(spec, c)).join(", ") || "niciuna"}</li>
      {/each}
    </ul>
  </details>
{/if}

<style>
  .spacer { flex: 1; }
  .assume th { text-align: left; vertical-align: top; white-space: nowrap; padding-right: 10px; font-weight: 600; }
  .assume td { white-space: normal; }
  .bar-detail { padding: 10px 12px; margin-top: 8px; }
  .bar-detail h3 { margin: 0 0 6px; font-size: 14px; }
  .diags { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 8px; }
  .wl { display: flex; gap: 4px; align-items: center; font-family: system-ui, sans-serif; }
  .nodebox { padding: 8px 12px; margin-top: 8px; }
  .row { display: flex; gap: 8px; align-items: end; flex-wrap: wrap; }
  .num { width: 70px; }
  tr.sel td { background: #eef4fc; }
  table { border-collapse: collapse; }
  td, th { padding: 3px 6px; text-align: left; }
</style>
