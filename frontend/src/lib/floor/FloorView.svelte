<script lang="ts">
  import ResultRows from "../wall/ResultRows.svelte";
  import Tabs from "../ui/Tabs.svelte";
  import { autoRecalc } from "../ui/recalc.svelte";
  import Hint from "../ui/Hint.svelte";
  // Planșee PAECO: dulapi simpli sau panouri cu cadru dublu; SLU, săgeți și vibrații EC5 7.3.3.
  import { analyzeFloor } from "../api";
  import ChecksPanel from "../element/ChecksPanel.svelte";
  import DataLayout from "../ui/DataLayout.svelte";
  import DataSection from "../ui/DataSection.svelte";
  import MembersTable, { type MemberRow } from "../element/MembersTable.svelte";
  import Crumb from "../ui/Crumb.svelte";
  import DeckForm from "./DeckForm.svelte";
  import FastenerForm from "../joints/FastenerForm.svelte";
  import Diagram from "../element/Diagram.svelte";
  import PanelGirderForm from "../element/PanelGirderForm.svelte";
  import { panelGroups, panelSummary } from "../element/panel";
  import { defaultPanelGirder, floorAnalysisInput, store } from "../project.svelte";
  import { defaultDiaphragm, DEFLECTION_CATEGORIES, fmtNum, PANEL_KINDS, pct, type CheckResult, type FloorAnalysis, type MaterialEntry, type MemberDesign, type PostLine } from "../types";

  let { materials }: { materials: MaterialEntry[] } = $props();

  const p = $derived(store.project);
  const fs = $derived(p.floors[store.view.index]);
  const f = $derived(fs?.floor);
  const panel = $derived(f?.kind === "panel");
  let analysis = $state<FloorAnalysis | null>(null);
  let error = $state("");
  let tab: "results" | "data" = $state("results");
  let sel = $state<string | null>(null);

  autoRecalc({
    key: () => (fs ? JSON.stringify([floorAnalysisInput(p, fs), p.actions, p.snow, p.wind]) : null),
    reset: () => {
      analysis = null;
      sel = null;
    },
    run: async (stale) => {
      const current = fs;
      try {
        const r = await analyzeFloor(floorAnalysisInput(p, current));
        if (stale()) return;
        analysis = r;
        error = "";
        current.lastUtil = r.max_utilization;
      } catch (e) {
        if (stale()) return;
        analysis = null;
        error = String(e);
      }
    },
  });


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
    if (analysis.diaphragm) out.push({ key: "d", name: "Diafragmă orizontală", description: "EC5 9.2.3.2, analiza simplificată", combo: analysis.diaphragm.combination, util: analysis.diaphragm.max_utilization, checks: analysis.diaphragm.checks });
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
  const memberRows = $derived.by((): MemberRow[] => {
    const rows: MemberRow[] = [
      { key: "joist", label: panel ? "Piesă a feței de jos" : "Dulap", note: panel ? "50×150 / 50×200" : "", member: f.joist, stability: false, bearing: true },
    ];
    if (f.kind === "panel") rows.push({ key: "top", label: "Piesă a feței de sus", member: f.top, stability: false });
    return rows;
  });
</script>

