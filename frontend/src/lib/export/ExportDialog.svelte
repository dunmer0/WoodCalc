<script lang="ts">
  // Fereastra „Extras și planșe”: ce elemente intră și de câte ori, extrasul de materiale (Excel),
  // planșele (PDF prin tipărire, DXF) și modelul IFC. Toate pleacă din aceleași piese.
  import { orElse } from "../invoke";
  import { analyzeRoof } from "../api";
  import { snap } from "../util";
  import { seismicSite, store, type Project } from "../project.svelte";
  import { fmtNum } from "../types";
  import { countOf, collect, exportModel, type Collected } from "./collect";
  import { jointDetails } from "./details";
  import { logoBitmap } from "./logo";
  import SheetView from "./SheetView.svelte";
  import { sheetGroups } from "./sheets";
  import TitleBlockDialog from "./TitleBlockDialog.svelte";
  import { settings } from "../report/settings.svelte";
  import { defaultExportOptions, exportDxf, exportIfc, exportSheets, exportTakeoff, exportXlsx, type Detail, type HardwareKind, type IfcSchema, type Paper, type Sheet, type SheetsRequest, type SourceKind, type Takeoff } from "./types";

  const KINDS: Record<SourceKind, string> = { structure: "Structuri 3D", roof: "Șarpante", truss: "Ferme", wall: "Pereți", floor: "Planșee", beam: "Grinzi și căpriori", joint: "Îmbinări" };
  const HW: Record<HardwareKind, string> = { connector: "Conectori și profile", plate: "Plăci", fastener: "Cuie, șuruburi, buloane", anchor: "Ancore în beton" };
  const SCALES = [10, 20, 25, 50, 75, 100, 200];

  let tab = $state<"takeoff" | "sheets" | "ifc">("takeoff");
  let all = $state.raw<Collected[]>([]);
  let takeoff = $state.raw<Takeoff | null>(null);
  let sheets = $state.raw<Sheet[]>([]);
  let request: SheetsRequest | null = null;
  let busy = $state(false);
  let error = $state("");
  let saved = $state("");
  let titleOpen = $state(false);

  const o = $derived(store.project.export);
  const kinds = $derived((Object.keys(KINDS) as SourceKind[]).filter((k) => all.some((s) => s.kind === k)));
  const notes = $derived(all.filter((s) => o && !s.error && s.notes.length && countOf(s, o) > 0));
  const n2 = (x: number, d = 2) => fmtNum(x, d);

  $effect(() => {
    if (store.exportOpen && !store.project.export) store.project.export = defaultExportOptions();
  });

  // piesele: o dată la deschidere (proiectul nu se schimbă cât fereastra e deschisă)
  let was = false;
  $effect(() => {
    const open = store.exportOpen;
    if (open && !was) { saved = ""; load(); }
    was = open;
  });
  async function load() {
    busy = true; error = ""; all = []; takeoff = null; sheets = []; details = null;
    try { all = await collect(snap(store.project) as Project); } catch (e) { error = String(e); }
    busy = false;
  }

  // extrasul și planșele, la orice schimbare a opțiunilor
  let timer: ReturnType<typeof setTimeout> | undefined;
  let gen = 0;
  $effect(() => {
    if (!store.exportOpen || !o || !all.length) return;
    const opt = snap(o), t = tab, block = snap(settings.value.title_block), logo = settings.value.logo;
    clearTimeout(timer);
    timer = setTimeout(async () => {
      const my = ++gen;
      busy = true;
      try {
        const model = exportModel(store.project, all, opt);
        if (t !== "sheets") {
          const r = await exportTakeoff(model);
          if (my === gen) takeoff = r;
        } else {
          const dets = opt.details ? await loadDetails(all.filter((s) => countOf(s, opt) > 0)) : [];
          const req: SheetsRequest = { model, groups: sheetGroups(all, (s) => countOf(s, opt), opt), paper: opt.paper, scale: opt.scale, details: dets, title_block: block, logo: await logoBitmap(logo) };
          const r = await exportSheets(req);
          if (my === gen) { request = req; sheets = r; }
        }
        if (my === gen) error = "";
      } catch (e) {
        if (my === gen) error = String(e);
      }
      if (my === gen) busy = false;
    }, 150);
  });

  // detaliile se calculează o dată pentru aceleași surse
  let details: { key: string; list: Detail[] } | null = null;
  async function loadDetails(on: Collected[]): Promise<Detail[]> {
    const key = on.map((s) => s.id).join();
    if (details?.key === key) return details.list;
    const p = snap(store.project) as Project, ids = new Set(on.map((s) => s.id));
    // îmbinările șarpantelor; ancora de căprior are două laturi ale aceleiași piese: ajunge una
    const roofs = await Promise.all(p.roofs.filter((r) => ids.has(r.id) || p.structures?.some((s) => ids.has(s.id) && s.spec.source?.id === r.id)).map(async (r) => {
      const a = await analyzeRoof(r.roof, p.actions.map((x) => ({ ...x, exclusive_group: x.exclusive_group || null })), p.snow, p.wind, seismicSite(store.project)).catch(orElse(null));
      return (a?.joints ?? []).filter((j) => !j.name.endsWith("pe cosoroabă") && !j.name.endsWith("pe pană")).map((j) => ({ title: `${r.roof.name}: ${j.name}`, spec: j.spec }));
    }));
    const list = await jointDetails(p, ids, roofs.flat());
    details = { key, list };
    return list;
  }

  const setCount = (s: Collected, v: number) => {
    if (!o) return;
    const n = Math.max(0, Math.min(999, Math.round(v || 0)));
    if (n === s.proposed) delete o.counts[s.id];
    else o.counts[s.id] = n;
  };
  const setAll = (k: SourceKind, on: boolean) => { for (const s of all) if (s.kind === k && !s.error) setCount(s, on ? Math.max(1, s.proposed) : 0); };

  const fileName = (what: string, ext: string) => `${store.project.name || "Proiect"} - ${what}.${ext}`.replace(/[\\/:*?"<>|]/g, "-");
  function download(bytes: BlobPart, type: string, name: string) {
    const a = document.createElement("a");
    a.href = URL.createObjectURL(new Blob([bytes], { type }));
    a.download = name;
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 2000);
    saved = `S-a salvat „${name}” în dosarul de descărcări.`;
  }
  const run = (fn: () => Promise<void>) => async () => {
    saved = "";
    try { await fn(); error = ""; } catch (e) { error = String(e); }
  };
  const saveXlsx = run(async () => {
    const b = await exportXlsx(exportModel(store.project, all, snap(o!)));
    download(new Uint8Array(b), "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", fileName("Extras de materiale", "xlsx"));
  });
  const saveDxf = run(async () => {
    if (!request) return;
    // fiecare caracter e un octet (ANSI 1250)
    const s = await exportDxf(request);
    download(Uint8Array.from(s, (c) => c.charCodeAt(0)), "application/dxf", fileName("Planșe", "dxf"));
  });
  const saveIfc = run(async () => {
    const s = await exportIfc(exportModel(store.project, all, snap(o!)), o!.schema);
    download(s, "application/x-step", fileName("Structura de lemn", "ifc"));
  });
  function printPdf() {
    const old = document.title;
    document.title = fileName("Planșe", "pdf").replace(/\.pdf$/, "");
    window.print();
    setTimeout(() => (document.title = old), 1000);
  }
  const pageCss = $derived(o ? `@page { size: ${o.paper} landscape; margin: 0 }` : "");
  const wood = $derived(all.filter((s) => o && countOf(s, o) > 0 && s.parts.length));
  const pieces = $derived(wood.reduce((a, s) => a + s.parts.length * countOf(s, o!), 0));
</script>

<svelte:window onkeydown={(e) => { if (e.key === "Escape" && store.exportOpen && !titleOpen) store.exportOpen = false; }} />
<svelte:head>
  {#if store.exportOpen}{@html `<style id="export-page">${pageCss}</style>`}{/if}
</svelte:head>

{#if store.exportOpen && o}
  <div class="export-overlay" role="dialog" aria-label="Extras și planșe">
    <aside>
      <header>
        <h2>Extras și planșe</h2>
        <button class="small ghost" aria-label="Închide" onclick={() => (store.exportOpen = false)}>✕</button>
      </header>
      <div role="group" class="segmented" aria-label="Ce se exportă">
        <button class:active={tab === "takeoff"} aria-pressed={tab === "takeoff"} onclick={() => (tab = "takeoff")}>Extras</button>
        <button class:active={tab === "sheets"} aria-pressed={tab === "sheets"} onclick={() => (tab = "sheets")}>Planșe</button>
        <button class:active={tab === "ifc"} aria-pressed={tab === "ifc"} onclick={() => (tab = "ifc")}>IFC</button>
      </div>

      {#if tab === "takeoff"}
        <label class="row"><span>Pierderi la debitare [%]</span><input type="number" min="0" max="50" step="1" bind:value={o.waste} /></label>
        <button class="dark" disabled={busy || !takeoff} onclick={saveXlsx}>Salvează Excel</button>
      {:else if tab === "sheets"}
        <label class="row"><span>Format</span><select bind:value={o.paper}>{#each ["A4", "A3", "A2", "A1"] as Paper[] as x}<option value={x}>{x}</option>{/each}</select></label>
        <label class="row"><span>Scara</span><select bind:value={o.scale}><option value={null}>automat</option>{#each SCALES as x}<option value={x}>1:{x}</option>{/each}</select></label>
        <label class="inline"><input type="checkbox" bind:checked={o.table} /> Tabelul pieselor</label>
        <label class="inline"><input type="checkbox" bind:checked={o.axo} /> Axonometrii</label>
        <label class="inline"><input type="checkbox" bind:checked={o.details} /> Detalii de îmbinare</label>
        <button class="outline" onclick={() => (titleOpen = true)}>Cartușul și sigla…</button>
        <div class="actions">
          <button class="dark" disabled={busy || !sheets.length} onclick={printPdf}>Tipărește / PDF</button>
          <button class="outline" disabled={busy || !sheets.length} onclick={saveDxf}>Salvează DXF</button>
        </div>
        <p class="hint">În fereastra de tipărire alege „Salvează ca PDF”, formatul {o.paper} și scara 100%. În DXF desenul e la mărimea reală, în mm.</p>
      {:else}
        <label class="row"><span>Versiunea</span><select bind:value={o.schema}>{#each [["IFC4", "IFC4"], ["IFC2X3", "IFC2x3"]] as [IfcSchema, string][] as [v, l]}<option value={v}>{l}</option>{/each}</select></label>
        <button class="dark" disabled={busy || !pieces} onclick={saveIfc}>Salvează IFC</button>
        <p class="hint">Dacă programul în care îl deschizi nu citește IFC4, alege IFC2x3.</p>
      {/if}

      <fieldset>
        <legend>Bucăți din fiecare element</legend>
        {#each kinds as k}
          <div class="kind"><span>{KINDS[k]}</span><span><button class="link small" onclick={() => setAll(k, true)}>toate</button> <button class="link small" onclick={() => setAll(k, false)}>niciunul</button></span></div>
          {#each all.filter((s) => s.kind === k) as s (s.id)}
            <label class="src" class:off={countOf(s, o) === 0}>
              <span>{s.name}{#if s.storey && !s.name.includes(s.storey)}{" "}<small>· {s.storey}</small>{/if}{#if s.error}{" "}<small class="bad">· {s.error}</small>{/if}</span>
              <input type="number" min="0" step="1" disabled={!!s.error} value={countOf(s, o)} onchange={(e) => setCount(s, e.currentTarget.valueAsNumber)} aria-label="Bucăți: {s.name}" />
            </label>
          {/each}
        {/each}
      </fieldset>
    </aside>

    <main class="export-main">
      {#if error}<p class="msg bad" role="alert">{error}</p>{/if}
      {#if saved}<p class="msg" role="status">{saved}</p>{/if}
      {#if busy}<p class="msg muted">Se pregătesc piesele…</p>{/if}
      {#if !busy && !all.length}<p class="msg">Proiectul nu are elemente.</p>{/if}

      {#if tab === "takeoff" && takeoff}
        <div class="card">
          <div class="totals">
            <div><b>{n2(takeoff.volume)} m³</b><span>lemn, net</span></div>
            <div><b>{n2(takeoff.volume_order)} m³</b><span>de comandat (+{o.waste}%)</span></div>
            <div><b>{n2(takeoff.mass, 0)} kg</b><span>masa lemnului</span></div>
          </div>
          {#if takeoff.sections.length}
            <h3>Pe secțiuni</h3>
            <table class="tk"><thead><tr><th>Secțiune</th><th>Material</th><th class="num">Bucăți</th><th class="num">Lungime [m]</th><th class="num">Volum [m³]</th></tr></thead>
              <tbody>{#each takeoff.sections as r}<tr><td>{r.b}×{r.h}</td><td>{r.material}</td><td class="num">{r.count}</td><td class="num">{n2(r.length)}</td><td class="num">{n2(r.volume, 3)}</td></tr>{/each}</tbody></table>
            <h3>Lista de debitare</h3>
            <table class="tk"><thead><tr><th>Marca</th><th>Element</th><th>Secțiune</th><th class="num">Lungime [m]</th><th class="num">Bucăți</th><th>Tăieturi</th><th>Unde</th></tr></thead>
              <tbody>{#each takeoff.wood as r}<tr><td><b>{r.mark}</b></td><td>{r.group}</td><td>{r.b}×{r.h} {r.material}</td><td class="num">{n2(r.length)}</td><td class="num">{r.count}</td><td>{r.angles || "drept"}</td><td class="muted">{r.places.join(", ")}</td></tr>{/each}</tbody></table>
          {/if}
          {#if takeoff.panels.length}
            <h3>Plăci</h3>
            <table class="tk"><thead><tr><th>Placă</th><th class="num">Suprafață netă [m²]</th><th>Unde</th></tr></thead>
              <tbody>{#each takeoff.panels as r}<tr><td>{r.name}</td><td class="num">{n2(r.area)}</td><td class="muted">{r.places.join(", ")}</td></tr>{/each}</tbody></table>
          {/if}
          {#if takeoff.hardware.length}
            <h3>Feronerie</h3>
            <table class="tk"><thead><tr><th>Articol</th><th class="num">Bucăți</th><th class="num">Masa [kg]</th><th>Unde</th></tr></thead>
              <tbody>
                {#each Object.keys(HW) as HardwareKind[] as k}
                  {@const rows = takeoff.hardware.filter((h) => h.kind === k)}
                  {#if rows.length}<tr class="grp"><td colspan="4">{HW[k]}</td></tr>{/if}
                  {#each rows as r}<tr><td>{r.name}</td><td class="num">{n2(r.count, 0)}</td><td class="num">{r.mass === null ? "–" : n2(r.mass, 1)}</td><td class="muted">{r.places.join(", ")}</td></tr>{/each}
                {/each}
              </tbody></table>
          {/if}
          {#if notes.length}
            <h3>De știut</h3>
            <ul>{#each notes as s}<li><b>{s.name}</b>: {s.notes.join("; ")}.</li>{/each}</ul>
          {/if}
        </div>
      {:else if tab === "sheets"}
        {#if !busy && all.length && !sheets.length}<p class="msg">Niciun element ales nu are piese de desenat.</p>{/if}
        <div class="export-print">{#each sheets as s (s.number)}<div class="paper"><SheetView sheet={s} /></div>{/each}</div>
      {:else if tab === "ifc"}
        <div class="card">
          <div class="totals">
            <div><b>{pieces}</b><span>piese de lemn</span></div>
            <div><b>{new Set(wood.filter((s) => s.storey).map((s) => s.storey)).size}</b><span>niveluri</span></div>
          </div>
          <p>Fiecare piesă e un element IFC separat (grindă, stâlp, căprior, montant…), cu secțiunea, lungimea, capetele tăiate, materialul și aceeași marcă ca în extras și pe planșe. Pereții, planșeele și acoperișul din planul clădirii sunt la locul lor; elementele care nu sunt în plan sunt puse alături, în dreapta clădirii.</p>
          <p>Plăcile de OSB, tijele și piesele metalice nu sunt în IFC, doar în extras. Un element cu mai multe bucăți apare o singură dată.</p>
        </div>
      {/if}
    </main>
    <TitleBlockDialog bind:open={titleOpen} paper={o.paper} />
  </div>
{/if}

<style>
  .export-overlay { position: fixed; inset: 0; z-index: 50; display: flex; background: #e6e8eb; }
  aside { width: 330px; flex: none; background: #fff; border-right: 1px solid var(--line); padding: 16px; overflow: auto; display: flex; flex-direction: column; gap: 12px; }
  aside > * { flex: none; }
  aside header { display: flex; justify-content: space-between; align-items: center; }
  h2 { margin: 0; font-size: 18px; }
  h3 { margin: 22px 0 6px; font-size: 14px; }
  .row { display: flex; flex-direction: row; justify-content: space-between; align-items: center; gap: 10px; font-size: 13px; }
  .row input, .row select { width: 110px; }
  .inline { font-size: 13px; }
  aside input[type="checkbox"] { min-height: 0; }
  .actions { display: flex; gap: 8px; flex-wrap: wrap; }
  fieldset { display: flex; flex-direction: column; gap: 4px; }
  .kind { display: flex; justify-content: space-between; align-items: baseline; margin-top: 8px; font-size: 12px; font-weight: 600; color: var(--muted); }
  .src { display: flex; flex-direction: row; justify-content: space-between; align-items: center; gap: 8px; font-size: 13px; }
  .src input { width: 62px; flex: none; min-height: 28px; padding: 2px 6px; }
  .src.off span { color: var(--muted); }
  .export-main { flex: 1; overflow: auto; padding: 24px; }
  .msg { margin: 0 auto 12px; max-width: 1100px; background: #fff8e6; padding: 8px 12px; border-radius: 6px; font-size: 13px; }
  .card { max-width: 1100px; margin: 0 auto; background: #fff; padding: 20px 24px; border-radius: 8px; font-size: 13px; }
  .totals { display: flex; gap: 36px; flex-wrap: wrap; }
  .totals div { display: flex; flex-direction: column; }
  .totals b { font-size: 22px; font-variant-numeric: tabular-nums; }
  .totals span { color: var(--muted); font-size: 12px; }
  .tk { width: 100%; border-collapse: collapse; }
  .tk th, .tk td { padding: 5px 8px; border-bottom: 1px solid var(--line); text-align: left; vertical-align: top; }
  .tk th { font-size: 12px; color: var(--muted); font-weight: 600; }
  .tk .num { text-align: right; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .tk .grp td { font-weight: 600; background: #f6f3ee; }
  ul { margin: 0; padding-left: 18px; }
  li { margin-bottom: 4px; }
  .export-print { display: flex; flex-direction: column; gap: 18px; max-width: 1200px; margin: 0 auto; }
  .paper { background: #fff; box-shadow: 0 2px 10px rgb(0 0 0 / .15); }

  @media print {
    :global(body > *:not(#app)), :global(#app > *:not(.app)), :global(.app:has(> .export-overlay) > *:not(.export-overlay)), .export-overlay > :global(dialog), aside, .export-main > :not(.export-print) { display: none !important; }
    :global(html), :global(body) { background: #fff !important; margin: 0 !important; }
    :global(.app:has(> .export-overlay)) { display: block !important; min-height: 0 !important; }
    .export-overlay, .export-main, .export-print { position: static !important; display: block !important; overflow: visible !important; padding: 0 !important; margin: 0 !important; max-width: none !important; background: #fff !important; }
    .paper { box-shadow: none !important; break-after: page; break-inside: avoid; overflow: hidden; }
    .paper:last-child { break-after: auto; }
  }
</style>
