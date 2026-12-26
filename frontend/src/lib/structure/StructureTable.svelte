<script lang="ts">
  // Structura 3D ca tabel de tip Excel: noduri, bare și încărcări. Rândul apăsat se aprinde în model
  // și invers; celulele se editează, se copiază și se lipesc din Excel, iar capul de tabel sortează.
  import { tick, untrack } from "svelte";
  import BulkEdit from "./BulkEdit.svelte";
  import Hint from "../ui/Hint.svelte";
  import { connectAll, mergeNodes, type Structure3dAnalysis, type StructureSpec } from "./structure3d";
  import {
    appendCells, barLoadTable, barTable, editText, nodeLoadTable, nodeTable, pasteTable, toTsv, writeCells, type Col, type EditResult, type TableKind, type TableModel,
  } from "./structureTable";
  import { utilClass, type Action } from "../types";
  import { clamp, snap } from "../util";

  let { spec, analysis, actions, materials, kinds = ["bars", "nodes", "bar_loads", "node_loads"], selBars, selNodes, onselect, bulk = false, height = 260, onundo }: {
    spec: StructureSpec; analysis: Structure3dAnalysis | null; actions: Action[]; materials: string[];
    /** Tabelele arătate (mai multe = file) */
    kinds?: TableKind[];
    selBars: number[]; selNodes: number[];
    onselect: (kind: "bar" | "node", rows: number[]) => void;
    /** Câmpurile „modifică toate rândurile selectate” sub tabel și la bare / noduri (altfel sunt în panoul din dreapta) */
    bulk?: boolean;
    height?: number;
    onundo?: () => void;
  } = $props();

  const NAMES: Record<TableKind, string> = { bars: "Bare", nodes: "Noduri", bar_loads: "Încărcări pe bare", node_loads: "Forțe în noduri" };
  const ROW = 26;

  let picked = $state<TableKind | null>(null);
  const kind = $derived(picked && kinds.includes(picked) ? picked : kinds[0]);
  const model: TableModel = $derived(
    kind === "bars" ? barTable(spec, analysis, materials) : kind === "nodes" ? nodeTable(spec) : kind === "bar_loads" ? barLoadTable(spec, actions) : nodeLoadTable(spec, actions),
  );
  const cols = $derived(model.cols);
  const count = $derived(model.count());

  // ---- rândurile selectate (la bare și noduri = selecția din model) ----
  let ownRows = $state<number[]>([]);
  const selRows = $derived((kind === "bars" ? selBars : kind === "nodes" ? selNodes : ownRows).filter((k) => k < count));
  const selSet = $derived(new Set(selRows));
  let sent = "";
  const keyOf = (rows: number[]) => `${kind}:${[...rows].sort((a, b) => a - b).join(",")}`;
  function selectRows(rows: number[]) {
    sent = keyOf(rows);
    if (kind === "bars") onselect("bar", rows);
    else if (kind === "nodes") onselect("node", rows);
    else {
      ownRows = rows;
      if (kind === "bar_loads") onselect("bar", [...new Set(rows.map((k) => spec.bar_loads[k].bar))]);
      else onselect("node", [...new Set(rows.map((k) => spec.node_loads[k].node))]);
    }
  }

  // ---- ordinea și filtrul: rămân pe loc cât editezi ----
  let sort = $state.raw<{ id: string; desc: boolean; perm: number[] } | null>(null);
  let only = $state.raw<{ rows: number[]; count: number } | null>(null);
  function makePerm(id: string, desc: boolean) {
    const c = cols.find((x) => x.id === id)!;
    const v = Array.from({ length: count }, (_, k) => (c.sort ? c.sort(k) : c.get(k)));
    const cmp = (a: number, b: number) => { const x = v[a], y = v[b]; return typeof x === "number" && typeof y === "number" ? (x === y ? 0 : x - y) : String(x).localeCompare(String(y), "ro", { numeric: true }); };
    return v.map((_, k) => k).sort((a, b) => (desc ? cmp(b, a) : cmp(a, b)) || a - b);
  }
  function sortBy(c: Col) {
    // utilizările se caută de la cea mai mare; a treia apăsare revine la ordinea din model
    const first = !!c.util;
    if (sort?.id !== c.id) sort = { id: c.id, desc: first, perm: makePerm(c.id, first) };
    else if (sort.desc === first) sort = { id: c.id, desc: !first, perm: makePerm(c.id, !first) };
    else sort = null;
  }
  $effect(() => {
    const n = count;
    untrack(() => {
      if (sort && sort.perm.length !== n) sort = { ...sort, perm: makePerm(sort.id, sort.desc) };
      if (only && only.count !== n) only = null;
    });
  });
  const view = $derived.by(() => {
    const all = sort && sort.perm.length === count ? sort.perm : Array.from({ length: count }, (_, k) => k);
    if (!only || only.count !== count) return all;
    const s = new Set(only.rows);
    return all.filter((k) => s.has(k));
  });
  function showOnly() {
    const s = kind === "bar_loads" ? spec.bar_loads.map((l, k) => (selBars.includes(l.bar) ? k : -1)) : kind === "node_loads" ? spec.node_loads.map((l, k) => (selNodes.includes(l.node) ? k : -1)) : selRows;
    only = { rows: s.filter((k) => k >= 0), count };
  }
  const canOnly = $derived(kind === "bar_loads" ? selBars.length > 0 : kind === "node_loads" ? selNodes.length > 0 : selRows.length > 0);

  // ---- celula curentă și zona selectată (poziții pe ecran; rândul view.length = rând nou) ----
  let cur = $state({ r: 0, c: 1 });
  let anc = $state({ r: 0, c: 1 });
  /** Selecție de rânduri întregi, nu de celule */
  let whole = $state(true);
  let edit = $state<{ r: number; c: number; text: string; list: boolean } | null>(null);
  let draft = $state<Record<string, string>>({});
  let msg = $state<{ text: string; bad: boolean; link: boolean } | null>(null);
  let box: HTMLDivElement | undefined = $state();
  let scroller: HTMLDivElement | undefined = $state();
  let top = $state(0);

  function setKind(k: TableKind) {
    picked = k;
    sort = null; only = null; edit = null; draft = {}; msg = null; ownRows = [];
    cur = { r: 0, c: 1 }; anc = { r: 0, c: 1 }; whole = true; sent = "";
    if (scroller) scroller.scrollTop = 0;
  }
  const r0 = $derived(Math.min(cur.r, anc.r)), r1 = $derived(Math.max(cur.r, anc.r));
  const c0 = $derived(whole ? 0 : Math.min(cur.c, anc.c)), c1 = $derived(whole ? cols.length - 1 : Math.max(cur.c, anc.c));
  const inRange = (r: number, c: number) => !whole && r >= r0 && r <= r1 && c >= c0 && c <= c1;
  const rangeRows = () => view.slice(r0, Math.min(r1, view.length - 1) + 1);

  // selecția făcută în model: tabelul sare la rândul ei
  $effect(() => {
    const k = keyOf(selRows);
    const v = view;
    untrack(() => {
      if (k === sent) return;
      sent = k;
      if (!selRows.length) return;
      const r = v.findIndex((x) => selSet.has(x));
      if (r < 0) return;
      cur = { r, c: Math.max(1, cur.c) }; anc = { ...cur }; whole = true;
      reveal(r);
    });
  });
  function reveal(r: number) {
    if (!scroller) return;
    const y = r * ROW, h = scroller.clientHeight - ROW - 14;
    if (y < scroller.scrollTop) scroller.scrollTop = y;
    else if (y + ROW > scroller.scrollTop + h) scroller.scrollTop = y + ROW - h;
  }
  function go(r: number, c: number, extend = false, scroll = true) {
    cur = { r: clamp(r, 0, view.length), c: clamp(c, 1, cols.length - 1) };
    if (!extend) anc = { ...cur };
    whole = false;
    selectRows(rangeRows());
    // celula apăsată cu mouse-ul se vede deja: derularea ar muta tabelul sub cursor
    if (!scroll) return;
    reveal(cur.r);
    // coloana curentă se aduce în cadru
    void tick().then(() => box?.querySelector(".cur")?.scrollIntoView({ block: "nearest", inline: "nearest" }));
  }
  let dragging = false;
  let downAt = [0, 0];
  function down(e: PointerEvent, r: number, c: number) {
    if (e.button !== 0 || (edit && edit.r === r && edit.c === c)) return;
    downAt = [e.clientX, e.clientY];
    if (c === 0) {
      if (r >= view.length) return;
      if (e.ctrlKey || e.metaKey) {
        whole = true; cur = { r, c: cur.c }; anc = { ...cur };
        selectRows(selSet.has(view[r]) ? selRows.filter((k) => k !== view[r]) : [...selRows, view[r]]);
      } else {
        cur = { r, c: cur.c };
        if (!e.shiftKey) anc = { ...cur };
        whole = true;
        selectRows(rangeRows());
        dragging = true;
      }
      return;
    }
    const again = !whole && cur.r === r && cur.c === c && anc.r === r && anc.c === c;
    go(r, c, e.shiftKey, false);
    dragging = true;
    // a doua apăsare pe aceeași celulă o deschide
    if (again && cols[c].type !== "bool") { e.preventDefault(); dragging = false; open(); }
  }
  function over(e: PointerEvent, r: number, c: number) {
    // tabelul derulat sub un mouse care stă pe loc nu întinde selecția
    if (Math.hypot(e.clientX - downAt[0], e.clientY - downAt[1]) < 5) return;
    if (!dragging || r >= view.length || (cur.r === r && (whole || cur.c === c))) return;
    cur = { r, c: whole ? cur.c : Math.max(1, c) };
    selectRows(rangeRows());
  }

  // ---- scriere ----
  function report(r: EditResult, always = true) {
    if (!always && !r.errors.length && !r.added.length) { msg = null; return; }
    msg = { text: editText(model, r), bad: r.errors.length > 0, link: (kind === "nodes" || kind === "bars") && (r.added.length > 0 || r.changed > 0) && unlinked() };
  }
  /** Sunt noduri suprapuse sau bare care trec printr-un nod fără să fie legate? */
  function unlinked(): boolean {
    if (!spec.bars.length) return false;
    const s = snap(spec);
    mergeNodes(s);
    connectAll(s);
    return s.bars.length !== spec.bars.length || s.nodes.length < spec.nodes.length;
  }
  function link() {
    mergeNodes(spec);
    connectAll(spec);
    msg = { text: "Am unit nodurile suprapuse și am legat barele la intersecții. Numerele rândurilor s-au putut schimba.", bad: false, link: false };
    selectRows([]);
  }
  function open(text?: string) {
    const c = cols[cur.c];
    if (!c?.set) return;
    const fresh = cur.r >= view.length;
    const now = fresh ? draft[c.id] ?? "" : c.get(view[cur.r]);
    edit = { r: cur.r, c: cur.c, text: text ?? now, list: c.type === "select" && text === undefined };
  }
  function commit(all = false) {
    const e = edit;
    if (!e) return;
    edit = null;
    const c = cols[e.c];
    if (e.r >= view.length) {
      if (e.text.trim()) draft[c.id] = e.text; else delete draft[c.id];
      // rândul nou se creează când are tot ce îi trebuie
      if (!Object.keys(draft).length || cols.some((x) => x.required && !draft[x.id])) return;
      const r = appendCells(model, cols.filter((x) => draft[x.id]).map((col) => ({ col, text: draft[col.id] })));
      if (r.added.length) draft = {};
      report(r);
      return;
    }
    report(writeCells(model, all && !whole ? rangeRows() : [view[e.r]], c, e.text), false);
  }
  function toggle(rows: number[], c: Col) {
    if (rows.length) report(writeCells(model, rows, c, c.get(rows[0]) === "da" ? "nu" : "da"), false);
  }
  function clearCells() {
    const out: EditResult = { changed: 0, added: [], errors: [] };
    for (const c of cols.slice(c0, c1 + 1)) {
      if (!c.nullable && c.type !== "bool") continue;
      const r = writeCells(model, rangeRows(), c, "");
      out.changed += r.changed;
    }
    msg = out.changed ? null : { text: "Celulele acestea nu pot rămâne goale. Ca să ștergi rândul întreg, apasă pe numărul lui și apoi Delete.", bad: false, link: false };
  }
  function removeRows() {
    if (!selRows.length) return;
    const text = model.remove(selRows);
    selectRows([]);
    msg = { text, bad: false, link: false };
    cur = { r: Math.min(cur.r, model.count()), c: cur.c }; anc = { ...cur };
  }
  function fillDown() {
    if (whole || r1 === r0 || r0 >= view.length) return;
    const out: EditResult = { changed: 0, added: [], errors: [] };
    for (const c of cols.slice(c0, c1 + 1)) {
      if (!c.set) continue;
      const r = writeCells(model, rangeRows().slice(1), c, c.get(view[r0]) || "");
      out.changed += r.changed; out.errors.push(...r.errors);
    }
    report(out);
  }

  // ---- clipboard ----
  function copyText(): string {
    const rows = whole ? view.filter((k) => selSet.has(k)) : rangeRows();
    return toTsv(rows.map((k) => cols.slice(c0, c1 + 1).map((c) => c.get(k))));
  }
  function oncopy(e: ClipboardEvent) {
    if (edit) return;
    const t = copyText();
    if (!t) return;
    e.preventDefault();
    e.clipboardData?.setData("text/plain", t);
  }
  function onpaste(e: ClipboardEvent) {
    if (edit) return;
    const t = e.clipboardData?.getData("text/plain") ?? "";
    if (!t.trim()) return;
    e.preventDefault();
    const before = view.length;
    const c = whole ? 0 : c0;
    // rânduri întregi alese pe sărite: zona începe la primul
    const r = pasteTable(model, t, view, r0, c, { rows: Math.min(r1, view.length) - r0 + 1, cols: c1 - c + 1 });
    report(r);
    if (r.added.length) { only = null; draft = {}; selectRows(r.added); whole = true; void tick().then(() => reveal(Math.max(0, before - 1))); }
  }
  async function copyAll() {
    const t = toTsv([cols.map((c) => c.label), ...view.map((k) => cols.map((c) => c.get(k)))]);
    try {
      await navigator.clipboard.writeText(t);
      msg = { text: `Am copiat ${view.length} rânduri, cu capul de tabel. Lipește-le în Excel (Ctrl+V), modifică ce vrei, apoi copiază-le de acolo cu tot cu capul de tabel și lipește-le aici: fiecare rând se întoarce la locul lui.`, bad: false, link: false };
    } catch {
      msg = { text: "Nu am putut copia. Apasă pe tabel, apoi Ctrl+A și Ctrl+C.", bad: true, link: false };
    }
  }

  function onkeydown(e: KeyboardEvent) {
    const cmd = e.ctrlKey || e.metaKey;
    const k = e.key.toLowerCase();
    // anularea și refacerea rămân ale modelului, Esc fără editare golește selecția
    if (!edit && ((cmd && (k === "z" || k === "y")) || e.key === "Escape")) return;
    e.stopPropagation();
    if (edit) {
      const { r, c } = edit;
      if (e.key === "Escape") { edit = null; focus(); }
      else if (e.key === "Enter") { e.preventDefault(); commit(cmd); focus(); if (!cmd) go(r + (e.shiftKey ? -1 : 1), c); }
      else if (e.key === "Tab") { e.preventDefault(); commit(); focus(); go(r, c + (e.shiftKey ? -1 : 1)); }
      return;
    }
    if (cmd) {
      if (k === "a") { e.preventDefault(); cur = { r: Math.max(0, view.length - 1), c: cur.c }; anc = { r: 0, c: cur.c }; whole = true; selectRows([...view]); }
      else if (k === "d") { e.preventDefault(); fillDown(); }
      return;
    }
    if (e.altKey) return;
    const page = Math.max(1, Math.floor(height / ROW) - 2);
    const move: Record<string, [number, number]> = { ArrowUp: [-1, 0], ArrowDown: [1, 0], ArrowLeft: [0, -1], ArrowRight: [0, 1], PageUp: [-page, 0], PageDown: [page, 0] };
    if (move[e.key]) { e.preventDefault(); go(cur.r + move[e.key][0], cur.c + move[e.key][1], e.shiftKey); }
    else if (e.key === "Home" || e.key === "End") { e.preventDefault(); go(cur.r, e.key === "Home" ? 1 : cols.length - 1, e.shiftKey); }
    else if (e.key === "Tab") { const c = cur.c + (e.shiftKey ? -1 : 1); if (c >= 1 && c < cols.length) { e.preventDefault(); go(cur.r, c); } }
    else if (e.key === "Delete" || e.key === "Backspace") { e.preventDefault(); if (whole) removeRows(); else clearCells(); }
    else if (e.key === "Enter" || e.key === "F2") { e.preventDefault(); open(); }
    else if (e.key === " " && cols[cur.c].type === "bool") { e.preventDefault(); toggle(rangeRows(), cols[cur.c]); }
    else if (e.key.length === 1 && cols[cur.c].type !== "bool") { e.preventDefault(); open(e.key); }
  }
  const focus = () => scroller?.focus({ preventScroll: true });
  /** Editorul apărut primește cursorul; lista se deschide singură */
  function editor(el: HTMLInputElement | HTMLSelectElement, list: boolean) {
    el.focus({ preventScroll: true });
    if (el instanceof HTMLInputElement) el.setSelectionRange(el.value.length, el.value.length);
    else if (list) try { el.showPicker(); } catch { /* se deschide la click */ }
  }

  // ---- doar rândurile vizibile ----
  const from = $derived(Math.max(0, Math.floor(top / ROW) - 6));
  const to = $derived(Math.min(view.length + 1, from + Math.ceil(height / ROW) + 14));
  const slice = $derived(Array.from({ length: Math.max(0, to - from) }, (_, q) => from + q));
  const width = $derived(cols.reduce((a, c) => a + c.w * 7.4 + 18, 0));
