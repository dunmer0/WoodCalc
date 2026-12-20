<script lang="ts">
  // Planșee PAECO: dulapi simpli sau panouri cu cadru dublu; SLU, săgeți și vibrații EC5 7.3.3.
  import { analyzeFloor } from "./api";
  import ChecksPanel from "./ChecksPanel.svelte";
  import FastenerForm from "./FastenerForm.svelte";
  import Diagram from "./Diagram.svelte";
  import MemberForm from "./MemberForm.svelte";
  import PanelGirderForm from "./PanelGirderForm.svelte";
  import { panelGroups, panelSummary } from "./panel";
  import { defaultPanelGirder, floorAnalysisInput, store } from "./project.svelte";
  import { DEFLECTION_CATEGORIES, defaultFastener, fmtNum, pct, utilClass, type CheckResult, type DeckComposite, type FloorAnalysis, type MaterialEntry, type MemberDesign, type PostLine } from "./types";

  let { materials }: { materials: MaterialEntry[] } = $props();

  const p = $derived(store.project);
  const fs = $derived(p.floors[store.selectedFloor ?? 0]);
  const f = $derived(fs?.floor);
  const panel = $derived(f?.kind === "panel");
  let analysis = $state<FloorAnalysis | null>(null);
  let error = $state("");
  let tab: "results" | "data" = $state("results");
  let sel = $state<string | null>(null);

  let timer: ReturnType<typeof setTimeout> | undefined;
  let lastKey = "";
  $effect(() => {
    if (!fs) return;
    const key = JSON.stringify([floorAnalysisInput(p, fs), p.actions, p.snow, p.wind]);
    if (key === lastKey) return;
    clearTimeout(timer);
    timer = setTimeout(() => recalc(key), 250);
  });
  $effect(() => {
    store.selectedFloor;
    analysis = null;
    lastKey = "";
    sel = null;
  });

  // numărul cererii: un răspuns mai vechi (mai lent) nu îl suprascrie pe cel nou
  let reqSeq = 0;
  async function recalc(key: string) {
    lastKey = key;
    const my = ++reqSeq;
    const current = fs;
    try {
      const r = await analyzeFloor(floorAnalysisInput(p, current));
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

  const defaultDeck = (): DeckComposite => ({ t: 18, fastener: { ...defaultFastener("nail_ring"), d: 2.8, length: 60 }, spacing: 150, rows: 1, edge: false });

  function setKind(v: string) {
    if (v === "panel" && f.kind !== "panel") {
      const top: MemberDesign = { ...$state.snapshot(f.joist), section: { b: 50, h: 100 } };
      Object.assign(f, { kind: "panel", top, per_face: 2, girder: defaultPanelGirder() });
    } else if (v === "joists" && f.kind === "panel") {
      const x = f as unknown as Record<string, unknown>;
      delete x.top;
      delete x.per_face;
      delete x.girder;
      x.kind = "joists";
    }
  }

  type Row = { key: string; name: string; description: string; combo: string; util: number; checks: CheckResult[] };
  const rows = $derived.by<Row[]>(() => {
    if (!analysis) return [];
    const out: Row[] = [];
    const deckOn = !!analysis.deck;
    analysis.groups.forEach((g, i) => {
      const a = g.analysis;
      const c = a.governing !== null ? a.combos[a.governing] : null;
      if (a.panel) {
        for (const pg of panelGroups(a.panel)) out.push({ key: `p:${i}:${pg.key}`, name: pg.title.split(" · ")[0], description: pg.title.split(" · ").slice(1).join(" · "), combo: "", util: pg.util, checks: pg.checks });
      } else {
        out.push({ key: `u:${i}`, name: `${g.name} · SLU`, description: deckOn ? "dulap + OSB lucrând compus (EC5 Anexa B, metoda γ)" : `${g.pieces > 1 ? `${g.pieces} piese, ` : ""}preia ${pct(g.share)} din încărcare`, combo: c?.combination.name ?? "", util: c?.report.max_utilization ?? 0, checks: c?.report.checks ?? [] });
      }
      const sls = a.sls.flatMap((s) => s.checks);
      out.push({ key: `s:${i}`, name: `${g.name} · săgeți`, description: "EC5 7.2, NB Tabel 7.3", combo: "", util: sls.reduce((m, x) => Math.max(m, x.utilization), 0), checks: sls });
    });
    analysis.vibration?.checks.forEach((c, i) => out.push({ key: `v:${i}`, name: c.title, description: c.reference, combo: "", util: c.utilization, checks: [c] }));
    return out;
  });
  const worstKey = $derived(rows.reduce<Row | null>((a, r) => (!a || r.util > a.util ? r : a), null)?.key ?? null);
  const key = $derived(sel ?? worstKey);
  const groups = $derived.by(() => {
    const r = rows.find((x) => x.key === key);
    return r ? [{ title: r.name, checks: r.checks }] : [];
  });
  const g0 = $derived(analysis?.groups[0]?.analysis ?? null);
  const combo = $derived(g0 && g0.governing !== null ? g0.combos[g0.governing] : null);
  const total = $derived(f ? f.spans.reduce((a, b) => a + b, 0) : 0);
  const actionName = (i: number) => p.actions[i]?.name ?? "?";
</script>

{#if fs && f}
  <main class="center">
    {#if p.building?.floors?.some((x) => x.floor === fs.id)}
      <button class="link back" onclick={() => { store.selectedFloor = null; store.selected = -1; store.buildingOpen = true; }}>← Înapoi la planul clădirii</button>
    {/if}
    <div class="title-row">
      <h1>{f.name}</h1>
      <span class="muted">{panel && f.kind === "panel" ? `panou cu cadru dublu · jos ${f.joist.section.b}×${f.joist.section.h}, sus ${f.top.section.b}×${f.top.section.h}, câte ${f.per_face} la îmbinare` : `dulapi ${f.joist.section.b}×${f.joist.section.h}`} · L = {f.spans.map((x) => fmtNum(x)).join(" + ")} m · interax {fmtNum(f.spacing)} m</span>
    </div>
    <div role="tablist" class="tabs">
      <button role="tab" aria-selected={tab === "results"} class:active={tab === "results"} onclick={() => (tab = "results")}>Rezultate</button>
      <button role="tab" aria-selected={tab === "data"} class:active={tab === "data"} onclick={() => (tab = "data")}>Date planșeu</button>
    </div>
    {#if error}<p class="bad">{error}</p>{/if}

    {#if tab === "results"}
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
        {#if analysis.vibration}
          {@const vb = analysis.vibration}
          <p class="hint">Vibrații: m = {fmtNum(vb.mass, 0)} kg/m² · (EI)<sub>l</sub> = {fmtNum(vb.ei_l / 1000, 0)} kNm²/m · f<sub>1</sub> = {fmtNum(vb.f1, 1)} Hz{vb.f1_plate ? ` (placă ortotropă pe contur: ${fmtNum(vb.f1_plate, 1)} Hz, ${vb.n40_plate} moduri sub 40 Hz)` : ""} · w/F = {fmtNum(vb.w, 2)} mm/kN (k<sub>dist</sub> = {fmtNum(vb.k_dist, 2)}){vb.v !== null ? ` · v = ${fmtNum(vb.v * 1000, 1)} ≤ ${fmtNum((vb.v_lim ?? 0) * 1000, 1)} mm/(Ns²)` : ""}</p>
        {/if}
        {#if analysis.deck}
          {@const d = analysis.deck}
          <p class="hint">Grindă compusă dulap + OSB: b<sub>ef</sub> = {fmtNum(d.b_ef, 0)} mm · K<sub>ser</sub> = {fmtNum(d.k_ser, 0)} N/mm pe tijă · γ<sub>1</sub> = {fmtNum(d.sls_inst.gamma[0], 2)} · (EI)<sub>ef</sub> = {fmtNum(d.sls_inst.ei_ef / 1e9, 0)} kNm² față de {fmtNum(d.ei_joist / 1e9, 0)} kNm² la dulapul singur (+{fmtNum((d.sls_inst.ei_ef / d.ei_joist - 1) * 100, 0)}%).</p>
        {/if}
        {#if combo && g0}
          <div class="diagrams">
            <Diagram title="M · {analysis.groups[0].name}" unit="kNm" invert color="#1d5fa8" fill="#dde9f7" {total} supports={g0.support_x}
              series={combo.diagrams.map((d) => d.map((x) => ({ x: x.x, y: x.m })))} />
            <Diagram title="V" unit="kN" color="#b85c1a" fill="#fde7d6" {total} supports={g0.support_x}
              series={combo.diagrams.map((d) => d.map((x) => ({ x: x.x, y: x.v })))} />
            <Diagram title="w_net,fin" unit="mm" invert color="#2e7d4f" fill="#dcefe3" {total} supports={g0.support_x}
              series={g0.sls.map((s) => s.curve.map((x) => ({ x: x.x, y: x.w_fin })))} />
          </div>
        {/if}
        <h4>Reacțiunile pe reazeme (caracteristic, pe metru de perete)</h4>
        <table class="input small">
          <thead><tr><th>Acțiune</th><th>stânga [kN/m]</th><th>dreapta [kN/m]</th></tr></thead>
          <tbody>
            {#each analysis.reactions as r}<tr><td>{r.action.name}</td><td class="mono">{fmtNum(r.left)}</td><td class="mono">{fmtNum(r.right)}</td></tr>{/each}
          </tbody>
        </table>
        {#each analysis.notes as n}<p class="hint">{n}</p>{/each}
        {#each analysis.groups as g}{#if g.analysis.panel}<p class="hint">{panelSummary(g.analysis.panel)}</p>{#each g.analysis.panel.notes.slice(1) as n}<p class="hint">{n}</p>{/each}{/if}{/each}
      {/if}
    {:else}
      <fieldset>
        <legend>Alcătuire</legend>
        <div class="grid">
          <label><span>Nume</span><input bind:value={f.name} /></label>
          <label><span>Tipul planșeului</span>
            <select value={f.kind} onchange={(e) => setKind(e.currentTarget.value)}>
              <option value="joists">dulapi simpli</option>
              <option value="panel">panouri PAECO (cadru dublu)</option>
            </select>
          </label>
          <label><span>Deschiderile [m] (separate prin spațiu)</span><input value={f.spans.join(" ")} onchange={(e) => { const v = e.currentTarget.value.split(/[\s;]+/).map(Number).filter((x) => x > 0); if (v.length) f.spans = v; }} /></label>
          <label><span>{panel ? "Lățimea modulului (interax) [m]" : "Interaxul dulapilor [m]"}</span><input type="number" step="0.05" min="0.2" bind:value={f.spacing} /></label>
          {#if f.kind === "panel"}<label><span>Piese pe față la îmbinarea modulelor</span><input type="number" step="1" min="1" max="3" bind:value={f.per_face} /></label>{/if}
          <label><span>Limita săgeții</span>
            <select bind:value={f.sls}>{#each DEFLECTION_CATEGORIES.filter((c) => c.id.startsWith("floor")) as c}<option value={c.id}>{c.label}</option>{/each}</select>
          </label>
        </div>
      </fieldset>
      <MemberForm bind:member={f.joist} {materials} legend={panel ? "O piesă a feței de jos (dulap 50×150 / 50×200)" : "Dulapul (b × h)"} stability={false} />
      {#if f.kind === "panel"}
        <MemberForm bind:member={f.top} {materials} legend="O piesă a feței de sus" stability={false} bearing={false} />
        <PanelGirderForm bind:girder={f.girder} {materials} />
        {#if !f.girder}<p class="hint">Fețele sunt legate prin traverse și au aceeași săgeată, dar nu lucrează compus: încărcarea se împarte după EI. Miezul (paie) nu se ia în calcul.</p>{/if}
      {/if}
      {#if f.kind === "joists"}
        <fieldset>
          <legend>Placă OSB prinsă de dulapi, lucrând compus (EC5 Anexa B)</legend>
          <label class="inline"><input type="checkbox" checked={!!f.deck} onchange={(e) => (f.deck = e.currentTarget.checked ? defaultDeck() : null)} /> Dulapul și placa lucrează ca secțiune T (metoda γ)</label>
          {#if f.deck}
            <div class="grid">
              <label><span>Grosimea OSB/3 [mm]</span><input type="number" step="1" min="8" max="40" bind:value={f.deck.t} /></label>
              <label><span>{f.deck.spacing_max ? "Pasul tijelor la reazeme, s_min [mm]" : "Pasul tijelor în lungul dulapului [mm]"}</span><input type="number" step="10" min="20" bind:value={f.deck.spacing} /></label>
              <label class="inline"><input type="checkbox" checked={!!f.deck.spacing_max} onchange={(e) => { if (f.deck) f.deck.spacing_max = e.currentTarget.checked ? Math.min(4 * f.deck.spacing, 200) : null; }} /> Pas variabil (des la reazeme, rar la mijloc)</label>
              {#if f.deck.spacing_max}<label><span>Pasul la mijloc, s_max ≤ 4·s_min [mm]</span><input type="number" step="10" min={f.deck.spacing} max={4 * f.deck.spacing} bind:value={f.deck.spacing_max} /></label>{/if}
              <label><span>Rânduri de tije pe dulap</span><input type="number" step="1" min="1" max="3" bind:value={f.deck.rows} /></label>
              <label class="inline"><input type="checkbox" bind:checked={f.deck.edge} /> Dulap de margine (placă pe o singură parte)</label>
            </div>
            <FastenerForm bind:fastener={f.deck.fastener} kinds={["nail_ring", "nail_smooth", "screw"]} />
            <p class="hint">Lățimea activă a plăcii: b<sub>ef</sub> = b + min(0,15·ℓ; 25·t; interax − b) (EC5 9.1.2). La SLU K<sub>u</sub> = 2/3·K<sub>ser</sub>, verificat la t = 0 și t = ∞. Cu pas variabil, γ se ia cu s_ef = 0,75·s_min + 0,25·s_max (EC5 9.1.3), iar forța pe tijă cu pasul local, care crește liniar de la s_min (V maxim) la s_max (V = 0). Placa ține dulapul lateral (fără flambaj lateral). Greutatea plăcii trebuie pusă în încărcările permanente.</p>
          {/if}
        </fieldset>
      {/if}
      <fieldset>
        <legend>Încărcări pe suprafață [kN/m²] (greutatea grinzilor se adaugă automat)</legend>
        <table class="input small">
          <thead><tr><th>Acțiune</th><th>q [kN/m²]</th><th></th></tr></thead>
          <tbody>
            {#each f.loads as l, i}
              <tr>
                <td><select bind:value={l.action}>{#each p.actions as a, k}<option value={k}>{a.name}</option>{/each}</select></td>
                <td><input type="number" step="0.1" bind:value={l.value} /></td>
                <td><button class="small ghost" aria-label="Șterge încărcarea {actionName(l.action)}" onclick={() => f.loads.splice(i, 1)}>✕</button></td>
              </tr>
            {/each}
          </tbody>
        </table>
        <button class="dashed" onclick={() => f.loads.push({ action: 0, value: 0 })}>+ Încărcare</button>
      </fieldset>
      <fieldset>
        <legend>Popii șarpantei pe planșeu (pe talpă, perpendicular pe grinzi)</legend>
        <div class="grid">
          <label><span>Linia de popi</span>
            <select value={fs.posts ? `${fs.posts.id}|${fs.posts.purlin}` : ""} onchange={(e) => { const v = e.currentTarget.value; if (!v) { fs.posts = null; return; } const [id, purlin] = v.split("|"); fs.posts = { id, purlin: purlin as PostLine, x: fs.posts?.x ?? total / 2 }; }}>
              <option value="">— fără popi pe planșeu —</option>
              {#each p.roofs as r}
                {#if r.roof.geometry.ridge_purlin}<option value="{r.id}|ridge">Pana de coamă: {r.roof.name}</option>{/if}
                {#if r.roof.geometry.purlin_x != null}<option value="{r.id}|intermediate">Pana intermediară: {r.roof.name}</option><option value="{r.id}|intermediate_right">Pana intermediară din dreapta: {r.roof.name}</option>{/if}
              {/each}
            </select>
          </label>
          {#if fs.posts}<label><span>Poziția tălpii popilor, x de la reazemul din stânga [m]</span><input type="number" step="0.05" min="0.05" bind:value={fs.posts.x} /></label>{/if}
        </div>
        {#if fs.posts}<p class="hint">Forța din popul cel mai încărcat, pe fiecare acțiune a șarpantei, împărțită la lățimea lui aferentă (jumătate din distanțele până la popii vecini), se pune ca încărcare liniară la x (talpa o repartizează pe grinzi). Ajunge și în reacțiunile planșeului, deci și în pereții legați de el.</p>{/if}
      </fieldset>
      <fieldset>
        <legend>Vibrații (EC5 7.3.3, clădiri de locuit)</legend>
        <label class="inline"><input type="checkbox" checked={f.vibration !== null} onchange={(e) => (f.vibration = e.currentTarget.checked ? { width: 5, deck_ei: 4300, a: 1.5, damping: 0.01 } : null)} /> Verifică vibrațiile</label>
        {#if f.vibration}
          <div class="grid">
            <label><span>Lățimea planșeului, perpendicular pe grinzi [m]</span><input type="number" step="0.1" min="0.5" bind:value={f.vibration.width} /></label>
            <label><span>(EI)<sub>b</sub> al plăcii de deasupra [Nm²/m]</span><input type="number" step="100" min="0" bind:value={f.vibration.deck_ei} /></label>
            <label><span>a [mm/kN] (NB: 1,0 … 1,6)</span><input type="number" step="0.1" min="0.5" max="4" bind:value={f.vibration.a} /></label>
            <label><span>ζ (amortizare)</span><input type="number" step="0.005" min="0.005" bind:value={f.vibration.damping} /></label>
          </div>
          <p class="hint">(EI)<sub>b</sub> = E·t³/12 pe metru: OSB/3 de 22 mm (E ≈ 4930 N/mm²) ≈ 4300 Nm²/m. Masa ia doar acțiunile permanente.</p>
        {/if}
      </fieldset>
    {/if}
  </main>
  <ChecksPanel {groups} />
{/if}
