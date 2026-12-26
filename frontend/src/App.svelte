<script lang="ts">
  import Tabs from "./lib/ui/Tabs.svelte";
  import { expandable } from "./lib/ui/expandable";
  import { onMount, untrack } from "svelte";
  import { analyzeBeam, listMaterials } from "./lib/api";
  import BeamScheme from "./lib/element/BeamScheme.svelte";
  import ChecksPanel from "./lib/element/ChecksPanel.svelte";
  import CombosTable from "./lib/element/CombosTable.svelte";
  import Diagram from "./lib/element/Diagram.svelte";
  import NmPanel from "./lib/element/NmPanel.svelte";
  import DirectPanel from "./lib/element/DirectPanel.svelte";
  import ElementData from "./lib/element/ElementData.svelte";
  import { openProject, persist, store, seismicSite } from "./lib/project.svelte";
  import ProjectDialog from "./lib/app/ProjectDialog.svelte";
  import Crumb from "./lib/ui/Crumb.svelte";
  import BusyPill from "./lib/ui/BusyPill.svelte";
  import SettingsDialog from "./lib/app/SettingsDialog.svelte";
  import { captureView } from "./lib/report/capture";
  import RoofView from "./lib/roof/RoofView.svelte";
  import TrussView from "./lib/truss/TrussView.svelte";
  import FoundationView from "./lib/foundation/FoundationView.svelte";
  import JointView from "./lib/joints/JointView.svelte";
  import ConnectorView from "./lib/joints/ConnectorView.svelte";
  import NotchView from "./lib/joints/NotchView.svelte";
  import SeatView from "./lib/joints/SeatView.svelte";
  import WallView from "./lib/wall/WallView.svelte";
  import FloorView from "./lib/floor/FloorView.svelte";
  import { syncLinkedStructures } from "./lib/structure/structureLink";
  import Sidebar from "./lib/app/Sidebar.svelte";
  import { checkForUpdate, installUpdate, updateState } from "./lib/app/updater.svelte";
  import FileMenu from "./lib/app/FileMenu.svelte";
  import UnsavedDialog from "./lib/app/UnsavedDialog.svelte";
  import StartFiles from "./lib/app/StartFiles.svelte";
  import { baseName, file, fileKey, projectChanged, projectTexts, syncWindow } from "./lib/app/files.svelte";
  import { history, historyKey, redo, undo } from "./lib/app/history.svelte";
  import { layout, ui } from "./lib/ui.svelte";
  import { autoRecalc } from "./lib/ui/recalc.svelte";
  import { projectActions } from "./lib/util";
  import ModelIcon from "./lib/model/Icon.svelte";
  import { fireName, fmtNum, type BeamAnalysis, type CheckResult, type MaterialEntry } from "./lib/types";

  let materials: MaterialEntry[] = $state([]);
  let backendError = $state("");
  let analysis = $state<BeamAnalysis | null>(null);
  let analysisError = $state("");
  let selectedCombo = $state<number | null>(null);
  let tab: "diagrams" | "data" | "combos" | "nm" = $state("diagrams");
  let directChecks: CheckResult[] = $state([]);
  let directFire: { title: string; checks: CheckResult[] } | null = $state(null);

  const el = $derived(store.view.kind === "element" ? store.project.elements[store.view.index] : undefined);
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

  // Paginile cu vedere 3D, breviarul și exporturile sunt bucăți separate ale aplicației:
  // se încarcă la prima deschidere, nu la pornire. Ferestrele rămân apoi montate, ca
  // opțiunile alese în ele să se păstreze între deschideri.
  const pages = {
    building: () => import("./lib/building/BuildingView.svelte"),
    structure: () => import("./lib/structure/StructureView.svelte"),
    node: () => import("./lib/nodes/NodeView.svelte"),
    shoe: () => import("./lib/nodes/ShoeView.svelte"),
    assembly: () => import("./lib/nodes/AssemblyView.svelte"),
    report: () => import("./lib/report/ReportDialog.svelte"),
    export: () => import("./lib/export/ExportDialog.svelte"),
  };
  let reportUsed = $state(false);
  let exportUsed = $state(false);
  $effect(() => {
    if (store.reportOpen) reportUsed = true;
    if (store.exportOpen) exportUsed = true;
  });

  // Imaginea vederii 3D pentru breviar
  let shot = $state<{ ok: boolean; text: string } | null>(null);
  let shotTimer: ReturnType<typeof setTimeout> | undefined;
  function takeShot() {
    shot = captureView();
    clearTimeout(shotTimer);
    shotTimer = setTimeout(() => (shot = null), 6000);
  }

  // La fiecare schimbare a proiectului: pasul de anulare, starea „nesalvat”, copia de siguranță
  // de pe disc și salvarea automată din memoria aplicației. Imaginile breviarului sunt mari și
  // se urmăresc separat, ca să nu fie copiate în fiecare pas de anulare.
  let persistTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const texts = projectTexts();
    untrack(() => projectChanged(texts));
    clearTimeout(persistTimer);
    persistTimer = setTimeout(persist, 400);
  });
  $effect(() => syncWindow(store.project.name));

  function onKey(e: KeyboardEvent) {
    if (!fileKey(e)) historyKey(e);
  }

  // lista deschisă peste model se închide când se alege alt element
  $effect(() => { store.view.kind; store.view.index; layout.tree = false; });

  // Structurile 3D legate de o șarpantă / fermă: se refac când se schimbă sursa (dacă n-au fost editate)
  let linkTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const p = store.project;
    JSON.stringify([p.roofs, p.trusses, p.actions, p.snow, p.wind, p.building, (p.structures ?? []).map((s) => s.spec.source)]);
    clearTimeout(linkTimer);
    linkTimer = setTimeout(() => syncLinkedStructures(p), 600);
  });

  // Recalcul automat (cu întârziere) la orice schimbare a elementului sau a acțiunilor
  const calc = autoRecalc({
    key: () => (el && el.mode === "loads" ? JSON.stringify([el.beam, store.project.actions, store.project.snow, store.project.wind, store.project.seismic]) : null),
    // la schimbarea elementului selectat, golim rezultatele vechi
    reset: () => {
      analysis = null;
      directChecks = [];
      directFire = null;
    },
    run: async (stale) => {
      const current = el!;
      try {
        const r = await analyzeBeam($state.snapshot(current.beam), projectActions(store.project), $state.snapshot(store.project.snow), $state.snapshot(store.project.wind), seismicSite(store.project));
        if (stale()) return;
        analysis = r;
        analysisError = "";
        selectedCombo = r.governing;
        current.lastUtil = r.max_utilization;
      } catch (e) {
        if (stale()) return;
        analysis = null;
        analysisError = String(e);
      }
    },
  });

  const groups = $derived.by(() => {
    if (!el) return [];
    if (el.mode === "direct") return [{ title: "SLU", checks: directChecks }, ...(directFire ? [directFire] : [])];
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
      ...(analysis.fire ? [{ title: `Foc ${fireName(analysis.fire.design)} · ${analysis.fire.combination.name} · x = ${fmtNum(analysis.fire.governing_x)} m`, checks: analysis.fire.report.report.checks }] : []),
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

</script>

<svelte:window onkeydown={onKey} />

<div class="app" class:modeling={layout.modeling} style:--side-w="{ui.sideW}px" style:--checks-w="{ui.checksW}px">
  <header class="topbar">
    <div class="brand">
      <svg width="26" height="26" viewBox="0 0 24 24" fill="none" stroke="#8a5a2b" stroke-width="2" aria-hidden="true"><path d="M3 20 12 4l9 16"></path><path d="M7 13h10"></path></svg>
      {#if !layout.modeling}
        <strong>WoodCalc</strong>
        <input class="project-name" aria-label="Nume proiect" bind:value={store.project.name} />
        {#if file.note}<span class="muted small file-state" role="status">{file.note}</span>
        {:else if file.dirty}<span class="file-state unsaved" title="Modificări nesalvate{file.path ? ` în ${file.path}` : ""} (Ctrl+S)">● nesalvat</span>
        {:else if file.path}<span class="muted small file-state" title={file.path}>{baseName(file.path)}</span>{/if}
      {/if}
    </div>
    <div id="mode-slot"></div>
    <FileMenu onrecalc={calc.now} />
    {#if store.view.kind !== "structure"}
      <div class="history" role="group" aria-label="Anulare">
        <button class="outline icon" aria-label="Anulează" title="Anulează ultima modificare (Ctrl+Z)" disabled={!history.undo} onclick={undo}><ModelIcon name="undo" size={16} /></button>
        <button class="outline icon" aria-label="Reface" title="Reface modificarea anulată (Ctrl+Y)" disabled={!history.redo} onclick={redo}><ModelIcon name="redo" size={16} /></button>
      </div>
    {/if}
    <button class="outline" onclick={() => openProject("loads")}>Date proiect</button>
    <div class="spacer"></div>
    {#if updateState.current && !layout.modeling}<span class="muted small version" title="Versiunea instalată">v{updateState.current}</span>{/if}
    <button class="outline icon" aria-label="Setări" title="Setări" onclick={() => (store.settingsOpen = true)}>
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><circle cx="12" cy="12" r="3"></circle><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z"></path></svg>
    </button>
    {#if store.view.kind === "structure" || store.view.kind === "building"}
      <button class="outline" title="Pune vederea 3D de acum, așa cum o vezi, în breviarul de calcul" class:icon={layout.modeling} aria-label="Imagine în breviar" onclick={takeShot}>{#if layout.modeling}<ModelIcon name="camera" size={18} />{:else}Imagine în breviar{/if}</button>
    {/if}
    <button class="outline" onclick={() => (store.exportOpen = true)}>Extras și planșe</button>
    <button class="dark" onclick={() => (store.reportOpen = true)}>Breviar PDF</button>
  </header>

  {#if shot}<div class="shot" class:bad={!shot.ok} role="status">{shot.text}</div>{/if}

  {#if file.error}<div class="banner" role="alert">{file.error} <button class="ghost small" onclick={() => (file.error = "")}>Închide</button></div>{/if}

  <BusyPill />
  <UnsavedDialog />
  <ProjectDialog />
  <SettingsDialog />
  {#if reportUsed}{#await pages.report() then { default: ReportDialog }}<ReportDialog />{/await}{/if}
  {#if exportUsed}{#await pages.export() then { default: ExportDialog }}<ExportDialog />{/await}{/if}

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
    {#if !layout.modeling}<Sidebar />
    {:else if layout.tree}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="tree-back" onpointerdown={() => (layout.tree = false)}></div>
      <div class="tree-drawer"><Sidebar /></div>
    {/if}

    {#if store.view.kind === "building"}
      {#await pages.building() then { default: BuildingView }}<BuildingView />{/await}
    {:else if store.view.kind === "structure"}
      {#await pages.structure() then { default: StructureView }}<StructureView {materials} />{/await}
    {:else if store.view.kind === "floor"}
      <FloorView {materials} />
    {:else if store.view.kind === "wall"}
      <WallView {materials} />
    {:else if store.view.kind === "joint"}
      {@const j = store.project.joints[store.view.index]}
      {#if j?.foundation}<FoundationView />{:else if j?.notch}<NotchView {materials} />{:else if j?.seat}<SeatView {materials} />{:else if j?.node}{#await pages.node() then { default: NodeView }}<NodeView {materials} />{/await}{:else if j?.shoe}{#await pages.shoe() then { default: ShoeView }}<ShoeView {materials} />{/await}{:else if j?.assembly}{#await pages.assembly() then { default: AssemblyView }}<AssemblyView {materials} />{/await}{:else if j?.connector}<ConnectorView {materials} />{:else}<JointView {materials} />{/if}
    {:else if store.view.kind === "truss"}
      <TrussView {materials} />
    {:else if store.view.kind === "roof"}
      <RoofView {materials} />
    {:else}
    <main class="center">
      {#if el}
        <Crumb />
        <div class="title-row">
          <h1>{el.beam.name}</h1>
          <span class="muted">{sectionText}</span>
        </div>
        <div role="group" aria-label="Mod de calcul" class="segmented mode">
          <button class:active={el.mode === "loads"} aria-pressed={el.mode === "loads"} onclick={() => (el.mode = "loads")}>Încărcări + combinații CR 0</button>
          <button class:active={el.mode === "direct"} aria-pressed={el.mode === "direct"} onclick={() => (el.mode = "direct")}>Eforturi directe</button>
        </div>

        {#if el.mode === "direct"}
          <DirectPanel bind:el={store.project.elements[store.view.index]} actions={store.project.actions} {materials} bind:checks={directChecks} bind:fireGroup={directFire} />
        {:else}
          <Tabs bind:value={tab} tabs={[{ id: "diagrams", label: "Rezultate" }, { id: "data", label: "Date" }, { id: "nm", label: "Interacțiune N–M" }, { id: "combos", label: `Combinații (${analysis?.combos.length ?? 0})` }]} />

          {#if analysisError}<p class="bad">{analysisError}</p>{/if}

          {#if tab === "data"}
            <ElementData bind:element={store.project.elements[store.view.index].beam} actions={store.project.actions} {materials} snow={analysis?.snow ?? []} wind={analysis?.wind ?? null} seismic={analysis?.seismic ?? null} deck={analysis?.deck ?? null} fire={analysis?.fire ?? null} wallWind={analysis?.wall_wind ?? null} snowDrift={analysis?.snow_drift ?? null} />
          {:else if !analysis}
            <p class="muted">Se calculează…</p>
          {:else if tab === "diagrams"}
            <figure class="panel" use:expandable>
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
      {:else}
        <div class="empty-start">
          <h1>{store.project.name}</h1>
          <p class="muted">Proiectul e gol. Adaugă un element cu „+” la categoria lui din stânga (căprior sau grindă, șarpantă, fermă, perete, planșeu, îmbinare), desenează clădirea în „Plan pe niveluri”, sau deschide un proiect din „Fișier”.</p>
          <p class="muted small">Zăpada, vântul, seismul și acțiunile se dau o dată, în „Date proiect”.</p>
          <StartFiles />
        </div>
      {/if}
    </main>

    <ChecksPanel {groups} />
    {/if}
  </div>
</div>

<style>
  #mode-slot { display: contents; }
  .file-state { white-space: nowrap; max-width: 220px; overflow: hidden; text-overflow: ellipsis; }
  .file-state.unsaved { font-size: 12px; color: #8a5a00; }
  .history { display: flex; gap: 4px; }
  .history button:disabled { opacity: .4; }
  .modeling .spacer { display: none; }
  .tree-back { position: absolute; inset: 0; z-index: 48; }
  .tree-drawer { position: absolute; top: 0; bottom: 0; left: 0; z-index: 49; display: flex; overflow-y: auto; background: var(--panel); box-shadow: 8px 0 24px rgba(20, 40, 60, .16); }
  .shot { position: fixed; z-index: 40; top: 62px; right: 16px; max-width: 380px; background: #fff; border: 1px solid var(--line, #ddd); border-left: 4px solid var(--ok-bar, #2e7d4f); border-radius: 8px; padding: 10px 14px; font-size: 13px; box-shadow: 0 6px 20px rgb(0 0 0 / 0.14); }
  .shot.bad { border-left-color: var(--warn-bar, #c98a00); color: inherit; }
</style>