{#if fs && f}
  <main class="center">
    <Crumb />
    <div class="title-row">
      <h1>{f.name}</h1>
      <span class="muted">{panel && f.kind === "panel" ? `panou cu cadru dublu · jos ${f.joist.section.b}×${f.joist.section.h}, sus ${f.top.section.b}×${f.top.section.h}, câte ${f.per_face} la îmbinare` : `dulapi ${f.joist.section.b}×${f.joist.section.h}`} · L = {f.spans.map((x) => fmtNum(x)).join(" + ")} m · interax {fmtNum(f.spacing)} m</span>
    </div>
    <Tabs bind:value={tab} tabs={[{ id: "results", label: "Rezultate" }, { id: "data", label: "Date" }]} />
    {#if error}<p class="bad">{error}</p>{/if}

    {#if tab === "results"}
      {#if !analysis}
        <p class="muted">Se calculează…</p>
      {:else}
        <ResultRows {rows} ok={analysis.ok} maxUtilization={analysis.max_utilization} active={key} onselect={(k) => (sel = k)} />
        {#if analysis.vibration}
          {@const vb = analysis.vibration}
          <Hint>Vibrații: m = {fmtNum(vb.mass, 0)} kg/m² · (EI)<sub>l</sub> = {fmtNum(vb.ei_l / 1000, 0)} kNm²/m · f<sub>1</sub> = {fmtNum(vb.f1, 1)} Hz{vb.f1_plate ? ` (placă ortotropă pe contur: ${fmtNum(vb.f1_plate, 1)} Hz, ${vb.n40_plate} moduri sub 40 Hz)` : ""} · w/F = {fmtNum(vb.w, 2)} mm/kN (k<sub>dist</sub> = {fmtNum(vb.k_dist, 2)}){vb.v !== null ? ` · v = ${fmtNum(vb.v * 1000, 1)} ≤ ${fmtNum((vb.v_lim ?? 0) * 1000, 1)} mm/(Ns²)` : ""}</Hint>
        {/if}
        {#if analysis.diaphragm}
          {@const dg = analysis.diaphragm}
          <Hint>Diafragmă: q<sub>d</sub> = {fmtNum(dg.q_ed)} kN/m · v = {fmtNum(dg.v_ed)} kN/m față de {fmtNum(dg.v_rd)} kN/m · forța din grinzile de margine {fmtNum(dg.chord_n)} kN · {fmtNum(dg.reaction)} kN pe fiecare perete de capăt{dg.spacing_inner ? ` · pe marginile întrerupte ale foilor pasul poate fi ${fmtNum(dg.spacing_inner, 0)} mm` : ""}.</Hint>
        {/if}
        {#if analysis.deck}
          {@const d = analysis.deck}
          <Hint>Grindă compusă dulap + OSB: b<sub>ef</sub> = {fmtNum(d.b_ef, 0)} mm · K<sub>ser</sub> = {fmtNum(d.k_ser, 0)} N/mm pe tijă · γ<sub>1</sub> = {fmtNum(d.sls_inst.gamma[0], 2)} · (EI)<sub>ef</sub> = {fmtNum(d.sls_inst.ei_ef / 1e9, 0)} kNm² față de {fmtNum(d.ei_joist / 1e9, 0)} kNm² la dulapul singur (+{fmtNum((d.sls_inst.ei_ef / d.ei_joist - 1) * 100, 0)}%).</Hint>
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
        {#each analysis.notes as n}<Hint>{n}</Hint>{/each}
        {#each analysis.groups as g}{#if g.analysis.panel}<Hint>{panelSummary(g.analysis.panel)}</Hint>{#each g.analysis.panel.notes.slice(1) as n}<Hint>{n}</Hint>{/each}{/if}{/each}
      {/if}
    {:else}
      <DataLayout sections={[{ id: "floor-geo", label: "Alcătuire" }, { id: "floor-members", label: "Piese", count: memberRows.length }, { id: "floor-loads", label: "Încărcări" }, { id: "floor-opt", label: "Vibrații" }]}>
      <DataSection id="floor-geo" n={1} title="Alcătuire">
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
      </DataSection>

      <DataSection id="floor-members" n={2} title="Piese">
      <MembersTable rows={memberRows} {materials} />
      {#if f.kind === "panel"}
        <PanelGirderForm bind:girder={f.girder} {materials} />
        {#if !f.girder}<Hint>Fețele sunt legate prin traverse și au aceeași săgeată, dar nu lucrează compus: încărcarea se împarte după EI. Miezul (paie) nu se ia în calcul.</Hint>{/if}
      {/if}
      {#if f.kind === "joists"}
        <DeckForm bind:deck={f.deck} />
      {/if}
      </DataSection>

      <DataSection id="floor-loads" n={3} title="Încărcări">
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
        {#if fs.posts}<Hint>Forța din popul cel mai încărcat, pe fiecare acțiune a șarpantei, împărțită la lățimea lui aferentă (jumătate din distanțele până la popii vecini), se pune ca încărcare liniară la x (talpa o repartizează pe grinzi). Ajunge și în reacțiunile planșeului, deci și în pereții legați de el.</Hint>{/if}
      </fieldset>
      </DataSection>

      <DataSection id="floor-opt" n={4} title="Vibrații">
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
          <Hint>(EI)<sub>b</sub> = E·t³/12 pe metru: OSB/3 de 22 mm (E ≈ 4930 N/mm²) ≈ 4300 Nm²/m. Masa ia doar acțiunile permanente.</Hint>
        {/if}
      </fieldset>
      </DataSection>

      <DataSection id="floor-diaphragm" n={5} title="Diafragmă">
      <fieldset>
        <legend>Planșeul ca diafragmă orizontală (EC5 9.2.3.2)</legend>
        <label class="inline"><input type="checkbox" checked={!!f.diaphragm} onchange={(e) => (f.diaphragm = e.currentTarget.checked ? defaultDiaphragm(Math.max(8, f.spans.reduce((a, x) => a + x, 0)), f.spans.reduce((a, x) => a + x, 0), Math.max(0, p.actions.findIndex((a) => a.kind === "wind"))) : null)} /> Verifică planșeul la forțe orizontale în planul lui (vânt, seism)</label>
        {#if f.diaphragm}
          {@const dg = f.diaphragm}
          <div class="grid">
            <label><span>Deschiderea, între pereții care o reazemă [m]</span><input type="number" step="0.1" min="0.5" bind:value={dg.length} /></label>
            <label><span>Lățimea, în lungul forței [m]</span><input type="number" step="0.1" min="0.5" bind:value={dg.width} /></label>
            <label><span>Placa</span><select bind:value={dg.panel.kind}>{#each PANEL_KINDS as k}<option value={k.id}>{k.label}</option>{/each}</select></label>
            <label><span>Grosimea plăcii [mm]</span><input type="number" step="1" min="8" bind:value={dg.panel.t} /></label>
            <label><span>Pasul tijelor pe marginile foilor [mm]</span><input type="number" step="10" min="20" bind:value={dg.spacing} /></label>
          </div>
          <label class="inline"><input type="checkbox" bind:checked={dg.staggered} /> foile sunt așezate decalat</label>
          <FastenerForm bind:fastener={dg.panel.fastener} kinds={["nail_ring", "nail_smooth", "screw"]} />
          <table>
            <thead><tr><th>Acțiunea</th><th>Încărcarea orizontală [kN/m]</th><th></th></tr></thead>
            <tbody>
              {#each dg.loads as l, i}
                <tr>
                  <td><select bind:value={l.action} aria-label="Acțiunea">{#each p.actions as a, k}<option value={k}>{a.name}</option>{/each}</select></td>
                  <td><input type="number" step="0.1" bind:value={l.value} aria-label="Încărcarea orizontală" /></td>
                  <td><button class="ghost small" title="Șterge" onclick={() => dg.loads.splice(i, 1)}>✕</button></td>
                </tr>
              {/each}
            </tbody>
          </table>
          <button class="small outline" onclick={() => dg.loads.push({ action: 0, value: 1 })}>+ Încărcare</button>
          <Hint>Diafragma lucrează ca o grindă culcată, rezemată pe pereții de la capete: încărcarea e forța orizontală pe metru de deschidere (de exemplu presiunea vântului pe fațadă × jumătate din înălțimea etajelor de deasupra și de dedesubt). Grinzile de margine iau momentul, N = q·ℓ²/(8·b), iar tijele de pe marginile foilor iau forța tăietoare, v = q·ℓ/(2·b). Metoda e valabilă pentru 2·b ≤ ℓ ≤ 6·b, cu plăcile prinse pe tot conturul. Grinda de margine se verifică cu secțiunea grinzii planșeului.</Hint>
        {/if}
      </fieldset>
      </DataSection>
      </DataLayout>
    {/if}
  </main>
  <ChecksPanel {groups} />
{/if}
