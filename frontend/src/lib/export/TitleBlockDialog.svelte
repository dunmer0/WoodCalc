<script lang="ts">
  // Editorul cartușului: desenul e cel de pe planșe; clic pe o celulă și i se schimbă titlul,
  // conținutul, lățimea și rândul. Cartușul e al utilizatorului (Setări), nu al proiectului.
  import Modal from "../Modal.svelte";
  import { store } from "../project.svelte";
  import { readLogo, saveSettings, settings } from "../report/settings.svelte";
  import { exportInfo } from "./collect";
  import SheetView from "./SheetView.svelte";
  import { titlePreview, type Paper, type TitleBlock, type TitleCell, type TitlePreview } from "./types";

  let { open = $bindable(false), paper }: { open: boolean; paper: Paper } = $props();

  let view = $state.raw<TitlePreview | null>(null);
  let error = $state("");
  let sel = $state({ row: 0, cell: 0 });
  let content = $state<HTMLInputElement>();

  const snap = <T,>(x: T): T => JSON.parse(JSON.stringify(x));
  const block = $derived(settings.value.title_block ?? view?.block ?? null);
  const row = $derived(block?.rows[sel.row]);
  const cell = $derived(row?.cells[sel.cell]);

  let gen = 0;
  $effect(() => {
    if (!open) return;
    const b = snap(settings.value.title_block), my = ++gen;
    titlePreview(b, exportInfo(store.project), paper, !!settings.value.logo).then(
      (v) => { if (my === gen) { view = v; error = ""; } },
      (e) => { if (my === gen) error = String(e); },
    );
  });
  $effect(() => {
    JSON.stringify(settings.value.title_block);
    if (open) saveSettings();
  });

  /** Orice schimbare face din cartușul obișnuit unul propriu */
  function edit(fn: (b: TitleBlock) => void) {
    if (!block) return;
    const b = snap(block);
    fn(b);
    settings.value.title_block = b;
    sel.row = Math.max(0, Math.min(sel.row, b.rows.length - 1));
    sel.cell = Math.max(0, Math.min(sel.cell, (b.rows[sel.row]?.cells.length ?? 1) - 1));
  }
  const setCell = (c: Partial<TitleCell>) => edit((b) => Object.assign(b.rows[sel.row].cells[sel.cell], c));
  const num = (e: Event, lo: number, hi: number, fn: (v: number) => void) => {
    const v = (e.currentTarget as HTMLInputElement).valueAsNumber;
    if (Number.isFinite(v)) fn(Math.max(lo, Math.min(hi, v)));
  };
  const blank = (width = 1): TitleCell => ({ label: "Titlu", value: "", width, size: 3 });
  const swap = <T,>(a: T[], i: number, j: number) => { [a[i], a[j]] = [a[j], a[i]]; };

  function insert(key: string) {
    if (!cell) return;
    const v = cell.value, at = content?.selectionStart ?? v.length, end = content?.selectionEnd ?? at;
    setCell({ value: `${v.slice(0, at)}{${key}}${v.slice(end)}` });
    const pos = at + key.length + 2;
    requestAnimationFrame(() => { content?.focus(); content?.setSelectionRange(pos, pos); });
  }
  const addCell = () => { edit((b) => { const r = b.rows[sel.row]; const w = r.cells[sel.cell].width / 2; r.cells[sel.cell].width = w; r.cells.splice(sel.cell + 1, 0, blank(w)); }); sel.cell++; };
  const delCell = () => edit((b) => { const r = b.rows[sel.row]; if (r.cells.length > 1) r.cells.splice(sel.cell, 1); else if (b.rows.length > 1) b.rows.splice(sel.row, 1); });
  const moveCell = (d: number) => { edit((b) => swap(b.rows[sel.row].cells, sel.cell, sel.cell + d)); sel.cell += d; };
  const addRow = () => { edit((b) => b.rows.splice(sel.row + 1, 0, { height: 8, cells: [blank()] })); sel = { row: sel.row + 1, cell: 0 }; };
  const delRow = () => edit((b) => { if (b.rows.length > 1) b.rows.splice(sel.row, 1); });
  const moveRow = (d: number) => { edit((b) => swap(b.rows, sel.row, sel.row + d)); sel.row += d; };

  // lățimea celulei în mm: vecinele din rând își împart restul
  const placed = $derived(view?.cells.find((c) => c.row === sel.row && c.cell === sel.cell));
  function setWidth(mm: number) {
    edit((b) => {
      const mine = view?.cells.filter((c) => c.row === sel.row) ?? [], cells = b.rows[sel.row].cells;
      const total = mine.reduce((a, c) => a + c.w, 0), others = total - (mine[sel.cell]?.w ?? 0);
      if (cells.length < 2 || mine.length !== cells.length || others <= 0) return;
      const w = Math.min(mm, total - 5 * (cells.length - 1));
      cells.forEach((c, i) => (c.width = i === sel.cell ? w : (mine[i].w * (total - w)) / others));
    });
  }

  function preset(name: string) {
    const p = view?.presets.find((x) => x[0] === name);
    if (!p) return;
    // locul siglei apare odată cu imaginea
    settings.value.title_block = { ...snap(p[1]), logo: settings.value.logo ? p[1].logo || 32 : 0 };
    sel = { row: 0, cell: 0 };
  }
  async function onLogo(e: Event) {
    const f = (e.currentTarget as HTMLInputElement).files?.[0];
    if (!f) return;
    try {
      settings.value.logo = await readLogo(f);
      saveSettings();
      if (settings.value.title_block && !settings.value.title_block.logo) edit((b) => (b.logo = 32));
      error = "";
    } catch (err) {
      error = String(err);
    }
  }
