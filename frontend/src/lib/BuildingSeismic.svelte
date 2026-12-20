<script lang="ts">
  // Seismul global simplificat: masa din elementele proiectului, Fb = c·W, împărțit pe pereți.
  import { analyzeBuildingSeismic, analyzeFloor, analyzeRoof } from "./api";
  import { floorInput, seismicSite, store } from "./project.svelte";
  import { buildingHeight } from "./building";
  import { fmtNum, type Action, type BuildingSeismic, type MassSource, type SeismicWallIn } from "./types";

  let dlg: HTMLDialogElement | undefined = $state();
  const p = $derived(store.project);
  let result: BuildingSeismic | null = $state(null);
  let error = $state("");
  let busy = $state(false);
  let applied = $state(false);

  $effect(() => {
    if (!dlg) return;
    if (store.seismicOpen && !dlg.open) dlg.showModal();
    if (!store.seismicOpen && dlg.open) dlg.close();
  });

  const snap = <T,>(x: T): T => $state.snapshot(x) as T;
  const actionsOf = (): Action[] => p.actions.map((a) => ({ ...snap(a), exclusive_group: a.exclusive_group || null }));
  /** lungimea plină a peretelui (fără goluri) */
  const solidLength = (w: { length: number; openings: { width: number }[] }) =>
    Math.max(0, w.length - (w.openings ?? []).reduce((s, o) => s + (o.width ?? 0), 0));
  /** pereții de la etaj (care reazemă pe alt perete) intră cu toată greutatea, ceilalți cu jumătatea de sus */
  // (un perete de la etaj e sursa „perete de sus” a altui perete; cel de jos are sursa către el)
  const wallFactor = (ws: (typeof p.walls)[number]) => (p.walls.some((x) => x.source?.kind === "wall" && x.source.id === ws.id) ? 1 : 0.5);

  async function run() {
    const site = seismicSite(p);
    if (!site) return;
    busy = true;
    error = "";
    applied = false;
    try {
      const actions = actionsOf();
      const masses: MassSource[] = [];
      for (const rs of p.roofs) {
        const roof = snap(rs.roof);
        if (roof.geometry.purlin_x === null || !roof.geometry.ridge_purlin) roof.geometry.rafter_joint = { kind: "continuous" };
        const a = await analyzeRoof(roof, actions, snap(p.snow), snap(p.wind), null);
        const acts = a.rafter.actions;
        let vertical: number[];
        if (a.wall_plates?.length) {
          vertical = acts.map((_, i) => a.wall_plates!.reduce((s, w) => s + (w.v_per_action[i] ?? 0), 0));
          if (a.wall_plates.length === 1) vertical = vertical.map((v) => v * 2);
        } else {
          const sumFz = (b: typeof a.rafter | null) => acts.map((_, i) => (b?.action_reactions[i] ?? []).reduce((s, r) => s + r.fz, 0));
          const l = sumFz(a.rafter);
          const r = a.rafter_right ? sumFz(a.rafter_right) : l;
          vertical = l.map((v, i) => v + r[i]);
        }
        masses.push({ name: `Șarpantă: ${roof.name}`, actions: acts, vertical, count: rs.seismic_count ?? 0 });
      }
      for (const fs of p.floors) {
        const a = await analyzeFloor({ ...floorInput(p, fs), posts: null }); // popii intră deja în masa șarpantei
        masses.push({
          name: `Planșeu: ${fs.floor.name}`,
          actions: a.reactions.map((r) => r.action),
          vertical: a.reactions.map((r) => r.total ?? r.left + r.right),
          count: fs.seismic_width ?? 0,
        });
      }
      for (const ws of p.walls) {
        const w = ws.wall;
        masses.push({
          name: `Perete: ${w.name}${wallFactor(ws) < 1 ? " (jumătatea de sus)" : ""}`,
          actions: [{ name: "G", kind: "permanent", duration: null, exclusive_group: null } as Action],
          vertical: [(w.dead_load ?? 0) * w.height * w.length * wallFactor(ws)],
          count: 1,
        });
      }
      const walls: SeismicWallIn[] = p.walls
        .filter((ws) => ws.seismic?.dir)
        .map((ws) => ({ name: ws.wall.name, direction: ws.seismic!.dir!, weight: ws.seismic!.weight ?? solidLength(ws.wall) }));
      // înălțimea din planul clădirii, dacă nu e dată de mână
      const hPlan = buildingHeight(p);
      const period = p.seismic.period ? snap(p.seismic.period) : hPlan ? { height: null, stiffness_x: null, stiffness_y: null, t_c: null } : null;
      if (period && period.height == null && hPlan) period.height = hPlan;
      result = await analyzeBuildingSeismic(site, masses, walls, period);
    } catch (e) {
      error = String(e);
      result = null;
    } finally {
      busy = false;
    }
  }

  function apply() {
    if (!result) return;
    for (const ws of p.walls) {
      const r = result.walls.find((w) => w.name === ws.wall.name && w.direction === ws.seismic?.dir);
      ws.wall.racking.seismic_force = r ? Math.round(r.force * 100) / 100 : 0;
    }
    applied = true;
  }
