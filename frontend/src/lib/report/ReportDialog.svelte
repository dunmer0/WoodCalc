<script lang="ts">
  // Fereastra breviarului: ce intră (elemente, capitole, nivel de detaliu), previzualizare și
  // salvarea ca PDF, Word sau HTML.
  import { invoke } from "@tauri-apps/api/core";
  import { listMaterials } from "../api";
  import { baseName, desktop } from "../app/files.svelte";
  import { reportToDocx } from "./docx";
  import { openProject, store } from "../project.svelte";
  import type { MaterialEntry } from "../types";
  import { KIND_LABELS, buildSections, reportItems, usedMaterials, type Section, type SectionKind } from "./build";
  import ReportDocument from "./ReportDocument.svelte";
  import { settings } from "./settings.svelte";
  import "./report.css";

  const p = $derived(store.project);
  const o = $derived(store.project.report);
  let sections = $state<Section[]>([]);
  let materials = $state<MaterialEntry[]>([]);
  let busy = $state(false);
  let error = $state("");
  let paper: HTMLDivElement | undefined = $state();

  const items = $derived(reportItems(p));
  const kinds = $derived((Object.keys(KIND_LABELS) as SectionKind[]).filter((k) => items.some((i) => i.kind === k)));
  const used = $derived(usedMaterials(p));

  // Recalcul la deschidere și la orice schimbare a proiectului sau a elementelor alese
  let timer: ReturnType<typeof setTimeout> | undefined;
  let gen = 0;
  $effect(() => {
    if (!store.reportOpen) return;
    const key = JSON.stringify([p.elements, p.roofs, p.trusses, p.structures, p.floors, p.joints, p.walls, p.actions, p.snow, p.wind, p.seismic, o.excluded]);
    void key;
    clearTimeout(timer);
    timer = setTimeout(run, 200);
  });
  async function run() {
    const my = ++gen;
    busy = true;
    try {
      if (!materials.length) materials = await listMaterials();
      const s = await buildSections($state.snapshot(store.project) as typeof store.project, { diagrams: true });
      if (my === gen) {
        sections = s;
        error = "";
      }
    } catch (e) {
      if (my === gen) error = String(e);
    } finally {
      if (my === gen) busy = false;
    }
  }

  function toggle(id: string, on: boolean) {
    const ex = new Set(o.excluded);
    if (on) ex.delete(id);
    else ex.add(id);
    o.excluded = [...ex];
  }
  function moveImage(i: number, d: number) {
    const l = o.images;
    if (!l || i + d < 0 || i + d >= l.length) return;
    [l[i], l[i + d]] = [l[i + d], l[i]];
  }
  const setAll = (on: boolean) => (o.excluded = on ? [] : items.map((i) => i.id));

  // Antetul și subsolul paginilor (CSS @page): firma, proiectul, numărul paginii
  const css = (s: string) => `"${s.replace(/\\/g, "\\\\").replace(/"/g, '\\"').replace(/\n/g, " ")}"`;
  const FOOTER = "Breviar de calcul · WoodCalc";
  const headLeft = $derived([settings.value.company, p.info.number ? `Proiect nr. ${p.info.number}` : "", p.info.phase ? `Faza ${p.info.phase}` : ""].filter(Boolean).join(" · "));
  const headRight = $derived(p.info.title || p.name);
  const pageCss = $derived.by(() => {
    const left = headLeft;
    const right = headRight;
    const box = (where: string, content: string, align = "left") => `@${where} { content: ${content}; font: 8pt Inter, "Segoe UI", Arial, sans-serif; color: #555; text-align: ${align}; vertical-align: bottom; }`;
    return `@page { size: A4; margin: 18mm 14mm 16mm 18mm;
      ${box("top-left", css(left))}
      ${box("top-right", css(right), "right")}
      ${box("bottom-left", css(FOOTER))}
      ${box("bottom-right", `"Pagina " counter(page) " din " counter(pages)`, "right")} }
      ${o.cover ? "@page :first { @top-left { content: none } @top-right { content: none } @bottom-left { content: none } @bottom-right { content: none } }" : ""}`;
  });

  /** Numele de fișier propus pentru breviar. */
  const fileName = $derived(`Breviar de calcul - ${p.info.number ? `${p.info.number} ` : ""}${p.name}`.replace(/[\\/:*?"<>|]/g, "-"));

  function printPdf() {
    const old = document.title;
    document.title = fileName;
    window.print();
    setTimeout(() => (document.title = old), 1000);
  }

  // Salvarea directă (doar în fereastra aplicației): ce se lucrează acum și cum s-a încheiat
  let saving = $state<"" | "pdf" | "docx">("");
  let saved = $state<{ ok: boolean; text: string } | null>(null);

  async function save(kind: "pdf" | "docx", write: () => Promise<string | null>) {
    saving = kind;
    saved = null;
    try {
      const path = await write();
      if (path) saved = { ok: true, text: `Salvat: ${baseName(path)}` };
    } catch (e) {
      saved = { ok: false, text: String(e) };
    } finally {
      saving = "";
    }
  }

  /** PDF scris direct în fișierul ales, fără fereastra de tipărire (pe Windows). */
  const savePdf = () => save("pdf", () => invoke<string | null>("report_pdf", { name: fileName }));

  /** Document Word: aceleași capitole, tabele și desene ca pe ecran. */
  const saveDocx = () =>
    save("docx", async () => {
      if (!paper) return null;
      const document = await reportToDocx(paper, { title: fileName, left: headLeft, right: headRight, footer: FOOTER, cover: o.cover });
      return invoke<string | null>("report_docx", { name: fileName, document });
    });

  /** Document HTML de sine stătător (stilurile aplicației + breviarul), de deschis în browser sau Word. */
  function saveHtml() {
    if (!paper) return;
    let styles = "";
    for (const sh of Array.from(document.styleSheets)) {
      try {
        styles += Array.from(sh.cssRules).map((r) => r.cssText).join("\n");
      } catch {
        /* foi de stil externe (fonturi) */
      }
    }
    const html = `<!doctype html><html lang="ro"><head><meta charset="utf-8"><title>${document.title}</title><style>${styles}\n${pageCss}\nbody{margin:0;background:#fff}.report-doc{max-width:180mm;margin:0 auto}</style></head><body>${paper.innerHTML}</body></html>`;
    const a = document.createElement("a");
    a.href = URL.createObjectURL(new Blob([html], { type: "text/html" }));
    a.download = `Breviar ${p.name || "proiect"}.html`;
    a.click();
    URL.revokeObjectURL(a.href);
  }
</script>

<svelte:head>
  {#if store.reportOpen}{@html `<style id="report-page">${pageCss}</style>`}{/if}
</svelte:head>

{#if store.reportOpen}
  <div class="report-overlay" role="dialog" aria-label="Breviar de calcul">
    <aside class="report-side">
      <header>
        <h2>Breviar de calcul</h2>
        <button class="small ghost" aria-label="Închide" onclick={() => (store.reportOpen = false)}>✕</button>
      </header>

      <fieldset>
        <legend>Nivel de detaliu</legend>
        <div role="group" class="segmented">
          <button class:active={o.level === "detailed"} aria-pressed={o.level === "detailed"} onclick={() => (o.level = "detailed")}>Detaliat</button>
          <button class:active={o.level === "summary"} aria-pressed={o.level === "summary"} onclick={() => (o.level = "summary")}>Sumar</button>
          <button class:active={o.level === "brief"} aria-pressed={o.level === "brief"} onclick={() => (o.level = "brief")}>Scurt</button>
        </div>
        <p class="hint">{o.level === "detailed" ? "Relațiile din EC5 cu valorile, rezistențele de calcul, diagramele, tabelele de bare și îmbinările complete." : o.level === "summary" ? "Datele de intrare, schema și utilizarea fiecărei verificări, fără valorile intermediare." : "Câte un tabel pe element: piesele, verificarea determinantă și utilizarea ei, fără scheme și diagrame."}</p>
      </fieldset>

      <fieldset>
        <legend>Capitole</legend>
        <label class="inline"><input type="checkbox" bind:checked={o.cover} /> Copertă cu firma și semnăturile</label>
        <label class="inline"><input type="checkbox" bind:checked={o.general} /> Date generale (norme, materiale, acțiuni)</label>
        <label class="inline"><input type="checkbox" bind:checked={o.summary} /> Sumarul verificărilor</label>
        <label class="inline"><input type="checkbox" bind:checked={o.diagrams} disabled={o.level === "brief"} /> Diagrame M / V / N / săgeată</label>
        <label class="inline"><input type="checkbox" bind:checked={o.joints} /> Îmbinări</label>
        <label class="inline"><input type="checkbox" bind:checked={o.combos} disabled={o.level !== "detailed"} /> Lista combinațiilor</label>
      </fieldset>

      <fieldset>
        <legend>Imagini 3D {#if o.images?.length}<span class="muted small">({o.images.filter((i) => i.on).length} din {o.images.length})</span>{/if}</legend>
        {#each o.images ?? [] as im, i (im.id)}
          <div class="img-row">
            <input type="checkbox" bind:checked={im.on} aria-label="În breviar: {im.caption}" />
            <img src={im.src} alt="" />
            <input type="text" bind:value={im.caption} aria-label="Titlul imaginii {i + 1}" />
            <button class="small ghost" disabled={i === 0} aria-label="Mai sus" title="Mai sus" onclick={() => moveImage(i, -1)}>↑</button>
            <button class="small ghost" aria-label="Șterge imaginea" title="Șterge" onclick={() => o.images?.splice(i, 1)}>✕</button>
          </div>
        {:else}
          <p class="hint">Deschide o structură 3D sau clădirea pe „3D”, așază vederea cum vrei și apasă „Imagine în breviar”, sus.</p>
        {/each}
      </fieldset>

      <fieldset>
        <legend>Elemente <span class="muted small">({items.length - o.excluded.filter((id) => items.some((i) => i.id === id)).length} din {items.length})</span></legend>
        <div class="sel-all">
          <button class="link small" onclick={() => setAll(true)}>toate</button>
          <button class="link small" onclick={() => setAll(false)}>niciunul</button>
        </div>
        {#each kinds as k}
          <p class="kind">{KIND_LABELS[k]}</p>
          {#each items.filter((i) => i.kind === k) as it}
            <label class="inline"><input type="checkbox" checked={!o.excluded.includes(it.id)} onchange={(e) => toggle(it.id, e.currentTarget.checked)} /> {it.name}</label>
          {/each}
        {/each}
      </fieldset>

      <p class="hint">
        Firma, proiectantul și logo-ul se completează în <button class="link small" onclick={() => (store.settingsOpen = true)}>Setări</button>,
        iar beneficiarul, numărul și faza proiectului în <button class="link small" onclick={() => openProject("info")}>Date proiect</button>.
      </p>

      <div class="actions">
        {#if desktop}
          <button class="dark" disabled={busy || !sections.length || !!saving} onclick={savePdf}>{saving === "pdf" ? "Se scrie PDF-ul…" : "Salvează PDF"}</button>
          <button class="outline" disabled={busy || !sections.length || !!saving} onclick={saveDocx}>{saving === "docx" ? "Se scrie documentul…" : "Salvează Word"}</button>
          <button class="outline" disabled={busy || !sections.length || !!saving} onclick={printPdf}>Tipărește…</button>
        {:else}
          <button class="dark" disabled={busy || !sections.length} onclick={printPdf}>Tipărește / salvează PDF</button>
        {/if}
        <button class="outline" disabled={busy || !sections.length || !!saving} onclick={saveHtml}>Salvează HTML</button>
      </div>
      {#if saved}<p class="hint" class:bad={!saved.ok} role="status">{saved.text}{#if !saved.ok} Poți folosi „Tipărește…” și alege acolo „Microsoft Print to PDF”.{/if}</p>{/if}
      {#if desktop}
        <p class="hint">PDF-ul are antetul cu firma și numerotarea paginilor. Documentul Word are aceleași capitole, tabele și desene și se poate edita; paginile se împart acolo după Word.</p>
      {:else}
        <p class="hint">În fereastra de tipărire alege „Microsoft Print to PDF” sau „Salvează ca PDF”. Antetul cu firma și numerotarea paginilor apar automat.</p>
      {/if}
    </aside>

    <div class="report-paper-wrap">
      {#if busy}<p class="status muted">Se calculează elementele…</p>{/if}
      {#if error}<p class="status bad">{error}</p>{/if}
      <div class="report-paper" bind:this={paper}>
        <ReportDocument project={p} {sections} settings={settings.value} {materials} {used} />
      </div>
    </div>
  </div>
{/if}

<style>
  .report-overlay { position: fixed; inset: 0; z-index: 50; display: flex; background: #e6e8eb; }
  .report-side { width: 320px; flex: none; background: #fff; border-right: 1px solid var(--line); padding: 16px; overflow: auto; display: flex; flex-direction: column; gap: 12px; }
  .report-side header { display: flex; justify-content: space-between; align-items: center; }
  .report-side h2 { margin: 0; font-size: 18px; }
  .report-side fieldset { min-width: 0; display: flex; flex-direction: column; gap: 6px; }
  .kind { margin: 6px 0 0; font-size: 11px; font-weight: 600; text-transform: uppercase; letter-spacing: .05em; color: var(--muted); }
  .report-side input[type="checkbox"] { min-height: 0; }
  .report-side label.inline { font-size: 13px; }
  .img-row { display: flex; align-items: center; gap: 6px; }
  .img-row img { width: 56px; height: 38px; object-fit: cover; border: 1px solid var(--line); border-radius: 4px; flex: none; }
  .img-row input[type="text"] { flex: 1; width: 0; min-width: 0; min-height: 30px; padding: 2px 6px; font-size: 13px; }
  .img-row button { padding: 2px 6px; }
  .sel-all { display: flex; gap: 12px; }
  .actions { display: flex; gap: 8px; flex-wrap: wrap; }
  .report-paper-wrap { flex: 1; overflow: auto; padding: 24px; position: relative; }
  .report-paper { width: 210mm; min-height: 297mm; margin: 0 auto; background: #fff; padding: 18mm 14mm 16mm 18mm; box-shadow: 0 2px 12px rgb(0 0 0 / .15); }
  .status { position: sticky; top: 0; margin: 0 auto 8px; width: 210mm; background: #fff8e6; padding: 6px 10px; border-radius: 6px; }
</style>
