<script lang="ts">
  import { onMount } from "svelte";
  import { analyzeBeam, listMaterials } from "./lib/api";
  import BeamScheme from "./lib/BeamScheme.svelte";
  import ChecksPanel from "./lib/ChecksPanel.svelte";
  import CombosTable from "./lib/CombosTable.svelte";
  import Diagram from "./lib/Diagram.svelte";
  import NmPanel from "./lib/NmPanel.svelte";
  import DirectPanel from "./lib/DirectPanel.svelte";
  import ElementData from "./lib/ElementData.svelte";
  import { exportProject, importProject, persist, store, seismicSite } from "./lib/project.svelte";
  import ProjectLoads from "./lib/ProjectLoads.svelte";
  import BuildingSeismic from "./lib/BuildingSeismic.svelte";
  import SettingsDialog from "./lib/SettingsDialog.svelte";
  import ReportDialog from "./lib/report/ReportDialog.svelte";
  import RoofView from "./lib/RoofView.svelte";
  import TrussView from "./lib/TrussView.svelte";
  import JointView from "./lib/JointView.svelte";
  import ConnectorView from "./lib/ConnectorView.svelte";
  import NodeView from "./lib/NodeView.svelte";
  import ShoeView from "./lib/ShoeView.svelte";
  import AssemblyView from "./lib/AssemblyView.svelte";
  import WallView from "./lib/WallView.svelte";
  import FloorView from "./lib/FloorView.svelte";
  import BuildingView from "./lib/BuildingView.svelte";
  import Sidebar from "./lib/Sidebar.svelte";
  import { checkForUpdate, installUpdate, updateState } from "./lib/updater.svelte";
  import { fmtNum, type BeamAnalysis, type CheckResult, type MaterialEntry } from "./lib/types";

  let materials: MaterialEntry[] = $state([]);
  let backendError = $state("");
  let analysis = $state<BeamAnalysis | null>(null);
  let analysisError = $state("");
  let selectedCombo = $state<number | null>(null);
  let tab: "diagrams" | "data" | "combos" | "nm" = $state("diagrams");
  let directChecks: CheckResult[] = $state([]);
  let fileInput: HTMLInputElement | undefined = $state();

  const el = $derived(store.project.elements[store.selected]);
  const total = $derived(analysis ? analysis.parts.reduce((a, p) => a + p.projected, 0) : 0);
  const combo = $derived(analysis && selectedCombo !== null ? analysis.combos[selectedCombo] : null);

  onMount(async () => {
    try {
      materials = await listMaterials();
      checkForUpdate();
    } catch {
      backendError = "Backend-ul Rust nu este disponibil. Pornește aplicația cu `npm run tauri dev`.";
    }
  });

  // Salvare automată
  $effect(() => {
    JSON.stringify(store.project);
    persist();
  });

  // Recalcul automat (cu întârziere) la orice schimbare a elementului sau a acțiunilor
  let timer: ReturnType<typeof setTimeout> | undefined;
  let lastKey = "";
  $effect(() => {
    if (!el || el.mode !== "loads" || store.selectedRoof !== null || store.selectedTruss !== null || store.selectedJoint !== null || store.selectedWall !== null || store.selectedFloor !== null) return;
    const key = JSON.stringify([el.beam, store.project.actions, store.project.snow, store.project.wind, store.project.seismic]);
    if (key === lastKey) return;
    clearTimeout(timer);
    timer = setTimeout(() => recalc(key), 250);
  });

  async function recalc(key = JSON.stringify([el.beam, store.project.actions, store.project.snow, store.project.wind, store.project.seismic])) {
    lastKey = key;
    const current = el;
    try {
      const actions = $state.snapshot(store.project.actions).map((a) => ({ ...a, exclusive_group: a.exclusive_group || null }));
      const r = await analyzeBeam($state.snapshot(current.beam), actions, $state.snapshot(store.project.snow), $state.snapshot(store.project.wind), seismicSite(store.project));
      analysis = r;
      analysisError = "";
      selectedCombo = r.governing;
      current.lastUtil = r.max_utilization;
    } catch (e) {
      analysis = null;
      analysisError = String(e);
    }
  }

  $effect(() => {
    // la schimbarea elementului selectat, golim rezultatele vechi
    store.selected;
    analysis = null;
    lastKey = "";
    directChecks = [];
  });

  const groups = $derived.by(() => {
    if (!el) return [];
    if (el.mode === "direct") return [{ title: "SLU", checks: directChecks }];
    if (!analysis) return [];
    const uls = combo ? combo.report.checks : [];
    const sls = analysis.sls.flatMap((s) => {
      const part = analysis!.parts[s.part];
      const name = part.kind === "span" ? `deschidere ${analysis!.parts.filter((p) => p.kind === "span").indexOf(part) + 1}` : "consolă";
      return s.checks.map((c) => ({ ...c, title: `${c.title.replace(/ \(predominantă: .*\)/, "")} · ${name}` }));
    });
    return [
      { title: combo ? `SLU · ${combo.combination.name} · x = ${fmtNum(combo.governing_x)} m` : "SLU", checks: uls },
      { title: "SLS · săgeți", checks: sls },
    ];
  });

  // punctele N–M: stația determinantă a fiecărei combinații cu aceeași durată ca cea afișată
  const nmData = $derived.by(() => {
    if (!analysis || !combo) return null;
    const dur = combo.combination.duration;
    const same = analysis.combos.map((c, i) => ({ c, i })).filter(({ c }) => c.combination.duration === dur);
    return {
      duration: dur,
      points: same.map(({ c, i }) => ({ n: c.governing_n, m: c.governing_m, label: c.combination.name, main: i === selectedCombo })),
      trajectory: combo.diagrams.flat().map((p) => ({ n: p.n, m: p.m })),
      note: same.length < analysis.combos.length ? `Sunt arătate combinațiile cu aceeași durată ca cea afișată (${same.length} din ${analysis.combos.length}); alege altă combinație ca să vezi celelalte durate.` : "",
    };
  });

  const sectionText = $derived(
    el ? `${el.beam.member.material} · ${el.beam.member.section.b}×${el.beam.member.section.h} mm · cls. serviciu ${el.beam.member.service_class.slice(2)}${el.beam.tributary_width ? ` · interax ${fmtNum(el.beam.tributary_width)} m` : ""}` : "",
  );

  async function onImport(e: Event) {
    const f = (e.currentTarget as HTMLInputElement).files?.[0];
    if (!f) return;
    try {
      await importProject(f);
    } catch (err) {
      alert(String(err));
    }
  }