</script>

<Modal bind:open title="Cartușul planșelor" width={920}>
  {#if error}<p class="bad" role="alert">{error}</p>{/if}
  {#if view && block}
    <p class="muted small">Clic pe o celulă ca să o schimbi. Cartușul rămâne același pentru toate proiectele de pe acest calculator.</p>
    <div class="preview">
      <SheetView sheet={view.sheet} />
      {#each view.cells as c (`${c.row}-${c.cell}`)}
        <button class="hit ghost" class:on={c.row === sel.row && c.cell === sel.cell} aria-label="Rândul {c.row + 1}, celula {c.cell + 1}" aria-pressed={c.row === sel.row && c.cell === sel.cell}
          style:left="{(100 * c.p[0]) / view.sheet.w}%" style:top="{100 - (100 * (c.p[1] + c.h)) / view.sheet.h}%" style:width="{(100 * c.w) / view.sheet.w}%" style:height="{(100 * c.h) / view.sheet.h}%"
          onclick={() => (sel = { row: c.row, cell: c.cell })}></button>
      {/each}
    </div>

    {#if row && cell}
      <fieldset>
        <legend>Celula aleasă</legend>
        <div class="line">
          <label class="grow"><span>Titlu</span><input value={cell.label} oninput={(e) => setCell({ label: e.currentTarget.value })} /></label>
          <label class="grow2"><span>Conținut</span><input bind:this={content} value={cell.value} oninput={(e) => setCell({ value: e.currentTarget.value })} placeholder="gol, de completat de mână" /></label>
          <label><span>Lățime [mm]</span><input type="number" min="5" step="1" disabled={row.cells.length < 2} value={placed ? Math.round(placed.w) : ""} onchange={(e) => num(e, 5, 800, setWidth)} /></label>
          <label><span>Text [mm]</span><input type="number" min="1" max="20" step="0.5" value={cell.size} onchange={(e) => num(e, 1, 20, (v) => setCell({ size: v }))} /></label>
        </div>
        <div class="chips"><span class="muted small">Pune în conținut:</span>{#each view.fields as [k, n]}<button class="small" onclick={() => insert(k)}>{n}</button>{/each}</div>
        <div class="tools">
          <button class="small" onclick={addCell}>+ celulă la dreapta</button>
          <button class="small" disabled={sel.cell === 0} onclick={() => moveCell(-1)}>← mută</button>
          <button class="small" disabled={sel.cell >= row.cells.length - 1} onclick={() => moveCell(1)}>mută →</button>
          <button class="small" disabled={row.cells.length < 2 && block.rows.length < 2} onclick={delCell}>Șterge celula</button>
        </div>
      </fieldset>
      <fieldset>
        <legend>Rândul ei</legend>
        <div class="tools">
          <label class="side"><span>Înălțime [mm]</span><input type="number" min="4" max="80" step="1" value={row.height} onchange={(e) => num(e, 4, 80, (v) => edit((b) => (b.rows[sel.row].height = v)))} /></label>
          <button class="small" onclick={addRow}>+ rând dedesubt</button>
          <button class="small" disabled={sel.row === 0} onclick={() => moveRow(-1)}>↑ mută</button>
          <button class="small" disabled={sel.row >= block.rows.length - 1} onclick={() => moveRow(1)}>↓ mută</button>
          <button class="small" disabled={block.rows.length < 2} onclick={delRow}>Șterge rândul</button>
        </div>
      </fieldset>
    {/if}

    <fieldset>
      <legend>Sigla</legend>
      <div class="tools">
        {#if settings.value.logo}<img class="logo" src={settings.value.logo} alt="Sigla firmei" />{/if}
        <label class="side"><span>{settings.value.logo ? "Altă imagine" : "Imagine (PNG, JPG sau SVG)"}</span><input type="file" accept="image/png,image/jpeg,image/svg+xml" onchange={onLogo} /></label>
        {#if settings.value.logo}
          <label class="inline"><input type="checkbox" checked={block.logo > 0} onchange={(e) => { const on = e.currentTarget.checked; edit((b) => (b.logo = on ? 32 : 0)); }} /> în cartuș</label>
          {#if block.logo > 0}<label class="side"><span>Lățimea ei [mm]</span><input type="number" min="5" max="150" step="1" value={block.logo} onchange={(e) => num(e, 5, 150, (v) => edit((b) => (b.logo = v)))} /></label>{/if}
        {/if}
      </div>
    </fieldset>
    <fieldset>
      <legend>Mărimea și marginile planșei</legend>
      <div class="tools">
        <label class="side"><span>Din stânga cartușului la marginea foii [mm]</span><input type="number" min="40" max="800" step="5" value={block.reach} onchange={(e) => num(e, 40, 800, (v) => edit((b) => (b.reach = v)))} /></label>
        <label class="side"><span>Marginea din stânga [mm]</span><input type="number" min="0" max="50" step="1" value={block.left} onchange={(e) => num(e, 0, 50, (v) => edit((b) => (b.left = v)))} /></label>
        <label class="side"><span>Celelalte margini [mm]</span><input type="number" min="0" max="50" step="1" value={block.edge} onchange={(e) => num(e, 0, 50, (v) => edit((b) => (b.edge = v)))} /></label>
      </div>
      <p class="muted small">La 190 mm, planșa pliată la A4 arată tot cartușul și rămân 2 cm pentru perforare.</p>
    </fieldset>
    <div class="tools foot">
      <span class="muted small">Pornește de la un model (înlocuiește cartușul de acum):</span>
      {#each view.presets as [n]}<button class="small" onclick={() => preset(n)}>{n}</button>{/each}
      <button class="dark" onclick={() => (open = false)}>Gata</button>
    </div>
  {/if}
</Modal>

<style>
  .preview { position: relative; border: 1px solid var(--line); margin: 8px 0 14px; }
  .preview .hit { position: absolute; min-height: 0; padding: 0; border: 0; border-radius: 0; background: transparent; cursor: pointer; }
  .preview .hit:hover { background: rgb(29 95 168 / .08); }
  .preview .hit.on { background: rgb(29 95 168 / .14); outline: 2px solid #1d5fa8; }
  fieldset { min-width: 0; margin-bottom: 10px; }
  .line { display: flex; gap: 10px; align-items: end; flex-wrap: wrap; }
  .line label { width: 96px; }
  .line .grow { flex: 1 1 150px; }
  .line .grow2 { flex: 2 1 260px; }
  .line input { width: 100%; }
  .chips, .tools { display: flex; gap: 6px; flex-wrap: wrap; align-items: center; margin-top: 8px; }
  .tools { gap: 10px; }
  .side { display: flex; flex-direction: row; align-items: center; gap: 8px; font-size: 13px; }
  .side input[type="number"] { width: 76px; }
  .logo { max-width: 90px; max-height: 44px; }
  .foot .dark { margin-left: auto; }
</style>