</script>

<svelte:window onpointerup={() => (dragging = false)} />

<div class="stable" bind:this={box}>
  <div class="bar small">
    {#if kinds.length > 1}
      <div role="group" aria-label="Tabelul" class="segmented">
        {#each kinds as k}<button class:active={kind === k} aria-pressed={kind === k} onclick={() => setKind(k)}>{NAMES[k]} ({k === "bars" ? spec.bars.length : k === "nodes" ? spec.nodes.length : spec[k].length})</button>{/each}
      </div>
    {/if}
    <span class="grow"></span>
    {#if only}<button class="dark small" onclick={() => (only = null)}>Arată toate rândurile</button>
    {:else}<button class="outline small" disabled={!canOnly} onclick={showOnly} title="Tabelul arată doar ce e selectat acum în model">Doar selecția</button>{/if}
    <button class="outline small" disabled={!selRows.length} onclick={removeRows}>Șterge rândurile <span class="n">{selRows.length ? `(${selRows.length})` : ""}</span></button>
    <button class="outline small" onclick={copyAll} disabled={!view.length} title="Tot tabelul, cu cap de tabel, gata de lipit în Excel">Copiază pentru Excel</button>
  </div>
  {#if msg}
    <p class="msg small" class:bad={msg.bad} role="status">{msg.text}
      {#if msg.link}<button class="outline small" onclick={link} title="Unele noduri se suprapun sau stau pe bare care nu sunt împărțite acolo">Leagă barele la intersecții</button>{/if}
      {#if onundo && msg.bad}<button class="outline small" onclick={onundo}>Anulează</button>{/if}
      <button class="ghost small" aria-label="Închide" onclick={() => (msg = null)}>✕</button></p>
  {/if}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div class="scroll" bind:this={scroller} style:max-height="{height}px" tabindex="0" role="grid" aria-label={NAMES[kind]} aria-rowcount={view.length} aria-multiselectable="true"
    onscroll={(e) => (top = e.currentTarget.scrollTop)} {onkeydown} {oncopy} {onpaste}>
    <table style:width="{width}px">
      <colgroup>{#each cols as c}<col style:width="{c.w * 7.4 + 18}px" />{/each}</colgroup>
      <thead>
        <tr>{#each cols as c (c.id)}<th title={c.title} aria-sort={sort?.id === c.id ? (sort.desc ? "descending" : "ascending") : undefined}><button onclick={() => sortBy(c)} title="{c.title ? `${c.title}. ` : ''}Apasă ca să sortezi">{c.label}{sort?.id === c.id ? (sort.desc ? " ▾" : " ▴") : ""}</button></th>{/each}</tr>
      </thead>
      <tbody>
        {#if from}<tr style:height="{from * ROW}px"><td colspan={cols.length}></td></tr>{/if}
        {#each slice as r (r)}
          {@const k = r < view.length ? view[r] : -1}
          <tr class:sel={k >= 0 && selSet.has(k)} class:new={k < 0}>
            {#each cols as c, q (c.id)}
              {@const isEdit = edit?.r === r && edit.c === q}
              {@const u = k >= 0 && c.util ? c.util(k) : null}
              <!-- svelte-ignore a11y_interactive_supports_focus -->
              <td role="gridcell" class="{c.type} {u !== null ? utilClass(u) : ''}" class:rng={inRange(r, q)} class:cur={!whole && cur.r === r && cur.c === q} class:nr={q === 0} class:ed={isEdit}
                onpointerdown={(e) => down(e, r, q)} onpointerenter={(e) => over(e, r, q)}>
                {#if isEdit && edit}
                  {#if edit.list}
                    <select use:editor={true} value={edit.text} onchange={(e) => { edit!.text = e.currentTarget.value; commit(); focus(); }} onblur={() => (edit = null)}>
                      {#each new Set([edit.text, ...(c.options?.(k >= 0 ? k : undefined) ?? [])]) as o}<option value={o}>{o || "—"}</option>{/each}
                    </select>
                  {:else}
                    <input use:editor={false} bind:value={edit.text} list={c.type === "select" ? "st-opts" : undefined} onblur={() => commit()} />
                    {#if c.type === "select"}<datalist id="st-opts">{#each c.options?.() ?? [] as o}<option value={o}></option>{/each}</datalist>{/if}
                  {/if}
                {:else if k < 0}{q === 0 ? "+" : draft[c.id] ?? (c.required || (q === 1 && !cols.some((x) => x.required)) ? "…" : "")}
                {:else if c.type === "bool"}<input type="checkbox" tabindex="-1" checked={c.get(k) === "da"} aria-label={c.label} onclick={(e) => { e.preventDefault(); toggle([k], c); }} />
                {:else}{c.get(k)}{/if}
              </td>
            {/each}
          </tr>
        {/each}
        {#if to < view.length + 1}<tr style:height="{(view.length + 1 - to) * ROW}px"><td colspan={cols.length}></td></tr>{/if}
      </tbody>
    </table>
  </div>
  {#if (bulk || kind === "bar_loads" || kind === "node_loads") && selRows.length > 1}
    <div class="bulkbox"><strong class="small">Modifică toate cele {selRows.length} rânduri selectate</strong>
      <BulkEdit {model} rows={selRows} {spec} {actions} onmsg={(text, bad) => (msg = { text, bad, link: false })} /></div>
  {/if}
  <Hint>Apasă pe o celulă și scrie, ca în Excel; Enter coboară, Tab trece la dreapta. Tragi peste mai multe celule și Ctrl+C / Ctrl+V le copiază și le lipește, inclusiv din Excel; o singură valoare lipită umple toată zona, iar Ctrl+Enter scrie valoarea tastată în toată zona. Numărul rândului selectează bara sau nodul întreg (Shift = până acolo, Ctrl = încă unul), iar Delete îl șterge. În rândul „+” de jos scrii sau lipești rânduri noi. Capul de tabel sortează. Numerele se copiază cu virgulă zecimală.</Hint>
</div>

<style>
  .stable { display: flex; flex-direction: column; gap: 6px; min-width: 0; }
  .bar { display: flex; flex-wrap: wrap; gap: 6px 8px; align-items: center; }
  .bar > button { min-height: 0; }
  .bar .segmented button { min-height: 0; padding: 4px 10px; }
  /* loc fix: tabelul nu se mută când apare numărul */
  .bar .n { display: inline-block; min-width: 4ch; }
  .grow { flex: 1; }
  .msg { margin: 0; padding: 4px 8px; background: #eef4fb; border: 1px solid #c9d7ea; border-radius: 6px; font-weight: 400; }
  .msg button { min-height: 0; }
  .msg.bad { background: #fff7e6; border-color: #f0d49a; color: var(--ink); }
  .scroll { overflow: auto; border: 1px solid var(--line); border-radius: 6px; background: #fff; outline: none; user-select: none; }
  .scroll:focus-visible, .scroll:focus-within { border-color: var(--blue); }
  table { table-layout: fixed; border-collapse: separate; border-spacing: 0; min-width: 100%; }
  th { position: sticky; top: 0; z-index: 2; background: var(--panel); padding: 0; border-bottom: 1px solid var(--line); }
  th:first-child { left: 0; z-index: 3; }
  th button { width: 100%; height: 25px; padding: 0 6px !important; border: 0; background: none !important; color: var(--muted) !important; font-size: 12px; font-weight: 600; text-align: left; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; border-radius: 0 !important; }
  th button:hover { color: var(--blue) !important; }
  td { height: 26px; padding: 0 6px; font-size: 12px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; border-bottom: 1px solid var(--soft); border-right: 1px solid #f0f2f4; cursor: cell; outline: none; }
  td.num, td.ro { font-family: "JetBrains Mono", ui-monospace, monospace; text-align: right; }
  td.ro { color: var(--muted); }
  td.ro.ok { color: var(--ok); } td.ro.warn { color: var(--warn); } td.ro.bad { color: var(--bad); }
  td.bool { text-align: center; }
  td.bool input { min-height: 0; margin: 0; vertical-align: middle; cursor: pointer; }
  td.nr { position: sticky; left: 0; z-index: 1; background: var(--panel); color: var(--muted); cursor: pointer; border-right-color: var(--line); }
  tr.sel td { background: #eef4fc; }
  tr.sel td.nr { background: var(--blue); color: #fff; }
  tr td.rng { background: #d8e6f8; }
  td.cur { box-shadow: inset 0 0 0 2px var(--blue); }
  tr.new td { color: #9aa5b1; }
  td.ed { padding: 0; }
  td.ed input, td.ed select { width: 100%; height: 25px; min-height: 0; border: 2px solid var(--blue); border-radius: 0; padding: 0 4px; font-size: 12px; }
  .bulkbox { border: 1px solid #c9d7ea; background: #f3f7fc; border-radius: 6px; padding: 8px 10px; display: flex; flex-direction: column; gap: 6px; }
</style>