</script>

<dialog bind:this={dlg} class="seis-dialog" aria-label="Seism global" onclose={() => (store.seismicOpen = false)}>
  <header>
    <h2>Seism global (forța tăietoare de bază)</h2>
    <button class="small ghost" aria-label="Închide" onclick={() => (store.seismicOpen = false)}>✕</button>
  </header>
  {#if !p.seismic?.enabled}
    <p class="hint">Activează întâi seismul și datele amplasamentului în „Încărcări proiect”.</p>
  {:else}
    <p class="hint">
      Metoda forțelor laterale echivalente, pe palierul spectrului: F<sub>b</sub> = c · W, cu W = Σ (G + ψ<sub>2</sub>·Q) din elementele proiectului
      (zăpada ψ<sub>2</sub> = 0,4, utila 0,3, vântul 0). Planșeele (cu OSB / placaj) se consideră șaibe rigide, fără torsiune de ansamblu;
      F<sub>b</sub> se împarte pe pereții de pe fiecare direcție după pondere (implicit lungimea plină) și intră în perete ca AE± la partea de sus.
      Pereții de parter intră în masă cu jumătatea de sus, cei de la etaj cu toată greutatea.
    </p>
    <h3>Cantități</h3>
    <table>
      <thead><tr><th>Element</th><th>Cantitate</th></tr></thead>
      <tbody>
        {#each p.roofs as rs (rs.id)}
          <tr><td>Șarpantă: {rs.roof.name}</td><td><label class="inline">nr. căpriori / module <input type="number" min="0" step="1" value={rs.seismic_count ?? ""} onchange={(e) => (rs.seismic_count = e.currentTarget.value === "" ? null : Number(e.currentTarget.value))} /></label></td></tr>
        {/each}
        {#each p.floors as fs (fs.id)}
          <tr><td>Planșeu: {fs.floor.name}</td><td><label class="inline">lățime [m] <input type="number" min="0" step="0.1" value={fs.seismic_width ?? ""} onchange={(e) => (fs.seismic_width = e.currentTarget.value === "" ? null : Number(e.currentTarget.value))} /></label></td></tr>
        {/each}
      </tbody>
    </table>
    <h3>Pereții care preiau forța</h3>
    <table>
      <thead><tr><th>Perete</th><th>L [m]</th><th>Direcție</th><th>Pondere (gol = lungimea plină)</th></tr></thead>
      <tbody>
        {#each p.walls as ws (ws.id)}
          <tr>
            <td>{ws.wall.name}</td><td>{fmtNum(ws.wall.length)}</td>
            <td>
              <select value={ws.seismic?.dir ?? ""} onchange={(e) => { const d = e.currentTarget.value; ws.seismic = { dir: d === "X" || d === "Y" ? d : null, weight: ws.seismic?.weight ?? null }; }}>
                <option value="">–</option><option value="X">X</option><option value="Y">Y</option>
              </select>
            </td>
            <td><input type="number" min="0" step="0.1" value={ws.seismic?.weight ?? ""} placeholder={fmtNum(solidLength(ws.wall))} onchange={(e) => (ws.seismic = { dir: ws.seismic?.dir ?? null, weight: e.currentTarget.value === "" ? null : Number(e.currentTarget.value) })} /></td>
          </tr>
        {/each}
      </tbody>
    </table>
    <h3>Perioada fundamentală T₁ (opțional)</h3>
    {@const per = p.seismic.period ?? { height: null, stiffness_x: null, stiffness_y: null, t_c: null }}
    {@const setPer = (k: "height" | "stiffness_x" | "stiffness_y" | "t_c", v: string) => (p.seismic.period = { ...per, [k]: v === "" ? null : Number(v) })}
    <div class="per-grid">
      <label><span>H clădire [m]</span><input type="number" min="0" step="0.1" value={per.height ?? ""} placeholder={buildingHeight(p) ? `${fmtNum(buildingHeight(p)!)} din plan` : ""} onchange={(e) => setPer("height", e.currentTarget.value)} /></label>
      <label><span>K pereți pe X [kN/mm]</span><input type="number" min="0" step="0.5" value={per.stiffness_x ?? ""} onchange={(e) => setPer("stiffness_x", e.currentTarget.value)} /></label>
      <label><span>K pereți pe Y [kN/mm]</span><input type="number" min="0" step="0.5" value={per.stiffness_y ?? ""} onchange={(e) => setPer("stiffness_y", e.currentTarget.value)} /></label>
      <label><span>T<sub>C</sub> [s]</span><input type="number" min="0" step="0.1" placeholder="0,7" value={per.t_c ?? ""} onchange={(e) => setPer("t_c", e.currentTarget.value)} /></label>
    </div>
    <div class="row"><button class="dark" disabled={busy} onclick={run}>{busy ? "Se calculează…" : "Calculează"}</button></div>
    {#if error}<p class="bad">{error}</p>{/if}
    {#if result}
      <h3>Masa</h3>
      <table>
        <thead><tr><th>Sursa</th><th>G + ψ₂Q pe bucată [kN]</th><th>×</th><th>Total [kN]</th></tr></thead>
        <tbody>
          {#each result.masses as m}
            <tr><td>{m.name}</td><td>{fmtNum(m.weight_one)}</td><td>{fmtNum(m.count)}</td><td>{fmtNum(m.weight)}</td></tr>
          {/each}
          <tr><td><b>W</b></td><td></td><td></td><td><b>{fmtNum(result.weight)} kN</b> ({fmtNum(result.mass)} t)</td></tr>
        </tbody>
      </table>
      {#if result.period}
        {@const pr = result.period}
        <p>
          {#if pr.empirical !== null}T₁ = C<sub>t</sub>·H<sup>3/4</sup> = {fmtNum(pr.empirical, 3)} s (C<sub>t</sub> = 0,05){/if}
          {#if pr.x !== null} · T₁,x = 2π√(m/K) = {fmtNum(pr.x, 3)} s{/if}
          {#if pr.y !== null} · T₁,y = {fmtNum(pr.y, 3)} s{/if}
          · {pr.plateau_ok ? `≤ T_C = ${fmtNum(pr.t_c, 2)} s: platoul spectrului (β₀) se aplică` : `peste T_C = ${fmtNum(pr.t_c, 2)} s: platoul e acoperitor`}
        </p>
      {/if}
      <p><b>c = {fmtNum(result.coefficient)}</b> · <b>F<sub>b</sub> = {fmtNum(result.base_shear)} kN</b> pe fiecare direcție</p>
      <h3>Pe pereți</h3>
      <table>
        <thead><tr><th>Perete</th><th>Direcție</th><th>Cota-parte</th><th>F la partea de sus [kN]</th></tr></thead>
        <tbody>
          {#each result.walls as w}
            <tr><td>{w.name}</td><td>{w.direction}</td><td>{fmtNum(w.share * 100)}%</td><td>{fmtNum(w.force)}</td></tr>
          {/each}
        </tbody>
      </table>
      {#each result.notes as n}<p class="hint">{n}</p>{/each}
      <div class="row">
        <button class="dark" onclick={apply}>Aplică pe pereți</button>
        {#if applied}<span class="ok-text">Forțele au fost puse pe pereți (AE± la partea de sus); verificările pereților se refac.</span>{/if}
      </div>
    {/if}
  {/if}
</dialog>

<style>
  .seis-dialog { border: 1px solid var(--line, #ddd); border-radius: 10px; padding: 18px 22px; width: min(820px, 94vw); max-height: 90vh; overflow: auto; }
  .seis-dialog::backdrop { background: rgb(0 0 0 / 0.25); }
  .seis-dialog header { display: flex; justify-content: space-between; align-items: center; margin-bottom: 8px; }
  .seis-dialog h2 { margin: 0; font-size: 18px; }
  .per-grid { display: grid; grid-template-columns: repeat(4, 1fr); gap: 8px; margin-bottom: 8px; }
  .per-grid label { display: flex; flex-direction: column; font-size: 12px; gap: 2px; }
  .seis-dialog h3 { font-size: 13px; margin: 14px 0 6px; }
  .seis-dialog table { width: 100%; border-collapse: collapse; font-size: 13px; }
  .seis-dialog td, .seis-dialog th { padding: 4px 6px; border-bottom: 1px solid var(--line, #eee); text-align: left; }
  .seis-dialog input[type="number"] { width: 90px; }
  .row { display: flex; gap: 10px; align-items: center; margin: 10px 0; }
  .ok-text { color: #2e7d4f; font-size: 13px; }
</style>