</script>

<div class="app">
  <header class="topbar">
    <div class="brand">
      <svg width="26" height="26" viewBox="0 0 24 24" fill="none" stroke="#8a5a2b" stroke-width="2" aria-hidden="true"><path d="M3 20 12 4l9 16"></path><path d="M7 13h10"></path></svg>
      <strong>WoodCalc</strong>
      <input class="project-name" aria-label="Nume proiect" bind:value={store.project.name} />
    </div>
    {#if el && !store.buildingOpen && store.selectedRoof === null && store.selectedTruss === null && store.selectedJoint === null && store.selectedWall === null && store.selectedFloor === null}
      <div role="group" aria-label="Mod de calcul" class="segmented">
        <button class:active={el.mode === "loads"} aria-pressed={el.mode === "loads"} onclick={() => (el.mode = "loads")}>Încărcări + combinații CR 0</button>
        <button class:active={el.mode === "direct"} aria-pressed={el.mode === "direct"} onclick={() => (el.mode = "direct")}>Eforturi directe</button>
      </div>
    {/if}
    <div class="spacer"></div>
    <span class="muted small version" title="Versiunea instalată">
      {#if updateState.current}v{updateState.current}{/if}
      <button class="link small" disabled={updateState.checking} onclick={() => checkForUpdate(true)}>
        {updateState.checking ? "se caută…" : "Caută actualizări"}
      </button>
      {#if updateState.message}<span role="status">{updateState.message}</span>{/if}
    </span>
    <button class="outline" onclick={() => (store.settingsOpen = true)}>Setări</button>
    <button class="outline" onclick={() => (store.loadsOpen = true)}>Încărcări proiect</button>
    <button class="outline" onclick={() => (store.seismicOpen = true)}>Seism global</button>
    <button class="outline" onclick={() => recalc()}>Recalculează</button>
    <button class="outline" onclick={() => fileInput?.click()}>Deschide</button>
    <input bind:this={fileInput} type="file" accept=".json" hidden onchange={onImport} />
    <button class="outline" onclick={() => (store.reportOpen = true)}>Breviar PDF</button>
    <button class="dark" onclick={exportProject}>Salvează proiect</button>
  </header>

  <ProjectLoads />
  <BuildingSeismic />
  <SettingsDialog />
  <ReportDialog />

  {#if updateState.available}
    <div class="banner update" role="status">
      {#if updateState.progress !== null}
        Se descarcă versiunea {updateState.available.version}… {Math.round((updateState.progress ?? 0) * 100)}%
      {:else}
        Versiune nouă disponibilă: <strong>{updateState.available.version}</strong> (ai {updateState.available.currentVersion}).
        <button class="dark small" onclick={installUpdate}>Actualizează și repornește</button>
        <button class="ghost small" onclick={() => (updateState.available = null)}>Mai târziu</button>
      {/if}
      {#if updateState.error}<span class="bad"> {updateState.error}</span>{/if}
    </div>
  {/if}

  {#if backendError}<div class="banner">{backendError}</div>{/if}

  <div class="panes">
    <Sidebar />

    {#if store.buildingOpen}
      <BuildingView />
    {:else if store.selectedFloor !== null}
      <FloorView {materials} />
    {:else if store.selectedWall !== null}
      <WallView {materials} />
    {:else if store.selectedJoint !== null}
      {#if store.project.joints[store.selectedJoint]?.node}<NodeView {materials} />{:else if store.project.joints[store.selectedJoint]?.shoe}<ShoeView {materials} />{:else if store.project.joints[store.selectedJoint]?.assembly}<AssemblyView {materials} />{:else if store.project.joints[store.selectedJoint]?.connector}<ConnectorView {materials} />{:else}<JointView {materials} />{/if}
    {:else if store.selectedTruss !== null}
      <TrussView {materials} />
    {:else if store.selectedRoof !== null}
      <RoofView {materials} />
    {:else}
    <main class="center">
      {#if el}
        {#if store.project.building?.beams?.some((x) => x.element === el.id)}
          <button class="link back" onclick={() => { store.selected = -1; store.buildingOpen = true; }}>← Înapoi la planul clădirii (încărcările grinzii vin din plan)</button>
        {/if}
        <div class="title-row">
          <h1>{el.beam.name}</h1>
          <span class="muted">{sectionText}</span>
        </div>

        {#if el.mode === "direct"}
          <DirectPanel bind:el={store.project.elements[store.selected]} actions={store.project.actions} {materials} bind:checks={directChecks} />
        {:else}
          <div role="tablist" class="tabs">
            <button role="tab" aria-selected={tab === "diagrams"} class:active={tab === "diagrams"} onclick={() => (tab = "diagrams")}>Schemă și diagrame</button>
            <button role="tab" aria-selected={tab === "data"} class:active={tab === "data"} onclick={() => (tab = "data")}>Date element</button>
            <button role="tab" aria-selected={tab === "nm"} class:active={tab === "nm"} onclick={() => (tab = "nm")}>Interacțiune N–M</button>
            <button role="tab" aria-selected={tab === "combos"} class:active={tab === "combos"} onclick={() => (tab = "combos")}>Combinații ({analysis?.combos.length ?? 0})</button>
          </div>

          {#if analysisError}<p class="bad">{analysisError}</p>{/if}

          {#if tab === "data"}
            <ElementData bind:element={store.project.elements[store.selected].beam} actions={store.project.actions} {materials} snow={analysis?.snow ?? []} wind={analysis?.wind ?? null} seismic={analysis?.seismic ?? null} deck={analysis?.deck ?? null} />
          {:else if !analysis}
            <p class="muted">Se calculează…</p>
          {:else if tab === "diagrams"}
            <figure class="panel">
              <figcaption class="muted small">
                Schemă statică · panta {el.beam.beam.slope_deg}° · greutate proprie {fmtNum(analysis.self_weight, 3)} kN/m
                {#if combo} · combinația {combo.combination.name}{/if}
              </figcaption>
              <BeamScheme element={el.beam} parts={analysis.parts} supportX={analysis.support_x} actions={store.project.actions} snow={analysis.snow} wind={analysis.wind} />
            </figure>
            {#if combo}
              <div class="combo-pick">
                <label><span>Combinația afișată</span>
                  <select bind:value={selectedCombo}>
                    {#each analysis.combos as c, i}<option value={i}>{c.combination.name}{i === analysis.governing ? " ★ determinantă" : ""}</option>{/each}
                  </select>
                </label>
                <div class="reactions mono small">
                  {#each combo.reactions as r, i}<span>R{i + 1} = {fmtNum(r.fz)} kN</span>{/each}
                </div>
              </div>
              <div class="diagrams">
                <Diagram title="M" unit="kNm" invert color="#1d5fa8" fill="#dde9f7" {total} supports={analysis.support_x}
                  series={combo.diagrams.map((d) => d.map((p) => ({ x: p.x, y: p.m })))} />
                <Diagram title="V" unit="kN" color="#b85c1a" fill="#fde7d6" {total} supports={analysis.support_x}
                  series={combo.diagrams.map((d) => d.map((p) => ({ x: p.x, y: p.v })))} />
                <Diagram title="N" unit="kN" color="#5a3f99" fill="#e8e3f3" {total} supports={analysis.support_x}
                  series={combo.diagrams.map((d) => d.map((p) => ({ x: p.x, y: p.n })))} />
                <Diagram title="w_net,fin" unit="mm" invert color="#2e7d4f" fill="#dcefe3" {total} supports={analysis.support_x}
                  series={analysis.sls.map((s) => s.curve.map((p) => ({ x: p.x, y: p.w_fin })))} />
              </div>
            {/if}
          {:else if tab === "nm"}
            {#if nmData}
              <div class="combo-pick">
                <label><span>Combinația afișată</span>
                  <select bind:value={selectedCombo}>
                    {#each analysis.combos as c, i}<option value={i}>{c.combination.name}{i === analysis.governing ? " ★ determinantă" : ""}</option>{/each}
                  </select>
                </label>
              </div>
              <NmPanel member={el.beam.member} duration={nmData.duration} points={nmData.points} trajectory={nmData.trajectory} note={nmData.note} />
            {/if}
          {:else}
            <CombosTable combos={analysis.combos} governing={analysis.governing} bind:selected={selectedCombo} />
          {/if}
        {/if}
      {/if}
    </main>

    <ChecksPanel {groups} />
    {/if}
  </div>
</div>
